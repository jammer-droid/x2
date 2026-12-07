//! 받은 메시지를 같은 채널로 되돌리는 UDP echo 서버. check 예제를 X2_ECHO로 여기에 붙인다.
//!
//! 사용: `cargo run --example echo -- 0.0.0.0:9003`
//! 연결이 끝나면 받은 메시지 수를 찍는다. check는 한 run에 채널 하나만 보내므로, 클라이언트가 돌려받은 수와 견주면
//! 올라가는 방향과 내려오는 방향의 유실이 나뉜다.

use std::collections::HashMap;
use std::time::Duration;

use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::info;
use x2::error::Result;
use x2::net::{Event, PeerId, PeerSender, udp};

const IDLE: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(20);

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let addr = std::env::args().nth(1).expect("usage: echo <bind addr>");
    let socket = UdpSocket::bind(&addr).await?;
    info!(listen = %socket.local_addr()?, "echo");
    let (events_tx, mut events) = mpsc::unbounded_channel();
    tokio::spawn(udp::serve(
        socket,
        "client",
        events_tx,
        std::future::pending::<()>(),
        IDLE,
        TICK,
        None,
    ));

    // peer마다 되돌릴 PeerSender와 받은 메시지 수
    let mut peers = HashMap::new();
    while let Some(event) = events.recv().await {
        handle(&mut peers, event)?;
        // 한 패킷에서 온 메시지를 마저 받고 flush해서, 받은 패킷 하나가 되돌리는 패킷 하나가 되게 한다.
        while let Ok(event) = events.try_recv() {
            handle(&mut peers, event)?;
        }
        for (tx, _) in peers.values() {
            tx.flush()?;
        }
    }
    Ok(())
}

fn handle(peers: &mut HashMap<PeerId, (PeerSender, u32)>, event: Event) -> Result<()> {
    match event {
        Event::Connected { peer, tx } => {
            info!(?peer, "connected");
            peers.insert(peer, (tx, 0));
        }
        Event::Message {
            peer,
            channel,
            payload,
        } => {
            let (tx, received) = peers.get_mut(&peer).expect("message before connected");
            *received += 1;
            tx.send(channel, payload)?;
        }
        Event::LargeAcked { .. } => {}
        Event::Disconnected { peer, reason } => {
            let (_, received) = peers.remove(&peer).expect("disconnect before connected");
            info!(?peer, ?reason, received, "disconnected");
        }
    }
    Ok(())
}
