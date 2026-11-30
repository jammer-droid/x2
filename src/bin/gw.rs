use std::collections::HashMap;
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{info, warn};
use x2::error::Result;
use x2::net::{Event, PeerId, PeerSender, udp};

const HUB_ADDR: &str = "127.0.0.1:9002";
const HUB_TIMEOUT: Duration = Duration::from_secs(10);
const HUB_NET_TICK: Duration = Duration::from_millis(50);
const CLIENT_ADDR: &str = "127.0.0.1:9003";
const CLIENT_TIMEOUT: Duration = Duration::from_secs(10);
const CLIENT_NET_TICK: Duration = Duration::from_millis(50);

/// hub에서 온 payload를 풀지 않고, 받은 채널 그대로 붙어 있는 모든 클라이언트에게 넘긴다.
/// connect와 serve가 끝나 sender가 모두 drop되면 멈춘다.
async fn run(
    mut hub_events: mpsc::UnboundedReceiver<Event>,
    mut client_events: mpsc::UnboundedReceiver<Event>,
) {
    let mut clients: HashMap<PeerId, PeerSender> = HashMap::new();
    loop {
        tokio::select! {
            Some(event) = hub_events.recv() => match event {
                Event::Connected { peer, .. } => info!(?peer, "connected to hub"),
                Event::Message { channel, payload, .. } => {
                    for (peer, tx) in &clients {
                        // Bytes clone은 참조 카운트만 늘린다.
                        if let Err(e) = tx.send(channel, payload.clone()).and_then(|()| tx.flush()) {
                            warn!(?peer, error = %e, "send to client failed");
                        }
                    }
                }
                Event::Disconnected { peer, reason } => info!(?peer, ?reason, "hub disconnected"),
            },
            Some(event) = client_events.recv() => match event {
                Event::Connected { peer, tx } => {
                    clients.insert(peer, tx);
                    info!(?peer, total = clients.len(), "client connected");
                }
                Event::Message { peer, .. } => warn!(?peer, "unexpected message from client"),
                Event::Disconnected { peer, reason } => {
                    clients.remove(&peer);
                    info!(?peer, ?reason, total = clients.len(), "client disconnected");
                }
            },
            else => break,
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let client_addr = std::env::args().nth(1).unwrap_or(CLIENT_ADDR.into());
    let hub_socket = UdpSocket::bind("127.0.0.1:0").await?;
    let client_socket = UdpSocket::bind(&client_addr).await?;
    let (hub_tx, hub_rx) = mpsc::unbounded_channel();
    let (client_tx, client_rx) = mpsc::unbounded_channel();
    info!(hub = HUB_ADDR, clients = %client_addr, "gw listening");
    let hub_conn = tokio::spawn(udp::connect(
        hub_socket,
        HUB_ADDR.parse().unwrap(),
        hub_tx,
        tokio::signal::ctrl_c(),
        HUB_TIMEOUT,
        HUB_NET_TICK,
    ));
    let client_serve = tokio::spawn(udp::serve(
        client_socket,
        client_tx,
        tokio::signal::ctrl_c(),
        CLIENT_TIMEOUT,
        CLIENT_NET_TICK,
    ));
    run(hub_rx, client_rx).await;
    hub_conn.await.expect("hub udp::connect panicked")?;
    client_serve.await.expect("client udp::serve panicked")
}
