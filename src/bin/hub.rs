use std::collections::HashMap;
use std::time::Duration;

use prost::Message;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{info, warn};
use x2::error::Result;
use x2::net::{Event, udp};
use x2::proto::packet::Body;
use x2::proto::{Packet, Update};

const NODE_ADDR: &str = "127.0.0.1:9001";
const NODE_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. node의 시뮬레이션 tick과는 뜻이 다르다.
const NODE_NET_TICK: Duration = Duration::from_millis(50);

/// entity table을 소유하고 events를 하나씩 처리한다. serve가 끝나 sender가 drop되면 멈춘다.
async fn run(mut node_events: mpsc::UnboundedReceiver<Event>) {
    let mut entities: HashMap<u32, Update> = HashMap::new(); // entity table
    while let Some(event) = node_events.recv().await {
        match event {
            Event::Connected { peer, .. } => info!(?peer, "node connected"),
            Event::Message { peer, payload } => match Packet::decode(payload) {
                Ok(Packet {
                    body: Some(Body::Update(u)),
                }) => {
                    entities.insert(u.id, u);
                    info!(id = u.id, x = u.x, y = u.y, "update");
                }
                Ok(Packet { body: None }) => warn!(?peer, "empty packet"),
                Err(e) => warn!(?peer, error = %e, "bad packet"),
            },
            Event::Disconnected { peer, reason } => info!(?peer, ?reason, "node disconnected"),
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let socket = UdpSocket::bind(NODE_ADDR).await?;
    let (node_tx, node_rx) = mpsc::unbounded_channel();
    info!(addr = NODE_ADDR, "hub listening for nodes");
    let serve = tokio::spawn(udp::serve(
        socket,
        node_tx,
        tokio::signal::ctrl_c(), // shutdown future
        NODE_TIMEOUT,
        NODE_NET_TICK,
    ));
    run(node_rx).await;
    serve.await.expect("udp::serve panicked")
}
