//! node와 hub 사이에 손실 프록시를 띄운다. 손실 설정은 common과 같다.
//!
//! 사용: hub를 띄우고 `cargo run --example lossy_proxy`, 그 다음 `cargo run --bin node -- --config examples/lossy_proxy-node.toml`

#[allow(dead_code)] // start는 쓰지 않는다.
mod common;

use tokio::net::UdpSocket;
use tracing::info;
use x2::error::Result;

const LISTEN_ADDR: &str = "127.0.0.1:9004"; // 9003은 gw가 쓴다.
const HUB_ADDR: &str = "127.0.0.1:9001";

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let socket = UdpSocket::bind(LISTEN_ADDR).await?;
    info!(listen = LISTEN_ADDR, hub = HUB_ADDR, "lossy proxy");
    common::proxy(socket, HUB_ADDR.parse().unwrap()).await
}
