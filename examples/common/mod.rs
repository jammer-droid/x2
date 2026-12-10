//! UDP 확인 예제들이 같이 쓰는 연결. 손실 프록시를 사이에 둔 udp::serve와 udp::connect, 또는 원격 echo에 connect.
//!
//! 클라이언트는 서버 대신 중계 프록시에 connect한다. 프록시는 방향마다 LOSS 설정으로 datagram을 버리고, 복제하고, 늦춘다.
//! X2_ECHO=ip:port를 주면 로컬 서버 대신 그 주소의 echo(examples/echo.rs)에 connect한다. 프록시는 X2_PROXY를 줄 때만 앞에 둔다.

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
/// X2_ECHO가 있으면 클라이언트의 PeerSender와, echo가 되돌린 것을 받는 클라이언트의 events를 돌려준다.
pub async fn start() -> Result<(PeerSender, mpsc::UnboundedReceiver<Event>)> {
    if let Ok(echo) = std::env::var("X2_ECHO") {
        let echo: SocketAddr = echo.parse().expect("X2_ECHO must be ip:port");
        // 원격으로 내보내야 하므로 loopback이 아닌 주소에 bind한다.
        let server = if std::env::var_os("X2_PROXY").is_some() {
            spawn_proxy("0.0.0.0:0", echo).await?
        } else {
            echo
        };
        return connect("0.0.0.0:0", server).await;
    }

    let server_sock = UdpSocket::bind("127.0.0.1:0").await?;
    let server_addr = server_sock.local_addr()?;
    let (server_events_tx, server_events) = mpsc::unbounded_channel();
    tokio::spawn(udp::serve(
        server_sock,
        "client",
        server_events_tx,
        std::future::pending::<()>(),
        IDLE,
        TICK,
        None,
    ));
    let proxy_addr = spawn_proxy("127.0.0.1:0", server_addr).await?;
    let (tx, mut client_events) = connect("127.0.0.1:0", proxy_addr).await?;
    // 로컬 예제는 서버 이벤트를 검사하지만, 클라이언트도 LargeAcked를 보낼 수 있어야 한다.
    tokio::spawn(async move { while client_events.recv().await.is_some() {} });
    Ok((tx, server_events))
}

/// bind에 프록시를 띄우고, 같은 프로세스의 클라이언트가 connect할 loopback 주소를 돌려준다.
async fn spawn_proxy(bind: &str, server: SocketAddr) -> Result<SocketAddr> {
    let socket = UdpSocket::bind(bind).await?;
    let addr = SocketAddr::from(([127, 0, 0, 1], socket.local_addr()?.port()));
    tokio::spawn(proxy(socket, server));
    Ok(addr)
}

/// bind에서 server에 udp::connect하고, 연결되면 클라이언트의 PeerSender와 events를 돌려준다.
async fn connect(
    bind: &str,
    server: SocketAddr,
) -> Result<(PeerSender, mpsc::UnboundedReceiver<Event>)> {
    let socket = UdpSocket::bind(bind).await?;
    let (events_tx, mut events) = mpsc::unbounded_channel();
    tokio::spawn(udp::connect(
        socket,
        "server",
        server,
        events_tx,
        std::future::pending::<()>(),
        IDLE,
        TICK,
    ));

    // connect가 accept를 받지 못하고 끝나면 events가 닫힌다.
    let Some(Event::Connected { tx, .. }) = events.recv().await else {
        return Err(Error::Timeout);
    };
    Ok((tx, events))
}

/// 소켓 하나로 클라이언트와 서버 사이를 중계한다. 보낸 주소가 서버면 클라이언트로, 아니면 서버로 넘긴다.
/// 클라이언트는 마지막으로 패킷을 보낸 주소 하나만 기억한다.
pub async fn proxy(socket: UdpSocket, server: SocketAddr) -> Result<()> {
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
