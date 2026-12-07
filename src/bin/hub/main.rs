mod zones;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};
use metrics::{Counter, counter, gauge};
use prost::Message;
use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use x2::SIM_TICK;
use x2::error::{Error, Result};
use x2::net::{Channel, Event, PeerId, PeerSender, batch, udp};
use x2::proto::packet::Body;
use x2::proto::{
    ClientLeft, Despawn, EntityMessage, EntityState, FromClient, Input, Join, JoinRejected, Merge,
    Packet, Probe, Spawn, Spawned, Spawns, Split, TimeSyncReply, ToClient, Update, Welcome,
    ZoneInfo, ZoneLayout, ZoneOwner,
};
use x2::world::WORLD_MAX;
use zones::{Handoff, Left, Zone, Zones};

const NODE_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. node의 시뮬레이션 tick과는 뜻이 다르다.
const NODE_NET_TICK: Duration = Duration::from_millis(50);
const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);
// hub의 현재 tick보다 이만큼까지 앞선 Update는 받는다. 조금 앞선 node의 tick N은 hub tick N−1에 도착하므로 1은 있어야 하고,
// 동기화가 내는 앞섬(최악 20ms 안팎)은 1 tick 안이다. 1을 여유로 더했다.
const MAX_LEAD_TICKS: u64 = 2;
// EntityState의 머리를 쓰는 버퍼 덩어리. node가 Update를 쓰는 버퍼와 같은 크기다.
const HEAD_BUF: usize = 64 * 1024;

/// `--config`로 읽는 hub 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    node_addr: String,                // node가 붙는 bind 주소
    gw_addr: String,                  // gw가 붙는 bind 주소
    zones: Vec<Zone>,                 // 처음 구역 배치. 목록 순서가 구역 번호다.
    metrics_addr: Option<SocketAddr>, // `/metrics`를 여는 주소. 없으면 열지 않는다.
    spawns: Option<String>,           // 시작할 때 읽을 spawn 목록 파일. 없으면 읽지 않는다(0021).
    halo: f32,                        // halo의 폭(0022)
}

impl Default for Config {
    fn default() -> Self {
        Self {
            node_addr: "127.0.0.1:9001".into(),
            gw_addr: "127.0.0.1:9002".into(),
            zones: vec![Zone {
                x: [0.0, WORLD_MAX],
                y: [0.0, WORLD_MAX],
            }],
            metrics_addr: None,
            spawns: None,
            halo: 16.0,
        }
    }
}

/// entity table의 한 칸: 최신 상태, spawn한 클라이언트(gw, gw가 매긴 클라이언트 번호). spawn 목록의 entity는 클라이언트가 없다.
struct Entity {
    update: Update,
    client: Option<(PeerId, u32)>,
}

/// 쥐고 있는 spawn 요청: 요청한 클라이언트(gw, gw가 매긴 클라이언트 번호)와 위치와 게임이 정한 내용. spawn 목록의 요청은 클라이언트가 없다.
struct SpawnRequest {
    client: Option<(PeerId, u32)>,
    x: f32,
    y: f32,
    content: Bytes,
}

/// 이유 하나로 버린 Update의 counter와 그 `reason` 라벨 값. 라벨 값은 로그에도 쓴다.
struct Dropped {
    reason: &'static str,
    counter: Counter,
}

impl Dropped {
    fn new(reason: &'static str) -> Self {
        Self {
            reason,
            counter: counter!("updates_dropped_total", "reason" => reason),
        }
    }
}

/// 필드 하나만 든 `Packet` 바이트에서 `Packet` 머리(그 필드의 key와 길이)를 뗀 나머지, 곧 body 메시지의 바이트.
/// 길이가 나머지 전부와 맞지 않으면(다른 필드가 더 있으면) None이다.
fn body_of(mut packet: Bytes) -> Option<Bytes> {
    prost::encoding::decode_key(&mut packet).ok()?;
    let len = prost::encoding::decode_varint(&mut packet).ok()?;
    (len == packet.len() as u64).then_some(packet)
}

/// entity e를 tick에 움직이는 node. hub가 아는 최신 위치를 담은 구역을 그 tick에 맡은 node다.
fn authority_of(zones: &Zones, e: &Entity, tick: u64) -> Option<PeerId> {
    zones.authority(zones.zone_at(e.update.x, e.update.y, tick), tick)
}

/// 클라이언트 client(gw, gw가 매긴 클라이언트 번호)가 entity id에게 보낸 것(입력, entity 메시지)을 tick에 넘길 node.
/// 그 클라이언트가 spawn한 entity가 아니거나(없는 entity, 남의 entity) 권한 node가 없는 구역이면 None이다.
fn client_route(
    entities: &HashMap<u32, Entity>,
    zones: &Zones,
    client: (PeerId, u32),
    id: u32,
    tick: u64,
) -> Option<PeerId> {
    entities
        .get(&id)
        .filter(|e| e.client == Some(client))
        .and_then(|e| authority_of(zones, e, tick))
}

/// 클라이언트가 보낸 entity 메시지 m을 node에 넘길 패킷. 클라이언트가 from_client에 무엇을 적었든 켠다(docs/adr/0023).
fn marked(m: EntityMessage) -> Bytes {
    let m = EntityMessage {
        from_client: true,
        ..m
    };
    Packet {
        body: Some(Body::EntityMessage(m)),
    }
    .encode_to_vec()
    .into()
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
        let packet = Bytes::from(
            Packet {
                body: Some(Body::Despawn(Despawn { id })),
            }
            .encode_to_vec(),
        );
        for (peer, tx) in nodes.iter().map(|(peer, (_, tx))| (peer, tx)).chain(gws) {
            if let Err(e) = tx.send(Channel::Ordered, packet.clone()) {
                warn!(?peer, error = %e, "send despawn failed");
            }
        }
        false
    });
}

/// 요청에 id를 매겨 entity table에 적고, 요청한 클라이언트가 있으면 Spawned를, 구역 zone의 소유 node에 Spawn을 보낸다.
/// Spawn에는 요청한 클라이언트가 있는지를 from_client로 적는다. 클라이언트가 적은 값은 쓰지 않는다(docs/adr/0021).
fn spawn(
    entities: &mut HashMap<u32, Entity>,
    next_id: &mut u32,
    SpawnRequest {
        client,
        x,
        y,
        content,
    }: SpawnRequest,
    zone: u32,
    gws: &HashMap<PeerId, PeerSender>,
    (node, tx): &(u32, PeerSender),
) {
    let id = *next_id;
    *next_id += 1;
    info!(?client, id, x, y, zone, node, "spawn");
    entities.insert(
        id,
        Entity {
            update: Update {
                id,
                tick: 0,
                x,
                y,
                state: Bytes::new(),
            },
            client,
        },
    );
    if let Some((gw, client)) = client {
        let spawned = Bytes::from(
            Packet {
                body: Some(Body::Spawned(Spawned { id })),
            }
            .encode_to_vec(),
        );
        let mut head = BytesMut::new();
        ToClient {
            client,
            payload: Bytes::new(),
        }
        .encode_head(spawned.len(), &mut head);
        if let Err(e) = gws[&gw].send_with_head(Channel::Ordered, head.freeze(), spawned) {
            warn!(peer = ?gw, error = %e, "send to gw failed");
        }
    }
    if let Err(e) = tx.send(
        Channel::Ordered,
        Bytes::from(
            Packet {
                body: Some(Body::Spawn(Spawn {
                    id,
                    x,
                    y,
                    content,
                    from_client: client.is_some(),
                })),
            }
            .encode_to_vec(),
        ),
    ) {
        warn!(node, error = %e, "send to node failed");
    }
}

/// tick에 끝나지 않은 구역 배치와 생길 구역을 ZoneLayout으로 모든 gw에 보낸다. gw는 풀지 않고 모든 클라이언트에 넘긴다.
fn zone_layout(
    zones: &Zones,
    tick: u64,
    nodes: &HashMap<PeerId, (u32, PeerSender)>,
    gws: &HashMap<PeerId, PeerSender>,
) {
    // 생길 구역은 소유 node도 tick도 없다.
    let info = |zone,
                Zone {
                    x: [x_min, x_max],
                    y: [y_min, y_max],
                }| ZoneInfo {
        zone,
        x_min,
        x_max,
        y_min,
        y_max,
        ..Default::default()
    };
    let layout = ZoneLayout {
        zones: zones
            .layout(tick)
            .map(|z| ZoneInfo {
                node: z.node.map(|p| nodes[&p].0),
                from_tick: z.from_tick,
                until_tick: z.until_tick,
                ..info(z.zone, z.range)
            })
            .collect(),
        pending: zones
            .pending()
            .map(|(zone, range)| info(zone, range))
            .collect(),
    };
    let packet = Bytes::from(
        Packet {
            body: Some(Body::ZoneLayout(layout)),
        }
        .encode_to_vec(),
    );
    for (gw, tx) in gws {
        if let Err(e) = tx.send(Channel::Ordered, packet.clone()) {
            warn!(peer = ?gw, error = %e, "send to gw failed");
        }
    }
}

/// 정해진 소유 변경을 로그로 남기고 ZoneOwner를 모든 node에 보낸 뒤, 새 구역으로 온 spawn을 쥐고 있었으면 새 소유 node에 넘기고 구역 배치를 알린다.
/// 새 구역마다 소유 node를, 없어지는 옛 구역마다 소유 node 없음을 알린다. ZoneOwner와 같은 Ordered라 spawn은 그 뒤에 닿고, node는 from_tick부터 움직인다.
#[allow(clippy::too_many_arguments)] // run의 상태를 하나씩 따로 빌려 묶을 단위가 없다
fn zone_owner_changed(
    h: Handoff,
    now_tick: u64,
    zones: &Zones,
    nodes: &HashMap<PeerId, (u32, PeerSender)>,
    gws: &HashMap<PeerId, PeerSender>,
    entities: &mut HashMap<u32, Entity>,
    next_id: &mut u32,
    held: &mut Vec<SpawnRequest>,
) {
    // 옛 소유 node는 이미 끊겼을 수 있다.
    let id = |peer: &PeerId| nodes.get(peer).map(|(node, _)| *node);
    let old: Vec<_> = h
        .old
        .iter()
        .map(|(zone, owner)| (zone, owner.as_ref().and_then(id)))
        .collect();
    let new: Vec<_> = h.new.iter().map(|(zone, to)| (zone, nodes[to].0)).collect();
    info!(
        ?old,
        ?new,
        from_tick = h.from_tick,
        now_tick,
        rtt_us = h.rtt,
        "handoff"
    );
    let owned = new.iter().map(|&(&zone, node)| (zone, Some(node)));
    let gone = h.gone.iter().map(|&zone| (zone, None));
    for (zone, node) in owned.chain(gone) {
        let owner = Bytes::from(
            Packet {
                body: Some(Body::ZoneOwner(ZoneOwner {
                    zone,
                    node,
                    from_tick: h.from_tick,
                })),
            }
            .encode_to_vec(),
        );
        for (other, (_, tx)) in nodes {
            if let Err(e) = tx.send(Channel::Ordered, owner.clone()) {
                warn!(peer = ?other, error = %e, "send to node failed");
            }
        }
    }
    for (zone, to) in &h.new {
        for request in held.extract_if(.., |r| zones.zone_of(r.x, r.y) == *zone) {
            spawn(entities, next_id, request, *zone, gws, &nodes[to]);
        }
    }
    zone_layout(zones, now_tick, nodes, gws);
}

/// entity table을 소유하고, node 쪽이나 gw 쪽 events가 깨우면 그쪽에 쌓인 이벤트를 `MAX_EVENT_BATCH`까지 처리한 뒤 모든 node와 gw에 flush한다.
/// 타이머에서 flush하지 않아 묶어도 늦어지지 않고, ZoneOwner가 소유 변경이 정해진 묶음에서 떠난다(docs/adr/0010). 구역 소유와 그 변경 절차는 zones가 맡는다.
/// 두 serve가 끝나 sender가 모두 drop되면 멈춘다.
async fn run(
    mut zones: Zones,
    mut node_events: mpsc::UnboundedReceiver<Event>,
    mut gw_events: mpsc::UnboundedReceiver<Event>,
    mut held: Vec<SpawnRequest>, // 소유 node가 없는 구역으로 온 spawn 요청. 온 순서대로다. spawn 목록의 요청을 쥐고 시작한다.
) {
    let start = Instant::now(); // hub 시계의 0. tick 번호 = 흐른 시간 ÷ SIM_TICK
    let micros = || start.elapsed().as_micros() as u64;
    let now_tick = || micros() / SIM_TICK.as_micros() as u64;
    let mut entities: HashMap<u32, Entity> = HashMap::new(); // entity table, entity id → Entity
    let mut next_id = 0; // 다음 spawn에 매길 entity id
    let mut nodes: HashMap<PeerId, (u32, PeerSender)> = HashMap::new(); // peer → (node id, sender)
    let mut next_node = 0; // 다음 접속에 매길 node id
    let mut gws: HashMap<PeerId, PeerSender> = HashMap::new(); // peer → sender
    // EntityState의 머리를 앞에서부터 잘라 쓴다. 잘라 준 Bytes가 모두 drop되면 같은 메모리를 처음부터 다시 쓴다.
    let mut heads = BytesMut::with_capacity(HEAD_BUF);
    let mut receivers = Vec::new(); // Update 하나의 새 위치를 받을 node. Update마다 비우고 다시 쓴다.
    let entity_count = gauge!("entities");
    let updates_received = counter!("updates_received_total");
    // 이유마다 미리 등록해 0부터 낸다. 처음 나타난 시계열의 첫 증가는 rate에 잡히지 않는다.
    let unknown_id = Dropped::new("unknown_id");
    let not_authority = Dropped::new("not_authority");
    let late_or_duplicate = Dropped::new("late_or_duplicate");
    let too_far_ahead = Dropped::new("too_far_ahead");
    let not_single_field = Dropped::new("not_single_field");
    loop {
        tokio::select! {
            Some(first) = node_events.recv() => for event in batch(first, &mut node_events) {
                match event {
                    Event::Connected { peer, tx } => {
                        let node = next_node;
                        next_node += 1;
                        info!(?peer, node, "node connected");
                        nodes.insert(peer, (node, tx));
                    }
                    // 맡은 구역의 Welcome을 모두 받았다. 새 node와 옛 소유 node에 Probe를 보내 RTT를 잰다.
                    Event::LargeAcked { peer } => {
                        let probe = Bytes::from(Packet { body: Some(Body::Probe(Probe { hub_time: micros() })) }.encode_to_vec());
                        for p in zones.large_acked(peer) {
                            if let Err(e) = nodes[p].1.send_now(Channel::Unordered, probe.clone()) {
                                warn!(peer = ?p, error = %e, "send to node failed");
                            }
                        }
                    }
                    // payload는 Update를 그대로 다른 node와 gw에 넘길 때 다시 쓴다. Bytes clone은 참조 카운트만 늘린다.
                    Event::Message { peer, payload, .. } => match Packet::decode(payload.clone()) {
                        Ok(Packet {
                            body: Some(Body::TimeSync(sync)),
                        }) => {
                            // 받는 즉시 시각을 적고 보내, 답이 net tick을 기다리지 않게 한다.
                            let reply = TimeSyncReply { sender_time: sync.sender_time, hub_time: micros() };
                            if let Err(e) = nodes[&peer].1.send_now(Channel::Unreliable, Bytes::from(Packet { body: Some(Body::TimeSyncReply(reply)) }.encode_to_vec())) {
                                warn!(?peer, error = %e, "send to node failed");
                            }
                        }
                        Ok(Packet {
                            body: Some(Body::Join(Join { zone })),
                        }) => {
                            let (node, tx) = &nodes[&peer];
                            let range = match zones.join(peer, zone, micros()) {
                                Ok(range) => range,
                                Err(reason) => {
                                    warn!(?peer, node, zone, ?reason, now_tick = now_tick(), "join rejected");
                                    if let Err(e) = tx.send(Channel::Ordered, Bytes::from(Packet { body: Some(Body::JoinRejected(JoinRejected {})) }.encode_to_vec())) {
                                        warn!(?peer, error = %e, "send to node failed");
                                    }
                                    continue;
                                }
                            };
                            let halo = zones.halo();
                            let snapshot: Vec<Update> = entities.values().filter(|e| range.reaches(e.update.x, e.update.y, halo)).map(|e| e.update.clone()).collect();
                            info!(?peer, node, zone, entities = snapshot.len(), "join");
                            let Zone { x: [x_min, x_max], y: [y_min, y_max] } = range;
                            let welcome = Packet { body: Some(Body::Welcome(Welcome { node: *node, x_min, x_max, y_min, y_max, entities: snapshot, halo })) };
                            if let Err(e) = tx.send(Channel::Large, Bytes::from(welcome.encode_to_vec())) {
                                warn!(?peer, error = %e, "send to node failed");
                            }
                        }
                        // Probe 회신이 다 모이면 소유 node를 바꿀 tick을 정해 모든 node에 알린다.
                        Ok(Packet {
                            body: Some(Body::Probe(Probe { hub_time })),
                        }) => {
                            if let Some(h) = zones.probe_returned(peer, hub_time, micros()) {
                                zone_owner_changed(h, now_tick(), &zones, &nodes, &gws, &mut entities, &mut next_id, &mut held);
                            }
                        }
                        Ok(Packet {
                            body: Some(Body::Update(u)),
                        }) => {
                            updates_received.increment(1);
                            let now_tick = now_tick();
                            // table에 없는 id(despawn된 entity의 늦은 Update 포함), 권한 node가 아닌 node가 보낸 것, 늦게 온 것, 중복, 너무 앞선 것은 버린다.
                            // 권한 node는 hub가 아는 최신 위치를 담은 구역을 그 tick에 맡은 node다. 구역 배치도 그 tick의 것이다.
                            // 여러 이유에 걸려도 아래 순서로 처음 걸린 하나로만 세어, 받은 수가 받아들인 수와 버린 수의 합이 된다.
                            let Some(e) = entities.get_mut(&u.id) else {
                                debug!(?peer, id = u.id, tick = u.tick, "update dropped: unknown id");
                                unknown_id.counter.increment(1);
                                continue;
                            };
                            let from = zones.zone_at(e.update.x, e.update.y, u.tick);
                            let dropped = if zones.authority(from, u.tick) != Some(peer) {
                                Some(&not_authority)
                            } else if u.tick <= e.update.tick {
                                Some(&late_or_duplicate)
                            } else if u.tick > now_tick + MAX_LEAD_TICKS {
                                Some(&too_far_ahead)
                            } else {
                                None
                            };
                            if let Some(Dropped { reason, counter }) = dropped {
                                debug!(?peer, zone = from, id = u.id, tick = u.tick, now_tick, reason, "update dropped");
                                counter.increment(1);
                                continue;
                            }
                            // Update는 EntityState의 payload로 다시 인코딩하지 않고 넘긴다. node가 보낸 Packet에는 Update 필드 하나만 있다.
                            let Some(update) = body_of(payload.clone()) else {
                                warn!(?peer, id = u.id, "update dropped: not a single-field packet");
                                not_single_field.counter.increment(1);
                                continue;
                            };
                            let to = zones.zone_at(u.x, u.y, u.tick);
                            debug!(?peer, zone = to, id = u.id, tick = u.tick, now_tick, x = u.x, y = u.y, "update");
                            // 받은 바이트를 다시 인코딩하지 않고, 구역+halo가 새 위치를 담는 node에 넘긴다(docs/adr/0022). 권한 node는 빼고 넘긴다.
                            // 구역을 넘는 Update를 잃으면 어느 node도 이 entity를 움직이지 않으므로 Ordered로 넘긴다.
                            // 직전 위치만 담던 node에는 벗어나는 이 Update를 Ordered로 넘긴다. 잃으면 그 node에 ghost가 마지막 위치에 남는다.
                            let staying = if to == from { Channel::Unreliable } else { Channel::Ordered };
                            receivers.clear();
                            receivers.extend(zones.receivers(u.x, u.y, u.tick));
                            let exited = zones.receivers(e.update.x, e.update.y, u.tick).filter(|p| !receivers.contains(p));
                            for (other, channel) in receivers.iter().map(|&p| (p, staying)).chain(exited.map(|p| (p, Channel::Ordered))) {
                                if other != peer
                                    && let Err(e) = nodes[&other].1.send(channel, payload.clone())
                                {
                                    warn!(peer = ?other, error = %e, "send to node failed");
                                }
                            }
                            EntityState { update: None, zone: to }.encode_head(update.len(), &mut heads);
                            let head = heads.split().freeze();
                            for (gw, tx) in &gws {
                                if let Err(e) = tx.send_with_head(Channel::Unreliable, head.clone(), update.clone()) {
                                    warn!(peer = ?gw, error = %e, "send to gw failed");
                                }
                            }
                            if to != from {
                                info!(id = u.id, from, to, tick = u.tick, "zone crossed");
                            }
                            e.update = u;
                        }
                        // node의 step이 보낸 entity 메시지와, 권한 node가 아니라서 node가 되돌린 것. hub가 아는 최신 위치의 권한 node에 받은 바이트 그대로 넘긴다.
                        // despawn된 entity에게 가는 것은 버린다(docs/adr/0023).
                        Ok(Packet {
                            body: Some(Body::EntityMessage(EntityMessage { id, .. })),
                        }) => {
                            if let Some(node) = entities.get(&id).and_then(|e| authority_of(&zones, e, now_tick()))
                                && let Err(e) = nodes[&node].1.send(Channel::Unordered, payload)
                            {
                                warn!(peer = ?node, error = %e, "send to node failed");
                            }
                        }
                        Ok(packet) => warn!(?peer, ?packet, "unexpected packet"),
                        Err(e) => warn!(?peer, error = %e, "bad packet"),
                    },
                    Event::Disconnected { peer, reason } => {
                        info!(?peer, ?reason, "node disconnected");
                        nodes.remove(&peer);
                        // 맡던 구역의 entity는 새 소유 node가 join할 때까지 멈춘다. Probe 회신을 기다리던 node였으면 소유 변경이 여기서 정해질 수 있다.
                        // 가장 최근에 정해진 구역 배치에 든 구역의 소유 node가 아니었으면 클라이언트에 알릴 것이 없다.
                        match zones.left(peer, micros()) {
                            Left::Handoff(h) => zone_owner_changed(h, now_tick(), &zones, &nodes, &gws, &mut entities, &mut next_id, &mut held),
                            Left::LayoutChanged => zone_layout(&zones, now_tick(), &nodes, &gws),
                            Left::Unchanged => {}
                        }
                    }
                }
            },
            Some(first) = gw_events.recv() => for event in batch(first, &mut gw_events) {
                match event {
                    Event::Connected { peer, tx } => {
                        gws.insert(peer, tx);
                        info!(?peer, total = gws.len(), "gw connected");
                    }
                    Event::LargeAcked { .. } => {}
                    Event::Message { peer, payload, .. } => match Packet::decode(payload) {
                        Ok(Packet {
                            body: Some(Body::FromClient(FromClient { client, payload })),
                        }) => match Packet::decode(payload.clone()) {
                            Ok(Packet {
                                body: Some(Body::Spawn(Spawn { x, y, content, .. })),
                            }) => {
                                let zone = zones.zone_of(x, y);
                                let request = SpawnRequest { client: Some((peer, client)), x, y, content };
                                // 그 tick의 권한 node가 아니라 가장 최근에 정해진 소유 node에 넘긴다. 이양이 정해진 구역의 옛 소유 node는 마지막 tick 뒤에 받은 spawn을 움직이지 않고 끝난다.
                                // 소유 node가 없으면 쥐고 있는다. hub는 게임 상태를 만들 수 없어 id도 넘길 때 매긴다(docs/adr/0012).
                                match zones.owner(zone) {
                                    Some(owner) => spawn(&mut entities, &mut next_id, request, zone, &gws, &nodes[&owner]),
                                    None => {
                                        info!(?peer, client, x, y, zone, "spawn held: no node owns the zone");
                                        held.push(request);
                                    }
                                }
                            }
                            // 분할과 병합은 생길 구역을 알리고 node의 join을 기다린다. 받지 않은 요청은 이유를 남기고 버린다.
                            // 분할 선은 요청한 순간 hub가 아는 entity 위치로 정한다.
                            Ok(Packet {
                                body: Some(Body::Split(Split { zone })),
                            }) => match zones.split(zone, entities.values().map(|e| (e.update.x, e.update.y)), micros()) {
                                Ok(cut) => {
                                    info!(?peer, client, zone, axis = ?cut.axis, at = cut.at, counts = ?cut.counts, new = ?cut.zones, "split");
                                    zone_layout(&zones, now_tick(), &nodes, &gws);
                                }
                                Err(reason) => warn!(?peer, client, zone, ?reason, "split refused"),
                            },
                            Ok(Packet {
                                body: Some(Body::Merge(Merge { a, b })),
                            }) => match zones.merge(a, b, micros()) {
                                Ok(new) => {
                                    info!(?peer, client, a, b, ?new, "merge");
                                    zone_layout(&zones, now_tick(), &nodes, &gws);
                                }
                                Err(reason) => warn!(?peer, client, a, b, ?reason, "merge refused"),
                            },
                            // 그 entity를 spawn한 클라이언트의 입력만, hub가 아는 위치를 담은 구역을 입력의 tick에 맡은 node에 받은 바이트 그대로 넘긴다(docs/adr/0018).
                            // 이양은 미래 tick으로 미리 정해져 있어, 이양 tick 뒤의 입력은 새 소유 node로 간다.
                            // 없는 entity나 남의 entity를 가리킨 입력, 권한 node가 없는 구역의 입력은 버린다.
                            Ok(Packet {
                                body: Some(Body::Input(Input { id, tick, .. })),
                            }) => {
                                if let Some(node) = client_route(&entities, &zones, (peer, client), id, tick)
                                    && let Err(e) = nodes[&node].1.send(Channel::Unreliable, payload)
                                {
                                    warn!(peer = ?node, error = %e, "send to node failed");
                                }
                            }
                            // entity 메시지도 입력처럼 그 entity를 spawn한 클라이언트의 것만, 지금 tick의 권한 node에 넘긴다.
                            // 클라이언트의 것으로 표시해 게임이 클라이언트가 보낼 수 있는 내용만 받게 한다(docs/adr/0023).
                            Ok(Packet {
                                body: Some(Body::EntityMessage(m)),
                            }) => {
                                if let Some(node) = client_route(&entities, &zones, (peer, client), m.id, now_tick())
                                    && let Err(e) = nodes[&node].1.send(Channel::Unordered, marked(m))
                                {
                                    warn!(peer = ?node, error = %e, "send to node failed");
                                }
                            }
                            // 클라이언트도 node처럼 hub 시계에 맞춘다(docs/adr/0019). 받는 즉시 시각을 적고 그 클라이언트에 보낸다.
                            Ok(Packet {
                                body: Some(Body::TimeSync(sync)),
                            }) => {
                                let reply = Packet { body: Some(Body::TimeSyncReply(TimeSyncReply { sender_time: sync.sender_time, hub_time: micros() })) };
                                let to_client = Packet { body: Some(Body::ToClient(ToClient { client, payload: Bytes::from(reply.encode_to_vec()) })) };
                                if let Err(e) = gws[&peer].send_now(Channel::Unreliable, Bytes::from(to_client.encode_to_vec())) {
                                    warn!(?peer, error = %e, "send to gw failed");
                                }
                            }
                            Ok(packet) => warn!(?peer, client, ?packet, "unexpected packet from client"),
                            Err(e) => warn!(?peer, client, error = %e, "bad packet from client"),
                        },
                        Ok(Packet {
                            body: Some(Body::ClientLeft(ClientLeft { client })),
                        }) => {
                            info!(?peer, client, "client left");
                            despawn(&mut entities, |e| e.client == Some((peer, client)), &nodes, &gws);
                            held.retain(|r| r.client != Some((peer, client)));
                        }
                        Ok(packet) => warn!(?peer, ?packet, "unexpected packet"),
                        Err(e) => warn!(?peer, error = %e, "bad packet"),
                    },
                    Event::Disconnected { peer, reason } => {
                        gws.remove(&peer);
                        info!(?peer, ?reason, total = gws.len(), "gw disconnected");
                        despawn(&mut entities, |e| e.client.is_some_and(|c| c.0 == peer), &nodes, &gws);
                        held.retain(|r| r.client.is_none_or(|c| c.0 != peer));
                    }
                }
            },
            else => break,
        }
        // 한쪽 이벤트가 다른 쪽으로 가는 메시지를 만들므로 양쪽 모두에 flush한다.
        // 실패는 serve가 끝난 것이고, 그 끝은 events가 닫혀 온다.
        for tx in nodes.values().map(|(_, tx)| tx).chain(gws.values()) {
            let _ = tx.flush();
        }
        // entity table을 바꾸는 곳이 여럿이라 묶음마다 크기를 적는다.
        entity_count.set(entities.len() as f64);
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let (config, _): (Config, _) = x2::config::load()?;
    if let Some(addr) = config.metrics_addr {
        x2::metrics::init(addr)?;
    }
    let zones = Zones::new(config.zones, config.halo)?;
    // 게임이 정한 spawn 요청은 요청한 클라이언트 없이 쥐고 시작해, 구역의 소유 node가 정해지면 넘긴다(docs/adr/0021).
    let held = match &config.spawns {
        Some(path) => Spawns::decode(Bytes::from(std::fs::read(path)?))
            .map_err(|e| Error::Config(format!("{path}: {e}")))?
            .spawns
            .into_iter()
            .map(|s| SpawnRequest {
                client: None,
                x: s.x,
                y: s.y,
                content: s.content,
            })
            .collect(),
        None => Vec::new(),
    };
    let node_socket = UdpSocket::bind(&config.node_addr).await?;
    let gw_socket = UdpSocket::bind(&config.gw_addr).await?;
    let (node_tx, node_rx) = mpsc::unbounded_channel();
    let (gw_tx, gw_rx) = mpsc::unbounded_channel();
    info!(
        node = config.node_addr,
        gw = config.gw_addr,
        "hub listening"
    );
    let node_serve = tokio::spawn(udp::serve(
        node_socket,
        "node",
        node_tx,
        tokio::signal::ctrl_c(),
        NODE_TIMEOUT,
        NODE_NET_TICK,
    ));
    let gw_serve = tokio::spawn(udp::serve(
        gw_socket,
        "gw",
        gw_tx,
        tokio::signal::ctrl_c(),
        GW_TIMEOUT,
        GW_NET_TICK,
    ));
    run(zones, node_rx, gw_rx, held).await;
    node_serve.await.expect("node udp::serve panicked")?;
    gw_serve.await.expect("gw udp::serve panicked")
}

#[cfg(test)]
mod tests {
    use super::*;
    use zones::tests::{owned_grid, peer};

    fn entity(x: f32, y: f32, client: (PeerId, u32)) -> Entity {
        Entity {
            update: Update {
                x,
                y,
                ..Default::default()
            },
            client: Some(client),
        }
    }

    /// 클라이언트가 보낸 것은 그 클라이언트가 spawn한 entity의 권한 node로만 간다. 남의 entity나 없는(despawn된) entity에게 가는 것은 버린다.
    #[test]
    fn a_client_reaches_only_the_entity_it_spawned() {
        let (zones, now) = owned_grid();
        let tick = now / SIM_TICK.as_micros() as u64;
        let (mine, other) = ((peer(100), 1), (peer(100), 2));
        let entities = HashMap::from([
            (7, entity(100.0, 100.0, mine)),
            (8, entity(600.0, 100.0, mine)),
            (9, entity(100.0, 100.0, other)),
        ]);

        assert_eq!(
            client_route(&entities, &zones, mine, 7, tick),
            Some(peer(1))
        );
        assert_eq!(
            client_route(&entities, &zones, mine, 8, tick),
            Some(peer(2))
        );
        assert_eq!(client_route(&entities, &zones, mine, 9, tick), None);
        assert_eq!(client_route(&entities, &zones, mine, 10, tick), None);
    }

    /// 클라이언트가 보낸 entity 메시지는 클라이언트가 무엇을 적었든 클라이언트의 것으로 표시해 node에 넘긴다. id와 내용은 그대로다.
    #[test]
    fn a_client_entity_message_is_marked_as_from_a_client() {
        for from_client in [false, true] {
            let sent = EntityMessage {
                id: 7,
                content: Bytes::from_static(b"hit"),
                from_client,
            };
            let Packet {
                body: Some(Body::EntityMessage(forwarded)),
            } = Packet::decode(marked(sent)).unwrap()
            else {
                panic!("not an entity message")
            };
            assert_eq!(
                forwarded,
                EntityMessage {
                    id: 7,
                    content: Bytes::from_static(b"hit"),
                    from_client: true,
                }
            );
        }
    }
}
