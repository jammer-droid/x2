use std::time::Duration;

use bytes::Bytes;
use prost::Message;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::info;
use x2::error::Result;
use x2::net::{Channel, Event, udp};
use x2::proto::packet::Body;
use x2::proto::{Packet, Update};

const HUB_ADDR: &str = "127.0.0.1:9001";
const HUB_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. 시뮬레이션 tick과는 뜻이 다르다.
const HUB_NET_TICK: Duration = Duration::from_millis(50);
const SIM_TICK: Duration = Duration::from_millis(50);
const WORLD_MAX: f32 = 1000.0;

/// 좌표 하나를 dt만큼 움직이고, 월드 끝(0, WORLD_MAX)을 넘으면 넘은 만큼 되돌려 튕긴다.
fn advance(p: &mut f32, v: &mut f32, dt: f32) {
    *p += *v * dt;
    if *p < 0.0 {
        *p = -*p;
        *v = -*v;
    } else if *p > WORLD_MAX {
        *p = 2.0 * WORLD_MAX - *p;
        *v = -*v;
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let socket = UdpSocket::bind("127.0.0.1:0").await?;
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let conn = tokio::spawn(udp::connect(
        socket,
        HUB_ADDR.parse().unwrap(),
        events_tx,
        tokio::signal::ctrl_c(),
        HUB_TIMEOUT,
        HUB_NET_TICK,
    ));
    // connect가 Connected 없이 끝나면(Timeout) None이 온다.
    if let Some(Event::Connected { tx: hub, .. }) = events_rx.recv().await {
        info!(addr = HUB_ADDR, "connected to hub");
        let mut e = Update { id: 1, x: 100.0, y: 500.0, vx: 200.0, vy: 0.0 };
        let dt = SIM_TICK.as_secs_f32();
        let mut tick = tokio::time::interval(SIM_TICK);
        loop {
            tick.tick().await;
            advance(&mut e.x, &mut e.vx, dt);
            advance(&mut e.y, &mut e.vy, dt);
            let packet = Packet { body: Some(Body::Update(e)) };
            // 연결이 끊기면(Ctrl-C, timeout) connect가 끝나며 송신 채널이 닫힌다.
            // tick을 마치며 flush해 net tick을 기다리지 않고 보낸다.
            if hub.send(Channel::Unreliable, Bytes::from(packet.encode_to_vec())).is_err() || hub.flush().is_err() {
                break;
            }
        }
    }
    conn.await.expect("udp::connect panicked")
}
