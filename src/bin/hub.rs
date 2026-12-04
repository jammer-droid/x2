use std::collections::HashMap;
use std::time::{Duration, Instant};

use bytes::Bytes;
use prost::Message;
use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use x2::SIM_TICK;
use x2::error::{Error, Result};
use x2::net::{Channel, Event, PeerId, PeerSender, udp};
use x2::proto::packet::Body;
use x2::proto::{ClientLeft, Despawn, EntityState, FromClient, Join, Packet, Spawn, Spawned, TimeSyncReply, ToClient, Update, Welcome, ZoneOwner};
use x2::world::WORLD_MAX;

const NODE_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. node의 시뮬레이션 tick과는 뜻이 다르다.
const NODE_NET_TICK: Duration = Duration::from_millis(50);
const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);
// hub의 현재 tick보다 이만큼까지 앞선 Update는 받는다. 조금 앞선 node의 tick N은 hub tick N−1에 도착하므로 1은 있어야 하고,
// 동기화가 내는 앞섬(최악 20ms 안팎)은 1 tick 안이다. 1을 여유로 더했다.
const MAX_LEAD_TICKS: u64 = 2;

/// `--config`로 읽는 hub 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    node_addr: String, // node가 붙는 bind 주소
    gw_addr: String,   // gw가 붙는 bind 주소
    zones: Vec<Zone>,  // 구역 배치. 목록 순서가 구역 번호다.
}

impl Default for Config {
    fn default() -> Self {
        Self {
            node_addr: "127.0.0.1:9001".into(),
            gw_addr: "127.0.0.1:9002".into(),
            zones: vec![Zone { x: [0.0, WORLD_MAX] }],
        }
    }
}

/// 구역 하나. y는 월드 전체다.
#[derive(Deserialize)]
struct Zone {
    x: [f32; 2], // a 이상 b 미만. 마지막 구역만 WORLD_MAX를 포함한다.
}

/// 구역 배치가 x 0부터 WORLD_MAX까지 빈틈과 겹침 없이 덮는지 검사한다.
fn check(zones: &[Zone]) -> Result<()> {
    let mut a = 0.0;
    for (i, zone) in zones.iter().enumerate() {
        if zone.x[0] != a || zone.x[1] <= a {
            return Err(Error::Config(format!("zones[{i}].x = {:?}: must start at {a} and end after it", zone.x)));
        }
        a = zone.x[1];
    }
    if a != WORLD_MAX {
        return Err(Error::Config(format!("zones end at {a}, not WORLD_MAX {WORLD_MAX}")));
    }
    Ok(())
}

/// x를 담은 구역 번호. 구역 배치는 check를 통과했다.
fn zone_of(zones: &[Zone], x: f32) -> usize {
    zones.iter().position(|z| x < z.x[1]).unwrap_or(zones.len() - 1)
}

/// entity table의 한 칸: 최신 상태, spawn한 클라이언트(gw, gw가 매긴 클라이언트 번호)
struct Entity {
    update: Update,
    client: (PeerId, u32),
}

/// gone이 고른 entity를 table에서 지우고 Despawn을 모든 node와 gw에 보낸다.
fn despawn(
    entities: &mut HashMap<u32, Entity>,
    gone: impl Fn(&Entity) -> bool,
    nodes: &HashMap<PeerId, (u32, PeerSender)>,
    gws: &HashMap<PeerId, PeerSender>,
) {
    entities.retain(|&id, e| {
        if !gone(e) {
            return true;
        }
        info!(id, "despawn");
        let packet = Bytes::from(Packet { body: Some(Body::Despawn(Despawn { id })) }.encode_to_vec());
        for (peer, tx) in nodes.iter().map(|(peer, (_, tx))| (peer, tx)).chain(gws) {
            if let Err(e) = tx.send_now(Channel::Ordered, packet.clone()) {
                warn!(?peer, error = %e, "send despawn failed");
            }
        }
        false
    });
}

/// entity table을 소유하고 node 쪽과 gw 쪽 events를 하나씩 처리한다. 두 serve가 끝나 sender가 모두 drop되면 멈춘다.
async fn run(
    zones: Vec<Zone>,
    mut node_events: mpsc::UnboundedReceiver<Event>,
    mut gw_events: mpsc::UnboundedReceiver<Event>,
) {
    let start = Instant::now(); // hub 시계의 0. tick 번호 = 흐른 시간 ÷ SIM_TICK
    let mut entities: HashMap<u32, Entity> = HashMap::new(); // entity table, entity id → Entity
    let mut next_id = 0; // 다음 spawn에 매길 entity id
    let mut nodes: HashMap<PeerId, (u32, PeerSender)> = HashMap::new(); // peer → (node id, sender)
    let mut next_node = 0; // 다음 접속에 매길 node id
    let mut owners: Vec<Option<PeerId>> = vec![None; zones.len()]; // 구역 번호 → 소유 node
    let mut gws: HashMap<PeerId, PeerSender> = HashMap::new(); // peer → sender
    loop {
        tokio::select! {
            Some(event) = node_events.recv() => match event {
                Event::Connected { peer, tx } => {
                    let node = next_node;
                    next_node += 1;
                    info!(?peer, node, "node connected");
                    nodes.insert(peer, (node, tx));
                }
                // payload는 Update를 그대로 다른 node에 넘길 때 다시 쓴다. Bytes clone은 참조 카운트만 늘린다.
                Event::Message { peer, payload, .. } => match Packet::decode(payload.clone()) {
                    Ok(Packet {
                        body: Some(Body::TimeSync(sync)),
                    }) => {
                        // 받는 즉시 시각을 적고 보내, 답이 net tick을 기다리지 않게 한다.
                        let reply = TimeSyncReply { node_time: sync.node_time, hub_time: start.elapsed().as_micros() as u64 };
                        if let Err(e) = nodes[&peer].1.send_now(Channel::Unreliable, Bytes::from(Packet { body: Some(Body::TimeSyncReply(reply)) }.encode_to_vec())) {
                            warn!(?peer, error = %e, "send to node failed");
                        }
                    }
                    Ok(Packet {
                        body: Some(Body::Join(Join { zone })),
                    }) => {
                        let Some(&Zone { x: [x_min, x_max] }) = zones.get(zone as usize) else {
                            warn!(?peer, zone, "join dropped: no such zone");
                            continue;
                        };
                        let (node, tx) = &nodes[&peer];
                        let snapshot: Vec<Update> = entities.values().filter(|e| zone_of(&zones, e.update.x) == zone as usize).map(|e| e.update.clone()).collect();
                        info!(?peer, node, zone, entities = snapshot.len(), "join");
                        let welcome = Packet { body: Some(Body::Welcome(Welcome { node: *node, x_min, x_max, entities: snapshot })) };
                        if let Err(e) = tx.send_now(Channel::Large, Bytes::from(welcome.encode_to_vec())) {
                            warn!(?peer, error = %e, "send to node failed");
                        }
                        // 소유 node가 있던 구역이면 새 node가 바로 맡는다. 새 node는 Welcome(Large)보다 ZoneOwner(Ordered)를 먼저 받을 수 있어 보내지 않는다.
                        if owners[zone as usize].replace(peer).is_some_and(|old| old != peer) {
                            info!(zone, node, "zone owner replaced");
                            let owner = Bytes::from(Packet { body: Some(Body::ZoneOwner(ZoneOwner { zone, node: *node })) }.encode_to_vec());
                            for (other, (_, tx)) in &nodes {
                                if *other != peer
                                    && let Err(e) = tx.send_now(Channel::Ordered, owner.clone())
                                {
                                    warn!(peer = ?other, error = %e, "send to node failed");
                                }
                            }
                        }
                    }
                    Ok(Packet {
                        body: Some(Body::Update(u)),
                    }) => {
                        let now_tick = (start.elapsed().as_micros() / SIM_TICK.as_micros()) as u64;
                        // table에 없는 id(despawn된 entity의 늦은 Update 포함), 권한 node가 아닌 node가 보낸 것, 늦게 온 것, 중복은 버린다.
                        // 권한 node는 hub가 아는 최신 위치를 담은 구역의 소유 node다.
                        let Some(e) = entities.get_mut(&u.id) else {
                            debug!(?peer, id = u.id, tick = u.tick, "update dropped: unknown id");
                            continue;
                        };
                        let from = zone_of(&zones, e.update.x);
                        if owners[from] != Some(peer) || u.tick <= e.update.tick || u.tick > now_tick + MAX_LEAD_TICKS {
                            debug!(?peer, zone = from, id = u.id, tick = u.tick, now_tick, "update dropped");
                            continue;
                        }
                        let to = zone_of(&zones, u.x);
                        debug!(?peer, zone = to, id = u.id, tick = u.tick, now_tick, x = u.x, y = u.y, "update");
                        // 받은 바이트를 다시 인코딩하지 않고 그대로 넘긴다. 구역을 넘는 Update를 잃으면 어느 node도 이 entity를 움직이지 않으므로 Ordered로 넘긴다.
                        let channel = if to == from { Channel::Unreliable } else { Channel::Ordered };
                        for (other, (_, tx)) in &nodes {
                            if *other != peer
                                && let Err(e) = tx.send_now(channel, payload.clone())
                            {
                                warn!(peer = ?other, error = %e, "send to node failed");
                            }
                        }
                        let state = Bytes::from(Packet { body: Some(Body::EntityState(EntityState { update: Some(u.clone()), zone: to as u32 })) }.encode_to_vec());
                        for (gw, tx) in &gws {
                            if let Err(e) = tx.send_now(Channel::Unreliable, state.clone()) {
                                warn!(peer = ?gw, error = %e, "send to gw failed");
                            }
                        }
                        if to != from {
                            info!(id = u.id, from, to, tick = u.tick, "zone crossed");
                        }
                        e.update = u;
                    }
                    Ok(packet) => warn!(?peer, ?packet, "unexpected packet"),
                    Err(e) => warn!(?peer, error = %e, "bad packet"),
                },
                Event::Disconnected { peer, reason } => {
                    info!(?peer, ?reason, "node disconnected");
                    nodes.remove(&peer);
                    // 맡던 구역의 entity는 새 소유 node가 join할 때까지 멈춘다.
                    for owner in owners.iter_mut().filter(|o| **o == Some(peer)) {
                        *owner = None;
                    }
                }
            },
            Some(event) = gw_events.recv() => match event {
                Event::Connected { peer, tx } => {
                    gws.insert(peer, tx);
                    info!(?peer, total = gws.len(), "gw connected");
                }
                Event::Message { peer, payload, .. } => match Packet::decode(payload) {
                    Ok(Packet {
                        body: Some(Body::FromClient(FromClient { client, payload })),
                    }) => match Packet::decode(payload) {
                        Ok(Packet {
                            body: Some(Body::Spawn(Spawn { x, y, .. })),
                        }) => {
                            let zone = zone_of(&zones, x);
                            let Some((node, tx)) = owners[zone].and_then(|owner| nodes.get(&owner)) else {
                                warn!(?peer, client, x, y, zone, "spawn dropped: no node owns the zone");
                                continue;
                            };
                            let id = next_id;
                            next_id += 1;
                            info!(?peer, client, id, x, y, zone, node, "spawn");
                            entities.insert(id, Entity { update: Update { id, tick: 0, x, y, state: Bytes::new() }, client: (peer, client) });
                            let spawned = Packet { body: Some(Body::Spawned(Spawned { id })) }.encode_to_vec();
                            let reply = Packet { body: Some(Body::ToClient(ToClient { client, payload: Bytes::from(spawned) })) };
                            if let Err(e) = gws[&peer].send_now(Channel::Ordered, Bytes::from(reply.encode_to_vec())) {
                                warn!(?peer, error = %e, "send to gw failed");
                            }
                            if let Err(e) = tx.send_now(Channel::Ordered, Bytes::from(Packet { body: Some(Body::Spawn(Spawn { id, x, y })) }.encode_to_vec())) {
                                warn!(node, error = %e, "send to node failed");
                            }
                        }
                        Ok(packet) => warn!(?peer, client, ?packet, "unexpected packet from client"),
                        Err(e) => warn!(?peer, client, error = %e, "bad packet from client"),
                    },
                    Ok(Packet {
                        body: Some(Body::ClientLeft(ClientLeft { client })),
                    }) => {
                        info!(?peer, client, "client left");
                        despawn(&mut entities, |e| e.client == (peer, client), &nodes, &gws);
                    }
                    Ok(packet) => warn!(?peer, ?packet, "unexpected packet"),
                    Err(e) => warn!(?peer, error = %e, "bad packet"),
                },
                Event::Disconnected { peer, reason } => {
                    gws.remove(&peer);
                    info!(?peer, ?reason, total = gws.len(), "gw disconnected");
                    despawn(&mut entities, |e| e.client.0 == peer, &nodes, &gws);
                }
            },
            else => break,
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let config: Config = x2::config::load()?;
    check(&config.zones)?;
    let node_socket = UdpSocket::bind(&config.node_addr).await?;
    let gw_socket = UdpSocket::bind(&config.gw_addr).await?;
    let (node_tx, node_rx) = mpsc::unbounded_channel();
    let (gw_tx, gw_rx) = mpsc::unbounded_channel();
    info!(node = config.node_addr, gw = config.gw_addr, "hub listening");
    let node_serve = tokio::spawn(udp::serve(
        node_socket,
        node_tx,
        tokio::signal::ctrl_c(),
        NODE_TIMEOUT,
        NODE_NET_TICK,
    ));
    let gw_serve = tokio::spawn(udp::serve(
        gw_socket,
        gw_tx,
        tokio::signal::ctrl_c(),
        GW_TIMEOUT,
        GW_NET_TICK,
    ));
    run(config.zones, node_rx, gw_rx).await;
    node_serve.await.expect("node udp::serve panicked")?;
    gw_serve.await.expect("gw udp::serve panicked")
}
