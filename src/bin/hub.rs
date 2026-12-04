use std::collections::HashMap;
use std::time::{Duration, Instant};

use bytes::Bytes;
use prost::Message;
use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use x2::SIM_TICK;
use x2::error::Result;
use x2::net::{Channel, Event, PeerId, PeerSender, udp};
use x2::proto::packet::Body;
use x2::proto::{Authority, ClientLeft, Despawn, EntityState, FromClient, Packet, Spawn, Spawned, TimeSyncReply, ToClient, Update, Welcome};

const NODE_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. node의 시뮬레이션 tick과는 뜻이 다르다.
const NODE_NET_TICK: Duration = Duration::from_millis(50);
const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);
// hub의 현재 tick보다 이만큼까지 앞선 Update는 받는다. 조금 앞선 node의 tick N은 hub tick N−1에 도착하므로 1은 있어야 하고,
// 동기화가 내는 앞섬(최악 20ms 안팎)은 1 tick 안이다. 1을 여유로 더했다.
const MAX_LEAD_TICKS: u64 = 2;
// x가 이보다 작으면 node 0, 아니면 node 1의 구역이다.
const BOUNDARY_X: f32 = 500.0;

/// `--config`로 읽는 hub 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    node_addr: String, // node가 붙는 bind 주소
    gw_addr: String,   // gw가 붙는 bind 주소
}

impl Default for Config {
    fn default() -> Self {
        Self { node_addr: "127.0.0.1:9001".into(), gw_addr: "127.0.0.1:9002".into() }
    }
}

/// entity table의 한 칸: 최신 상태, 권한 node 번호, spawn한 클라이언트(gw, gw가 매긴 클라이언트 번호)
struct Entity {
    update: Update,
    node: u32,
    client: (PeerId, u32),
}

/// x를 담은 구역의 소유 node 번호
fn zone_node(x: f32) -> u32 {
    if x < BOUNDARY_X { 0 } else { 1 }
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
    mut node_events: mpsc::UnboundedReceiver<Event>,
    mut gw_events: mpsc::UnboundedReceiver<Event>,
) {
    let start = Instant::now(); // hub 시계의 0. tick 번호 = 흐른 시간 ÷ SIM_TICK
    let mut entities: HashMap<u32, Entity> = HashMap::new(); // entity table, entity id → Entity
    let mut next_id = 0; // 다음 spawn에 매길 entity id
    let mut nodes: HashMap<PeerId, (u32, PeerSender)> = HashMap::new(); // peer → (node 번호, sender)
    let mut next_node = 0;
    let mut gws: HashMap<PeerId, PeerSender> = HashMap::new(); // peer → sender
    loop {
        tokio::select! {
            Some(event) = node_events.recv() => match event {
                Event::Connected { peer, tx } => {
                    let node = next_node;
                    next_node += 1;
                    info!(?peer, node, "node connected");
                    if let Err(e) = tx.send_now(Channel::Ordered, Bytes::from(Packet { body: Some(Body::Welcome(Welcome { node })) }.encode_to_vec())) {
                        warn!(?peer, error = %e, "send to node failed");
                    }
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
                        body: Some(Body::Update(u)),
                    }) => {
                        let from = nodes[&peer].0;
                        let now_tick = (start.elapsed().as_micros() / SIM_TICK.as_micros()) as u64;
                        // table에 없는 id(despawn된 entity의 늦은 Update 포함), 권한 node가 아닌 node가 보낸 것(권한을 잃고 Authority를 아직 못 받은 node),
                        // 늦게 온 것, 중복은 버린다.
                        let Some(e) = entities.get_mut(&u.id) else {
                            debug!(?peer, from, id = u.id, tick = u.tick, "update dropped: unknown id");
                            continue;
                        };
                        if e.node != from || u.tick <= e.update.tick || u.tick > now_tick + MAX_LEAD_TICKS {
                            debug!(?peer, from, authority = e.node, id = u.id, tick = u.tick, now_tick, "update dropped");
                            continue;
                        }
                        debug!(?peer, from, id = u.id, tick = u.tick, now_tick, x = u.x, y = u.y, "update");
                        // 받은 바이트를 다시 인코딩하지 않고 그대로 넘긴다.
                        for (other, (_, tx)) in &nodes {
                            if *other != peer
                                && let Err(e) = tx.send_now(Channel::Unreliable, payload.clone())
                            {
                                warn!(peer = ?other, error = %e, "send to node failed");
                            }
                        }

                        // gw 메시지 전송(권환 확인 전에)
                        let state = Bytes::from(Packet { body: Some(Body::EntityState(EntityState { update: Some(u.clone()), node: from })) }.encode_to_vec());
                        for (gw, tx) in &gws {
                            if let Err(e) = tx.send_now(Channel::Unreliable, state.clone()) {
                                warn!(peer = ?gw, error = %e, "send to gw failed");
                            }
                        }

                        // 영역 이동 확인
                        let zone = zone_node(u.x);
                        if zone != from {
                            info!(id = u.id, from, to = zone, tick = u.tick, "authority moved");
                            let authority = Bytes::from(Packet { body: Some(Body::Authority(Authority { id: u.id, node: zone })) }.encode_to_vec());
                            for (other, (_, tx)) in &nodes {
                                if let Err(e) = tx.send_now(Channel::Ordered, authority.clone()) {
                                    warn!(peer = ?other, error = %e, "send to node failed");
                                }
                            }
                        }
                        e.update = u;
                        e.node = zone;
                    }
                    Ok(packet) => warn!(?peer, ?packet, "unexpected packet"),
                    Err(e) => warn!(?peer, error = %e, "bad packet"),
                },
                Event::Disconnected { peer, reason } => {
                    info!(?peer, ?reason, "node disconnected");
                    nodes.remove(&peer);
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
                            let node = zone_node(x);
                            let Some((_, tx)) = nodes.values().find(|(n, _)| *n == node) else {
                                warn!(?peer, client, x, y, node, "spawn dropped: no node owns the zone");
                                continue;
                            };
                            let id = next_id;
                            next_id += 1;
                            info!(?peer, client, id, x, y, node, "spawn");
                            entities.insert(id, Entity { update: Update { id, tick: 0, x, y, state: Bytes::new() }, node, client: (peer, client) });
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
    run(node_rx, gw_rx).await;
    node_serve.await.expect("node udp::serve panicked")?;
    gw_serve.await.expect("gw udp::serve panicked")
}
