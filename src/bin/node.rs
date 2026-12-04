use std::time::Duration;

use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;
use tracing::info;
use x2::error::Result;
use x2::net::{Event, udp};
use x2::visualizer::Visualizer;

const HUB_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. 시뮬레이션 tick과는 뜻이 다르다.
const HUB_NET_TICK: Duration = Duration::from_millis(50);

/// `--config`로 읽는 node 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    hub_addr: String, // 붙을 hub 주소. 손실 프록시를 거칠 때는 프록시 주소다.
    zone: u32,        // 맡을 구역 번호. hub 설정의 구역 배치 순서다.
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hub_addr: "127.0.0.1:9001".into(),
            zone: 0,
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let start = Instant::now(); // node 시계의 0
    let config: Config = x2::config::load()?;
    let hub_addr = x2::config::resolve(&config.hub_addr).await?;
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    // world::run이 돌아오면(다른 node가 구역을 맡음) done을 drop해 hub에 disconnect를 보내고 끝낸다.
    let (done, done_rx) = oneshot::channel::<()>();
    let shutdown = async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = done_rx => {}
        }
    };
    let conn = tokio::spawn(udp::connect(
        socket,
        hub_addr,
        events_tx,
        shutdown,
        HUB_TIMEOUT,
        HUB_NET_TICK,
    ));
    // connect가 Connected 없이 끝나면(Timeout) None이 온다.
    if let Some(Event::Connected { tx: hub, .. }) = events_rx.recv().await {
        info!(addr = %hub_addr, zone = config.zone, "connected to hub");
        x2::world::run(hub, events_rx, start, config.zone, Visualizer).await;
    }
    drop(done);
    conn.await.expect("udp::connect panicked")
}
