use std::collections::HashMap;
use std::time::Duration;

use bytes::Bytes;
use prost::Message;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{info, warn};
use x2::error::Result;
use x2::net::{Channel, Event, PeerSender, udp};
use x2::proto::packet::Body;
use x2::proto::{EntityState, Packet, Update};

const NODE_ADDR: &str = "127.0.0.1:9001";
const NODE_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. node의 시뮬레이션 tick과는 뜻이 다르다.
const NODE_NET_TICK: Duration = Duration::from_millis(50);
const GW_ADDR: &str = "127.0.0.1:9002";
const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);

/// entity table을 소유하고 node 쪽과 gw 쪽 events를 하나씩 처리한다. 두 serve가 끝나 sender가 모두 drop되면 멈춘다.
async fn run(mut node_events: mpsc::UnboundedReceiver<Event>, mut gw_events: mpsc::UnboundedReceiver<Event>) {
    let mut entities: HashMap<u32, Update> = HashMap::new(); // entity table
    let mut gw: Option<PeerSender> = None;
    loop {
        tokio::select! {
            Some(event) = node_events.recv() => match event {
                Event::Connected { peer, .. } => info!(?peer, "node connected"),
                Event::Message { peer, payload, .. } => match Packet::decode(payload) {
                    Ok(Packet {
                        body: Some(Body::Update(u)),
                    }) => {
                        entities.insert(u.id, u);
                        info!(id = u.id, x = u.x, y = u.y, "update");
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
                Event::Disconnected { peer, reason } => info!(?peer, ?reason, "node disconnected"),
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
