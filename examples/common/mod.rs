//! 손실 프록시를 사이에 둔 udp::serve와 udp::connect. loss_check와 large_check가 같이 쓴다.
//!
//! 클라이언트는 서버 대신 중계 프록시에 connect한다. 프록시는 방향마다 LOSS 설정으로 datagram을 버리고, 복제하고, 늦춘다.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::warn;
use x2::error::{Error, Result};
use x2::net::{Event, PeerSender, udp};

const IDLE: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(20);

/// rnet u6-ordered에서 쓰던 값. 반대 방향은 seed만 99로 바꾼다.
const LOSS: LossyConfig = LossyConfig {
    drop_rate: 0.3,
    dup_rate: 0.15,
    min_delay: Duration::from_millis(10),
    max_delay: Duration::from_millis(80),
    seed: 42,
};

/// 한 프로세스에서 udp::serve, 프록시, udp::connect를 띄운다.
/// 클라이언트의 PeerSender와 서버의 events를 돌려준다.
pub async fn start() -> Result<(PeerSender, mpsc::UnboundedReceiver<Event>)> {
    let server_sock = UdpSocket::bind("127.0.0.1:0").await?;
    let server_addr = server_sock.local_addr()?;
    let proxy_sock = UdpSocket::bind("127.0.0.1:0").await?;
    let proxy_addr = proxy_sock.local_addr()?;
    let client_sock = UdpSocket::bind("127.0.0.1:0").await?;
    let (server_events_tx, server_events) = mpsc::unbounded_channel();
    let (client_events_tx, mut client_events) = mpsc::unbounded_channel();

    tokio::spawn(udp::serve(
        server_sock,
        server_events_tx,
        std::future::pending::<()>(),
        IDLE,
        TICK,
    ));
    tokio::spawn(proxy(proxy_sock, server_addr)); // 프록시한테는 서버 주소를 알려줌
    tokio::spawn(udp::connect(
        client_sock,
        proxy_addr, // 클라이언트는 프록시 주소에 connect
        client_events_tx,
        std::future::pending::<()>(),
        IDLE,
        TICK,
    ));

    // connect가 accept를 받지 못하고 끝나면 events가 닫힌다.
    let Some(Event::Connected { tx, .. }) = client_events.recv().await else {
        return Err(Error::Timeout);
    };
    Ok((tx, server_events))
}

/// 소켓 하나로 클라이언트와 서버 사이를 중계한다. 보낸 주소가 서버면 클라이언트로, 아니면 서버로 넘긴다.
/// 클라이언트는 마지막으로 패킷을 보낸 주소 하나만 기억한다.
async fn proxy(socket: UdpSocket, server: SocketAddr) -> Result<()> {
    let socket = Arc::new(socket);
    let mut to_server = LossySender::new(Arc::clone(&socket), LOSS);
    let mut to_client = LossySender::new(Arc::clone(&socket), LossyConfig { seed: 99, ..LOSS });
    let mut buf = [0u8; udp::MAX_PACKET_SIZE];
    let mut client = None;
    loop {
        let (len, from) = socket.recv_from(&mut buf).await?;
        if from == server {
            if let Some(client) = client {
                to_client.send(&buf[..len], client);
            }
        } else {
            client = Some(from);
            to_server.send(&buf[..len], server);
        }
    }
}

#[derive(Clone, Copy)]
struct LossyConfig {
    drop_rate: f64,
    dup_rate: f64,
    min_delay: Duration,
    max_delay: Duration,
    seed: u64,
}

/// rnet udp.rs의 LossySender. 보낼 때마다 버릴지, 두 번 보낼지, 얼마나 늦출지를 rng로 정한다.
struct LossySender {
    socket: Arc<UdpSocket>,
    config: LossyConfig,
    rng: StdRng,
}

impl LossySender {
    fn new(socket: Arc<UdpSocket>, config: LossyConfig) -> Self {
        Self {
            socket,
            config,
            rng: StdRng::seed_from_u64(config.seed),
        }
    }

    fn send(&mut self, buf: &[u8], addr: SocketAddr) {
        // 1. drop 판정이면 즉시 return
        if self.rng.random_bool(self.config.drop_rate) {
            return;
        }

        // 2. 전송 횟수 결정
        let send_count: usize = if self.rng.random_bool(self.config.dup_rate) {
            2
        } else {
            1
        };

        // 3. 전송. 복사본마다 지연을 따로 뽑으므로 순서가 바뀔 수 있다.
        for _ in 1..=send_count {
            let delay = self
                .rng
                .random_range(self.config.min_delay..=self.config.max_delay);
            let socket = Arc::clone(&self.socket);
            let data = Bytes::copy_from_slice(buf);
            tokio::spawn(async move {
                tokio::time::sleep(delay).await;
                if let Err(e) = socket.send_to(&data, addr).await {
                    warn!(peer = %addr, error = %e, "proxy send failed");
                }
            });
        }
    }
}
