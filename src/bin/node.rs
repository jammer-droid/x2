use std::net::SocketAddr;
use std::time::Duration;

use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;
use tracing::info;
use x2::error::{Error, Result};
use x2::net::{DisconnectReason, Event, udp};
use x2::visualizer::Visualizer;
use x2::world::End;

const HUB_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. 시뮬레이션 tick과는 뜻이 다르다.
const HUB_NET_TICK: Duration = Duration::from_millis(50);

/// `--config`로 읽는 node 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    hub_addr: String, // 붙을 hub 주소. 손실 프록시를 거칠 때는 프록시 주소다.
    zone: u32,        // 맡을 구역 번호. hub 설정의 구역 배치 순서다.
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

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let start = Instant::now(); // node 시계의 0
    let (config, _): (Config, _) = x2::config::load()?;
    if let Some(addr) = config.metrics_addr {
        x2::metrics::init(addr)?;
    }
    let hub_addr = x2::config::resolve(&config.hub_addr).await?;
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    // world::run이 구역을 넘기고 돌아오면 done을 drop해 hub에 disconnect를 보내고 끝낸다.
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
            Some(x2::world::run(hub, &mut events_rx, start, config.zone, Visualizer).await)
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
