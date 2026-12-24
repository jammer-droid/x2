mod entities;
mod launcher;
mod zones;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bytes::Bytes;
use entities::{Entities, Out, To};
use launcher::Launcher;
use metrics::gauge;
use prost::Message;
use serde::Deserialize;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tracing::{info, warn};
use x2::SIM_TICK;
use x2::error::{Error, Result};
use x2::net::{Channel, Event, PeerId, PeerSender, batch, tcp, udp};
use x2::proto::packet::Body;
use x2::proto::{
    ClientLeft, EntityMessage, FromClient, Input, Merge, Packet, Probe, Replace, Spawns, Split,
    TimeSyncReply, ToClient, Welcome, ZoneInfo, ZoneLayout, ZoneOwner,
};
use x2::world::WORLD_MAX;
use zones::{Handoff, Left, Zone, Zones};

const NODE_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. node의 시뮬레이션 tick과는 뜻이 다르다.
const NODE_NET_TICK: Duration = Duration::from_millis(50);
const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);
// 운영자는 배치가 바뀔 때까지 아무것도 보내지 않는다. heartbeat 없이 TCP 종료를 기다린다.
const OPERATOR_IDLE: Duration = Duration::from_secs(100 * 365 * 24 * 3600);

/// `--config`로 읽는 hub 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    node_addr: String,                  // node가 붙는 bind 주소
    gw_addr: String,                    // gw가 붙는 bind 주소
    operator_addr: String,              // 운영자가 붙는 TCP bind 주소
    zones: Vec<Zone>,                   // 처음 구역 배치. 목록 순서가 구역 번호다.
    metrics_addr: Option<SocketAddr>,   // `/metrics`를 여는 주소. 없으면 열지 않는다.
    spawns: Option<String>,             // 시작할 때 읽을 spawn 목록 파일. 없으면 읽지 않는다(0021).
    halo: f32,                          // halo의 폭(0022)
    interest: f32,                      // 관심 범위의 절반 폭(0031)
    launcher: Option<launcher::Config>, // 없으면 hub는 node를 띄우지 않는다(0025).
}

impl Default for Config {
    fn default() -> Self {
        Self {
            node_addr: "127.0.0.1:9001".into(),
            gw_addr: "127.0.0.1:9002".into(),
            operator_addr: "127.0.0.1:9004".into(),
            zones: vec![Zone {
                x: [0.0, WORLD_MAX],
                y: [0.0, WORLD_MAX],
            }],
            metrics_addr: None,
            spawns: None,
            halo: 16.0,
            interest: 20.0,
            launcher: None,
        }
    }
}

struct Node {
    id: u32,
    tx: PeerSender,
    assigned: bool, // Welcome을 보내기 전에는 entity와 소유 변경을 보내지 않는다.
}

fn spawn_destination(
    zones: &Zones,
    nodes: &HashMap<PeerId, Node>,
    x: f32,
    y: f32,
) -> (u32, Option<(PeerId, u32)>) {
    let zone = zones.zone_of(x, y);
    (zone, zones.owner(zone).map(|p| (p, nodes[&p].id)))
}

fn assign_nodes(
    zones: &mut Zones,
    nodes: &mut HashMap<PeerId, Node>,
    entities: &Entities,
    now: u64,
) -> Option<u64> {
    while let Some((peer, zone, range)) = zones.assign(now) {
        let node = nodes.get_mut(&peer).unwrap();
        node.assigned = true;
        let halo = zones.halo();
        let snapshot = entities.reaching(&range, halo);
        let Zone {
            x: [x_min, x_max],
            y: [y_min, y_max],
        } = range;
        info!(
            ?peer,
            node = node.id,
            zone,
            entities = snapshot.len(),
            "assigned"
        );
        let packet = Packet {
            body: Some(Body::Welcome(Welcome {
                node: node.id,
                zone,
                x_min,
                x_max,
                y_min,
                y_max,
                entities: snapshot,
                halo,
            })),
        };
        if let Err(e) = node.tx.send(Channel::Large, packet.encode_to_vec().into()) {
            warn!(?peer, error = %e, "send welcome failed");
        }
    }
    zones.next_assignment_time()
}

/// 구역을 맡은 node와 대기 node를 기다리는 자리로 바라는 node 수를 launcher에 알린다.
fn want_nodes(launcher: &Option<Launcher>, zones: &Zones, nodes: &HashMap<PeerId, Node>) {
    if let Some(l) = launcher {
        l.want(
            nodes.values().filter(|n| n.assigned).count() as u32,
            zones.vacancies(),
            nodes.len() as u32,
        );
    }
}

/// tick에 끝나지 않은 구역 배치와 생길 구역을 담은 ZoneLayout Packet
fn layout_packet(zones: &Zones, tick: u64, nodes: &HashMap<PeerId, Node>) -> Bytes {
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
                node: z.node.map(|p| nodes[&p].id),
                from_tick: z.from_tick,
                until_tick: z.until_tick,
                ..info(z.zone, z.range)
            })
            .collect(),
        standby_nodes: zones.standby_count(),
        pending: zones
            .pending()
            .map(|(zone, range)| info(zone, range))
            .collect(),
    };
    Bytes::from(
        Packet {
            body: Some(Body::ZoneLayout(layout)),
        }
        .encode_to_vec(),
    )
}

/// 구역 배치를 모든 운영자와 gw에 보낸다. gw는 풀지 않고 모든 클라이언트에 넘긴다.
/// 구역 수와 대기 node 수도 여기서 지표로 낸다. node가 내는 zone_bound를 세면, 은퇴한 node의 시계열이 Prometheus에 남을 때 구역이 더 세어진다(X2-255).
fn send_layout(
    zones: &Zones,
    tick: u64,
    nodes: &HashMap<PeerId, Node>,
    gws: &HashMap<PeerId, PeerSender>,
    operators: &HashMap<PeerId, PeerSender>,
) {
    // 소유 변경을 정할 때 옛 구역의 until_tick과 새 구역의 born이 함께 정해지니, 사라질 구역을 빼면 바뀐 뒤의 구역 수다.
    gauge!("zones").set(
        zones
            .layout(tick)
            .filter(|z| z.until_tick.is_none())
            .count() as f64,
    );
    gauge!("standby_nodes").set(zones.standby_count());
    let packet = layout_packet(zones, tick, nodes);
    for (peers, channel) in [(gws, Channel::Ordered), (operators, Channel::Large)] {
        for (peer, tx) in peers {
            if let Err(e) = tx.send(channel, packet.clone()) {
                warn!(?peer, error = %e, "send layout failed");
            }
        }
    }
}

/// 정해진 소유 변경을 로그로 남기고 ZoneOwner를 모든 node에 보낸 뒤, 새 구역으로 온 spawn을 쥐고 있었으면 새 소유 node에 넘기고 구역 배치를 알린다.
/// 새 구역마다 소유 node를, 없어지는 옛 구역마다 소유 node 없음을 알린다. ZoneOwner와 같은 Ordered라 spawn은 그 뒤에 닿고, node는 from_tick부터 움직인다.
fn zone_owner_changed(
    h: Handoff,
    now_tick: u64,
    zones: &Zones,
    nodes: &HashMap<PeerId, Node>,
    gws: &HashMap<PeerId, PeerSender>,
    operators: &HashMap<PeerId, PeerSender>,
    entities: &mut Entities,
) {
    // 옛 소유 node는 이미 끊겼을 수 있다.
    let id = |peer: &PeerId| nodes.get(peer).map(|n| n.id);
    let old: Vec<_> = h
        .old
        .iter()
        .map(|(zone, owner)| (zone, owner.as_ref().and_then(id)))
        .collect();
    let new: Vec<_> = h
        .new
        .iter()
        .map(|(zone, to)| (zone, nodes[to].id))
        .collect();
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
        for (other, n) in nodes.iter().filter(|(_, n)| n.assigned) {
            if let Err(e) = n.tx.send(Channel::Ordered, owner.clone()) {
                warn!(peer = ?other, error = %e, "send to node failed");
            }
        }
    }
    for (zone, to) in &h.new {
        send(
            entities.owner_changed(zones, *zone, (*to, nodes[to].id)),
            nodes,
            gws,
            operators,
        );
    }
    send_layout(zones, now_tick, nodes, gws, operators);
}

/// entity table이 돌려준 보낼 것을 보낸다.
fn send(
    outs: impl IntoIterator<Item = Out>,
    nodes: &HashMap<PeerId, Node>,
    gws: &HashMap<PeerId, PeerSender>,
    operators: &HashMap<PeerId, PeerSender>,
) {
    for Out {
        to,
        channel,
        head,
        body,
    } in outs
    {
        match to {
            To::Node(peer) => {
                if let Err(e) = nodes[&peer].tx.send_with_head(channel, head, body) {
                    warn!(?peer, error = %e, "send to node failed");
                }
            }
            To::Gw(peer) => {
                if let Err(e) = gws[&peer].send_with_head(channel, head, body) {
                    warn!(?peer, error = %e, "send to gw failed");
                }
            }
            To::Operators => {
                for (peer, tx) in operators {
                    if let Err(e) = tx.send_with_head(channel, head.clone(), body.clone()) {
                        warn!(?peer, error = %e, "send to operator failed");
                    }
                }
            }
            To::All => {
                for (peer, tx) in nodes
                    .iter()
                    .filter(|(_, n)| n.assigned)
                    .map(|(peer, n)| (peer, &n.tx))
                    .chain(gws)
                    .chain(operators)
                {
                    if let Err(e) = tx.send_with_head(channel, head.clone(), body.clone()) {
                        warn!(?peer, error = %e, "send despawn failed");
                    }
                }
            }
        }
    }
}

/// 입구의 events가 깨우면 그쪽에 쌓인 이벤트를 `MAX_EVENT_BATCH`까지 처리한 뒤 모든 UDP 연결에 flush한다.
/// 타이머에서 flush하지 않아 묶어도 늦어지지 않고, ZoneOwner가 소유 변경이 정해진 묶음에서 떠난다(docs/specs/world/zone-handoff.md).
/// 구역 소유와 그 변경 절차는 zones가, entity table은 entities가 맡는다.
async fn run(
    mut zones: Zones,
    mut node_events: mpsc::UnboundedReceiver<Event>,
    mut gw_events: mpsc::UnboundedReceiver<Event>,
    mut operator_events: mpsc::UnboundedReceiver<Event>,
    mut entities: Entities,
    launcher: Option<Launcher>,
) {
    let start = Instant::now(); // hub 시계의 0. tick 번호 = 흐른 시간 ÷ SIM_TICK
    let micros = || start.elapsed().as_micros() as u64;
    let now_tick = || micros() / SIM_TICK.as_micros() as u64;
    let mut nodes: HashMap<PeerId, Node> = HashMap::new();
    let mut next_node = 0; // 다음 접속에 매길 node id
    let mut gws: HashMap<PeerId, PeerSender> = HashMap::new(); // peer → sender
    let mut operators = HashMap::new();
    let entity_count = gauge!("entities");
    let mut next_assignment: Option<u64> = None;
    want_nodes(&launcher, &zones, &nodes);
    loop {
        tokio::select! {
            _ = async { tokio::time::sleep_until((start + Duration::from_micros(next_assignment.unwrap())).into()).await }, if next_assignment.is_some() => {
                next_assignment = assign_nodes(&mut zones, &mut nodes, &entities, micros());
                send_layout(&zones, now_tick(), &nodes, &gws, &operators);
            }
            Some(first) = node_events.recv() => for event in batch(first, &mut node_events) {
                match event {
                    Event::Connected { peer, tx } => {
                        let node = next_node;
                        next_node += 1;
                        info!(?peer, node, "node connected");
                        nodes.insert(peer, Node { id: node, tx, assigned: false });
                    }
                    // 맡은 구역의 Welcome을 모두 받았다. 새 node와 옛 소유 node에 Probe를 보내 RTT를 잰다.
                    Event::LargeAcked { peer } => {
                        let probe = Bytes::from(Packet { body: Some(Body::Probe(Probe { hub_time: micros() })) }.encode_to_vec());
                        for p in zones.large_acked(peer) {
                            if let Err(e) = nodes[p].tx.send_now(Channel::Unordered, probe.clone()) {
                                warn!(peer = ?p, error = %e, "send to node failed");
                            }
                        }
                    }
                    // payload는 Update와 entity 메시지를 다시 인코딩하지 않고 넘길 때 쓴다. Bytes clone은 참조 카운트만 늘린다.
                    Event::Message { peer, payload, .. } => match Packet::decode(payload.clone()) {
                        Ok(Packet {
                            body: Some(Body::TimeSync(sync)),
                        }) => {
                            // 받는 즉시 시각을 적고 보내, 답이 net tick을 기다리지 않게 한다.
                            let reply = TimeSyncReply { sender_time: sync.sender_time, hub_time: micros() };
                            if let Err(e) = nodes[&peer].tx.send_now(Channel::Unreliable, Bytes::from(Packet { body: Some(Body::TimeSyncReply(reply)) }.encode_to_vec())) {
                                warn!(?peer, error = %e, "send to node failed");
                            }
                        }
                        Ok(Packet {
                            body: Some(Body::Join(_)),
                        }) => {
                            let before = zones.standby_count();
                            zones.join(peer);
                            next_assignment = assign_nodes(&mut zones, &mut nodes, &entities, micros());
                            if zones.standby_count() != before {
                                send_layout(&zones, now_tick(), &nodes, &gws, &operators);
                            }
                        }
                        // Probe 회신이 다 모이면 소유 node를 바꿀 tick을 정해 모든 node에 알린다.
                        Ok(Packet {
                            body: Some(Body::Probe(Probe { hub_time })),
                        }) => {
                            if let Some(h) = zones.probe_returned(peer, hub_time, micros()) {
                                zone_owner_changed(h, now_tick(), &zones, &nodes, &gws, &operators, &mut entities);
                            }
                        }
                        Ok(Packet {
                            body: Some(Body::Update(u)),
                        }) => {
                            if let Ok(outs) = entities.update(&zones, peer, payload, u, now_tick()) {
                                send(outs, &nodes, &gws, &operators);
                            }
                        }
                        Ok(Packet { body: Some(Body::Spawn(request)) }) => {
                            let (zone, owner) = spawn_destination(&zones, &nodes, request.x, request.y);
                            send(entities.node_spawn(request, zone, owner), &nodes, &gws, &operators);
                        }
                        Ok(Packet { body: Some(Body::Despawn(d)) }) => {
                            send(entities.node_despawn(&zones, d, payload, now_tick()), &nodes, &gws, &operators);
                        }
                        Ok(Packet {
                            body: Some(Body::EntityMessage(EntityMessage { id, .. })),
                        }) => {
                            send(entities.node_message(&zones, id, now_tick(), payload), &nodes, &gws, &operators);
                        }
                        Ok(packet) => warn!(?peer, ?packet, "unexpected packet"),
                        Err(e) => warn!(?peer, error = %e, "bad packet"),
                    },
                    Event::Disconnected { peer, reason } => {
                        info!(?peer, ?reason, "node disconnected");
                        nodes.remove(&peer);
                        let before = zones.standby_count();
                        let left = zones.left(peer, micros());
                        next_assignment = assign_nodes(&mut zones, &mut nodes, &entities, micros());
                        match left {
                            Left::Handoff(h) => zone_owner_changed(h, now_tick(), &zones, &nodes, &gws, &operators, &mut entities),
                            Left::LayoutChanged => send_layout(&zones, now_tick(), &nodes, &gws, &operators),
                            Left::Unchanged if before != zones.standby_count() => send_layout(&zones, now_tick(), &nodes, &gws, &operators),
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
                            // 그 tick의 권한 node가 아니라 가장 최근에 정해진 소유 node에 넘긴다. 이양이 정해진 구역의 옛 소유 node는 마지막 tick 뒤에 받은 spawn을 움직이지 않고 끝난다.
                            Ok(Packet {
                                body: Some(Body::Spawn(request)),
                            }) => {
                                let (zone, owner) = spawn_destination(&zones, &nodes, request.x, request.y);
                                let outs = entities.spawn((peer, client), request, zone, owner, || layout_packet(&zones, now_tick(), &nodes));
                                send(outs, &nodes, &gws, &operators);
                            }
                            Ok(Packet { body: Some(Body::Split(_) | Body::Merge(_) | Body::Replace(_)) }) => {}
                            Ok(Packet {
                                body: Some(Body::Input(Input { id, tick, .. })),
                            }) => {
                                send(entities.input(&zones, (peer, client), id, tick, payload), &nodes, &gws, &operators);
                            }
                            Ok(Packet {
                                body: Some(Body::EntityMessage(m)),
                            }) => {
                                send(entities.client_message(&zones, (peer, client), m, now_tick()), &nodes, &gws, &operators);
                            }
                            // 클라이언트도 node처럼 hub 시계에 맞춘다(docs/specs/world/clock.md). 받는 즉시 시각을 적고 그 클라이언트에 보낸다.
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
                            send(entities.client_left(peer, client), &nodes, &gws, &operators);
                        }
                        Ok(packet) => warn!(?peer, ?packet, "unexpected packet"),
                        Err(e) => warn!(?peer, error = %e, "bad packet"),
                    },
                    Event::Disconnected { peer, reason } => {
                        gws.remove(&peer);
                        info!(?peer, ?reason, total = gws.len(), "gw disconnected");
                        send(entities.gw_disconnected(peer), &nodes, &gws, &operators);
                    }
                }
            },
            Some(first) = operator_events.recv() => for event in batch(first, &mut operator_events) {
                match event {
                    // 붙은 운영자가 다음 변경을 기다리지 않고 구역 배치와 대기 node 수를 안다.
                    Event::Connected { peer, tx } => {
                        if let Err(e) = tx.send(Channel::Large, layout_packet(&zones, now_tick(), &nodes)) {
                            warn!(?peer, error = %e, "send layout failed");
                        }
                        operators.insert(peer, tx);
                    }
                    Event::Disconnected { peer, .. } => { operators.remove(&peer); }
                    Event::LargeAcked { .. } => {}
                    Event::Message { peer, payload, .. } => {
                        let result = match Packet::decode(payload) {
                            Ok(Packet { body: Some(Body::Split(Split { zone })) }) =>
                                zones.split(zone, entities.positions(), micros()).map(|cut| {
                                    info!(?peer, zone, axis = ?cut.axis, at = cut.at, counts = ?cut.counts, new = ?cut.zones, "split");
                                }),
                            Ok(Packet { body: Some(Body::Merge(Merge { a, b })) }) =>
                                zones.merge(a, b, micros()).map(|new| info!(?peer, a, b, ?new, "merge")),
                            Ok(Packet { body: Some(Body::Replace(Replace { zone })) }) => zones.replace(zone, micros()),
                            _ => { warn!(?peer, "unexpected operator packet"); continue; }
                        };
                        match result {
                            Ok(()) => {
                                next_assignment = assign_nodes(&mut zones, &mut nodes, &entities, micros());
                                send_layout(&zones, now_tick(), &nodes, &gws, &operators);
                            }
                            Err(reason) => {
                                let reply = x2::proto::RequestRejected { reason: format!("{reason:?}") };
                                let packet = Packet { body: Some(Body::RequestRejected(reply)) };
                                if let Err(e) = operators[&peer].send(Channel::Ordered, packet.encode_to_vec().into()) {
                                    warn!(?peer, error = %e, "send rejection failed");
                                }
                            }
                        }
                    }
                }
            },
            else => break,
        }
        // 한쪽 이벤트가 다른 쪽으로 가는 메시지를 만들므로 양쪽 모두에 flush한다.
        // 실패는 serve가 끝난 것이고, 그 끝은 events가 닫혀 온다.
        for tx in nodes.values().map(|n| &n.tx).chain(gws.values()) {
            let _ = tx.flush();
        }
        // entity table을 바꾸는 곳이 여럿이라 묶음마다 크기를 적는다.
        entity_count.set(entities.len() as f64);
        want_nodes(&launcher, &zones, &nodes);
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
    // 게임이 정한 spawn 요청은 요청한 클라이언트 없이 쥐고 시작해, 구역의 소유 node가 정해지면 넘긴다(docs/specs/world/entity-lifecycle.md).
    let held = match &config.spawns {
        Some(path) => {
            Spawns::decode(Bytes::from(std::fs::read(path)?))
                .map_err(|e| Error::Config(format!("{path}: {e}")))?
                .spawns
        }
        None => Vec::new(),
    };
    let node_socket = udp::bind(&config.node_addr).await?;
    let gw_socket = udp::bind(&config.gw_addr).await?;
    let operator_listener = TcpListener::bind(&config.operator_addr).await?;
    let (node_tx, node_rx) = mpsc::unbounded_channel();
    let (gw_tx, gw_rx) = mpsc::unbounded_channel();
    let (operator_tx, operator_rx) = mpsc::unbounded_channel();
    info!(
        node = config.node_addr,
        gw = config.gw_addr,
        operator = config.operator_addr,
        "hub listening"
    );
    // hub는 사설망에만 있어 두 serve 모두 peer 수에 상한을 두지 않는다 (docs/specs/deployment.md).
    let node_serve = tokio::spawn(udp::serve(
        node_socket,
        "node",
        node_tx,
        tokio::signal::ctrl_c(),
        NODE_TIMEOUT,
        NODE_NET_TICK,
        None,
    ));
    let gw_serve = tokio::spawn(udp::serve(
        gw_socket,
        "gw",
        gw_tx,
        tokio::signal::ctrl_c(),
        GW_TIMEOUT,
        GW_NET_TICK,
        None,
    ));
    let operator_serve = tokio::spawn(tcp::serve(
        operator_listener,
        operator_tx,
        tokio::signal::ctrl_c(),
        OPERATOR_IDLE,
        mpsc::channel(1).0,
    ));
    let launcher = config.launcher.map(Launcher::spawn);
    run(
        zones,
        node_rx,
        gw_rx,
        operator_rx,
        Entities::new(held, config.interest),
        launcher,
    )
    .await;
    operator_serve
        .await
        .expect("operator tcp::serve panicked")?;
    node_serve.await.expect("node udp::serve panicked")?;
    gw_serve.await.expect("gw udp::serve panicked")
}

#[cfg(test)]
mod operator_tests;
