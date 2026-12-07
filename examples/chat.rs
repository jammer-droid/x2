use std::collections::HashMap;
use std::time::Duration;

use bytes::Bytes;
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::mpsc;
use tracing::{info, warn};
use x2::error::Result;
use x2::net::{Channel, Event, PeerId, PeerSender, tcp, udp};

const IDLE: Duration = Duration::from_secs(10);
// UDP는 tick마다 재전송 여부를 보고 heartbeat를 보낸다. RTO(최소 50ms)보다 길면 재전송이 늦어진다.
const TICK: Duration = Duration::from_millis(50);
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

async fn chat(mut events: mpsc::UnboundedReceiver<Event>, _done: mpsc::Sender<()>) {
    // _done은 쓰지 않고 들고만 있다. chat이 끝날 때 drop되어 main의 대기가 chat까지 포함한다.
    let mut peers: HashMap<PeerId, PeerSender> = HashMap::new();

    // tcp, udp serve와 접속 task가 쥔 sender가 전부 drop되면 None을 받고 멈춘다.
    while let Some(event) = events.recv().await {
        match event {
            Event::Connected { peer, tx } => {
                peers.insert(peer, tx);
                info!(peer = ?peer, total = peers.len(), "joined");
            }
            Event::Message { peer, payload, .. } => {
                let msg = Bytes::from(format!("{peer:?}: {}", String::from_utf8_lossy(&payload)));
                for (id, tx) in &peers {
                    if *id == peer {
                        continue;
                    }
                    // 앞에 "{peer:?}: "가 붙어서 MAX_MESSAGE_LEN 근처 입력은 여기서 TooLarge가 된다.
                    if let Err(e) = tx.send(Channel::Ordered, msg.clone()) {
                        warn!(peer = ?id, error = %e, "send failed");
                    }
                }
            }
            Event::LargeAcked { .. } => {}
            Event::Disconnected { peer, reason } => {
                peers.remove(&peer);
                info!(peer = ?peer, ?reason, total = peers.len(), "left");
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    // 프로토콜이 다르면 같은 포트 번호를 함께 쓸 수 있다.
    let listener = TcpListener::bind("127.0.0.1:8080").await?;
    let socket = UdpSocket::bind("127.0.0.1:8080").await?;
    let (events_tx, events_rx) = mpsc::unbounded_channel::<Event>();
    let (done_tx, mut done_rx) = mpsc::channel::<()>(1); // 신호만 전달, 내부 버퍼 크기 1

    tokio::spawn(chat(events_rx, done_tx.clone()));

    // ctrl_c()는 부를 때마다 따로 기다리는 future를 만들고, Ctrl-C 한 번에 모두 끝난다.
    // 한쪽 serve가 에러를 내면 try_join!이 다른 쪽을 drop하고 에러를 돌려준다.
    // udp::serve는 task 하나라 반환하면 끝난 것이므로 done을 받지 않는다.
    tokio::try_join!(
        tcp::serve(
            listener,
            events_tx.clone(),
            tokio::signal::ctrl_c(),
            IDLE,
            done_tx
        ),
        udp::serve(
            socket,
            "client",
            events_tx,
            tokio::signal::ctrl_c(),
            IDLE,
            TICK,
            None
        ),
    )?;

    // 읽지 않는 TCP 클라이언트가 있으면 쓰기 task가 write_all에서 끝나지 않는다.
    // 기한이 지나면 main이 return하고, 런타임이 남은 task를 .await 지점에서 drop한다.
    match tokio::time::timeout(SHUTDOWN_GRACE, done_rx.recv()).await {
        Ok(_) => info!("all tasks finished"), // None이 오면 전부 끝난 것
        Err(_) => warn!(grace = ?SHUTDOWN_GRACE, "shutdown timed out"),
    }

    info!("server stopped");
    Ok(())
}
