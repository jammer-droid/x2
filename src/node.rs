//! node 프로세스에서 게임을 뺀 나머지. 설정을 읽고 hub에 붙어 `world::run`을 돌리고, 끝난 이유로 종료 코드를 정한다.
//! node 바이너리는 게임 crate에 있다(docs/adr/0015).

use std::net::SocketAddr;
use std::time::Duration;

use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;
use tracing::info;

use crate::error::{Error, Result};
use crate::net::{DisconnectReason, Event, udp};
use crate::world::{self, End, Game};

const HUB_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. 시뮬레이션 tick과는 뜻이 다르다.
const HUB_NET_TICK: Duration = Duration::from_millis(50);

/// `--config`로 읽는 node 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    hub_addr: String, // 붙을 hub 주소. 손실 프록시를 거칠 때는 프록시 주소다.
    zone: u32, // 맡을 구역 번호. 처음 구역 배치는 hub 설정의 순서이고, 분할과 병합이 만든 구역은 ZoneLayout이 알린다.
    metrics_addr: Option<SocketAddr>, // `/metrics`를 여는 주소. 없으면 열지 않는다.
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hub_addr: "127.0.0.1:9001".into(),
            zone: 0,
            metrics_addr: None,
        }
    }
}

/// game으로 node 하나를 끝날 때까지 돌린다. 게임 crate의 `main`이 부른다.
pub fn run<G: Game>(game: G) -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(serve(game))
}

async fn serve<G: Game>(game: G) -> Result<()> {
    crate::log::init();
    let start = Instant::now(); // node 시계의 0
    let (config, _): (Config, _) = crate::config::load()?;
    if let Some(addr) = config.metrics_addr {
        crate::metrics::init(addr)?;
    }
    let hub_addr = crate::config::resolve(&config.hub_addr).await?;
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    // world::run이 구역을 넘기고 돌아오면 done을 drop해, 넣어 둔 메시지와 disconnect를 hub에 보내고 끝낸다.
    let (done, done_rx) = oneshot::channel::<()>();
    let shutdown = async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = done_rx => {}
        }
    };
    let conn = tokio::spawn(udp::connect(
        socket,
        "hub",
        hub_addr,
        events_tx,
        shutdown,
        HUB_TIMEOUT,
        HUB_NET_TICK,
    ));
    // connect가 Connected 없이 끝나면(Timeout) None이 오고, connect가 Err를 돌려준다.
    let end = match events_rx.recv().await {
        Some(Event::Connected { tx: hub, .. }) => {
            info!(addr = %hub_addr, zone = config.zone, "connected to hub");
            Some(world::run(hub, &mut events_rx, start, config.zone, game).await)
        }
        _ => None,
    };
    drop(done);
    conn.await.expect("udp::connect panicked")?;
    // hub를 잃었거나 join이 거절되었으면 0이 아닌 종료 코드로 끝나 supervisor가 다시 띄우게 한다. 구역을 넘겼거나 Ctrl-C면 0이다.
    match end {
        Some(End::Disconnected(reason)) if reason != DisconnectReason::Shutdown => {
            info!(?reason, "hub disconnected");
            Err(Error::Closed)
        }
        Some(End::Rejected) => {
            info!(zone = config.zone, "join rejected");
            Err(Error::Rejected)
        }
        _ => Ok(()),
    }
}
