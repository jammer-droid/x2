use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use tokio::io::{self, AsyncBufReadExt, BufReader};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tracing::{info, warn};
use x2::error::Result;
use x2::net::{Delivery, Event, udp};

// examples/chat.rs와 같은 값
const IDLE: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(50);

/// chat 서버에 UDP로 붙어 stdin 한 줄을 ReliableOrdered 메시지 하나로 보낸다.
/// 사용: cargo run --example chat_client [서버 주소, 기본 127.0.0.1:8080]
#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let server: SocketAddr = std::env::args()
        .nth(1)
        .as_deref()
        .unwrap_or("127.0.0.1:8080")
        .parse()
        .expect("서버 주소 형식: 127.0.0.1:8080");
    let socket = UdpSocket::bind("127.0.0.1:0").await?;
    let (events_tx, mut events) = mpsc::unbounded_channel();
    let (stop_tx, stop_rx) = oneshot::channel::<()>();

    let net = tokio::spawn(udp::connect(
        socket,
        server,
        events_tx,
        async {
            let _ = stop_rx.await;
        },
        IDLE,
        TICK,
    ));

    let mut lines = BufReader::new(io::stdin()).lines();
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);
    let mut tx = None;

    // 연결된 뒤에만 stdin을 읽는다. stdin이 닫히거나 Ctrl-C면 disconnect를 보내고 끝낸다.
    // 서버가 끊거나 연결에 실패하면 events가 알려준다.
    loop {
        tokio::select! {
            event = events.recv() => match event {
                Some(Event::Connected { peer, tx: peer_tx }) => {
                    info!(peer = ?peer, "connected");
                    tx = Some(peer_tx);
                }
                Some(Event::Message { payload, .. }) => {
                    println!("{}", String::from_utf8_lossy(&payload));
                }
                Some(Event::Disconnected { peer, reason }) => {
                    info!(peer = ?peer, ?reason, "disconnected");
                    break;
                }
                None => break,
            },
            line = lines.next_line(), if tx.is_some() => {
                let Some(line) = line? else { break };
                let tx = tx.as_ref().expect("if tx.is_some()로 걸렀다");
                if let Err(e) = tx.send(Delivery::ReliableOrdered, Bytes::from(line)) {
                    warn!(error = %e, "send failed");
                }
            }
            _ = &mut ctrl_c => break,
        }
    }

    let _ = stop_tx.send(());
    net.await.expect("net task panicked")
}
