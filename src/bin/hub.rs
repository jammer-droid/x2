use std::collections::HashMap;
use std::time::{Duration, Instant};

use bytes::Bytes;
use prost::Message;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};
use x2::SIM_TICK;
use x2::error::Result;
use x2::net::{Channel, Event, PeerId, PeerSender, udp};
use x2::proto::packet::Body;
use x2::proto::{EntityState, Packet, TimeSyncReply, Update};

const NODE_ADDR: &str = "127.0.0.1:9001";
const NODE_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. node의 시뮬레이션 tick과는 뜻이 다르다.
const NODE_NET_TICK: Duration = Duration::from_millis(50);
const GW_ADDR: &str = "127.0.0.1:9002";
const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);
// hub의 현재 tick보다 이만큼까지 앞선 Update는 받는다. 조금 앞선 node의 tick N은 hub tick N−1에 도착하므로 1은 있어야 하고,
// 동기화가 내는 앞섬(최악 20ms 안팎)은 1 tick 안이다. 1을 여유로 더했다.
const MAX_LEAD_TICKS: u64 = 2;

/// entity table을 소유하고 node 쪽과 gw 쪽 events를 하나씩 처리한다. 두 serve가 끝나 sender가 모두 drop되면 멈춘다.
async fn run(mut node_events: mpsc::UnboundedReceiver<Event>, mut gw_events: mpsc::UnboundedReceiver<Event>) {
    let start = Instant::now(); // hub 시계의 0. tick 번호 = 흐른 시간 ÷ SIM_TICK
    let mut entities: HashMap<u32, Update> = HashMap::new(); // entity table
    let mut nodes: HashMap<PeerId, PeerSender> = HashMap::new();
    let mut gw: Option<PeerSender> = None;
    loop {
        tokio::select! {
            Some(event) = node_events.recv() => match event {
                Event::Connected { peer, tx } => {
                    info!(?peer, "node connected");
                    nodes.insert(peer, tx);
                }
                Event::Message { peer, payload, .. } => match Packet::decode(payload) {
                    Ok(Packet {
                        body: Some(Body::TimeSync(sync)),
                    }) => {
                        // 받는 즉시 시각을 적고 flush해, 답이 net tick을 기다리지 않게 한다.
                        let reply = TimeSyncReply { node_time: sync.node_time, hub_time: start.elapsed().as_micros() as u64 };
                        let packet = Packet { body: Some(Body::TimeSyncReply(reply)) };
                        if let Some(node) = nodes.get(&peer)
                            && let Err(e) = node.send(Channel::Unreliable, Bytes::from(packet.encode_to_vec())).and_then(|()| node.flush())
                        {
                            warn!(?peer, error = %e, "send to node failed");
                        }
                    }
                    Ok(Packet {
                        body: Some(Body::Update(u)),
                    }) => {
                        let now_tick = (start.elapsed().as_micros() / SIM_TICK.as_micros()) as u64;
                        // 늦게 온 것과 중복은 저장된 tick보다 새롭지 않다.
                        let stale = entities.get(&u.id).is_some_and(|old| u.tick <= old.tick);
                        if stale || u.tick > now_tick + MAX_LEAD_TICKS {
                            debug!(?peer, id = u.id, tick = u.tick, now_tick, "update dropped");
                            continue;
                        }
                        entities.insert(u.id, u);
                        info!(?peer, id = u.id, tick = u.tick, now_tick, x = u.x, y = u.y, "update");
                        if let Some(gw) = &gw {
                            // G4 전까지 node는 하나라 권한 node는 늘 0이다.
                            let state = EntityState { update: Some(u), node: 0 };
                            let packet = Packet { body: Some(Body::EntityState(state)) };
                            if let Err(e) = gw.send(Channel::Unreliable, Bytes::from(packet.encode_to_vec())).and_then(|()| gw.flush()) {
                                warn!(error = %e, "send to gw failed");
                            }
                        }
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
                    info!(?peer, "gw connected");
                    gw = Some(tx);
                }
                Event::Message { peer, .. } => warn!(?peer, "unexpected message from gw"),
                Event::Disconnected { peer, reason } => {
                    info!(?peer, ?reason, "gw disconnected");
                    gw = None;
                }
            },
            else => break,
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let node_socket = UdpSocket::bind(NODE_ADDR).await?;
    let gw_socket = UdpSocket::bind(GW_ADDR).await?;
    let (node_tx, node_rx) = mpsc::unbounded_channel();
    let (gw_tx, gw_rx) = mpsc::unbounded_channel();
    info!(node = NODE_ADDR, gw = GW_ADDR, "hub listening");
    let node_serve = tokio::spawn(udp::serve(node_socket, node_tx, tokio::signal::ctrl_c(), NODE_TIMEOUT, NODE_NET_TICK));
    let gw_serve = tokio::spawn(udp::serve(gw_socket, gw_tx, tokio::signal::ctrl_c(), GW_TIMEOUT, GW_NET_TICK));
    run(node_rx, gw_rx).await;
    node_serve.await.expect("node udp::serve panicked")?;
    gw_serve.await.expect("gw udp::serve panicked")
}
