//! 두 프로세스 사이에 손실 프록시를 띄운다. 손실 설정은 common과 같다.
//!
//! 사용: cargo run --example lossy_proxy [듣는 주소, 기본 127.0.0.1:9004] [넘길 주소, 기본 127.0.0.1:9001]
//! - node와 hub 사이: hub를 띄우고 기본값으로 띄운 뒤 `cargo run --bin node -- --config examples/lossy_proxy-node.toml`
//! - 클라이언트와 gw 사이: `cargo run --example lossy_proxy 127.0.0.1:9005 127.0.0.1:9003`, 클라이언트는 9005에 붙는다.

#[allow(dead_code)] // start는 쓰지 않는다.
mod common;

use std::net::SocketAddr;

use tokio::net::UdpSocket;
use tracing::info;
use x2::error::Result;

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let mut args = std::env::args().skip(1);
    let listen = args.next().unwrap_or("127.0.0.1:9004".into()); // 9003은 gw가 쓴다.
    let to: SocketAddr = args
        .next()
        .as_deref()
        .unwrap_or("127.0.0.1:9001")
        .parse()
        .expect("넘길 주소 형식: 127.0.0.1:9001");
    let socket = UdpSocket::bind(&listen).await?;
    info!(listen, %to, "lossy proxy");
    common::proxy(socket, to).await
}
