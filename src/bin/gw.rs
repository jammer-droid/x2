use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{info, warn};
use x2::error::Result;
use x2::net::{Event, PeerId, PeerSender, udp};

const HUB_TIMEOUT: Duration = Duration::from_secs(10);
const HUB_NET_TICK: Duration = Duration::from_millis(50);
const CLIENT_TIMEOUT: Duration = Duration::from_secs(10);
const CLIENT_NET_TICK: Duration = Duration::from_millis(50);

/// `--config`로 읽는 gw 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    hubs: Vec<String>,   // 붙을 hub 주소들. hub 샤딩의 이음매로, 지금은 1개다(ADR 0008).
    client_addr: String, // 클라이언트가 붙는 bind 주소
}

impl Default for Config {
    fn default() -> Self {
        Self { hubs: vec!["127.0.0.1:9002".into()], client_addr: "127.0.0.1:9003".into() }
    }
}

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
    let config: Config = x2::config::load()?;
    let client_socket = UdpSocket::bind(&config.client_addr).await?;
    let (hub_tx, hub_rx) = mpsc::unbounded_channel();
    let (client_tx, client_rx) = mpsc::unbounded_channel();
    info!(hubs = ?config.hubs, clients = config.client_addr, "gw listening");
    // hub마다 connect 하나. events는 한 채널로 모은다.
    let mut hub_conns = Vec::new();
    for hub in &config.hubs {
        hub_conns.push(tokio::spawn(udp::connect(
            UdpSocket::bind("0.0.0.0:0").await?,
            x2::config::resolve(hub).await?,
            hub_tx.clone(),
            tokio::signal::ctrl_c(),
            HUB_TIMEOUT,
            HUB_NET_TICK,
        )));
    }
    drop(hub_tx); // connect가 모두 끝나면 hub_rx가 닫히게 한다.
    let client_serve = tokio::spawn(udp::serve(
        client_socket,
        client_tx,
        tokio::signal::ctrl_c(),
        CLIENT_TIMEOUT,
        CLIENT_NET_TICK,
    ));
    run(hub_rx, client_rx).await;
    for conn in hub_conns {
        conn.await.expect("hub udp::connect panicked")?;
    }
    client_serve.await.expect("client udp::serve panicked")
}
