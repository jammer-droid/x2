use std::net::SocketAddr;
use std::time::Duration;

use prost::Message;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tracing::{info, warn};
use x2::error::Result;
use x2::net::{Channel, Event, udp};
use x2::proto::packet::Body;
use x2::proto::{EntityState, Packet, Spawn};

const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);

/// gw에 붙어 (250, 500)에 entity 하나를 spawn하고, 받은 메시지를 출력한다. Unity 화면이 비었을 때 서버 쪽 경로를 따로 확인한다.
/// 사용: cargo run --example gw_client [gw 주소, 기본 127.0.0.1:9003]
#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let gw: SocketAddr = std::env::args()
        .nth(1)
        .as_deref()
        .unwrap_or("127.0.0.1:9003")
        .parse()
        .expect("gw 주소 형식: 127.0.0.1:9003");
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    let (events_tx, mut events) = mpsc::unbounded_channel();
    let net = tokio::spawn(udp::connect(
        socket,
        "gw",
        gw,
        events_tx,
        tokio::signal::ctrl_c(),
        GW_TIMEOUT,
        GW_NET_TICK,
    ));

    // connect가 끝나면(Ctrl-C, timeout) events가 닫혀 None을 받는다.
    while let Some(event) = events.recv().await {
        match event {
            Event::Connected { peer, tx } => {
                info!(?peer, "connected to gw");
                let spawn = Packet {
                    body: Some(Body::Spawn(Spawn {
                        id: 0,
                        x: 250.0,
                        y: 500.0,
                    })),
                };
                tx.send_now(Channel::Ordered, spawn.encode_to_vec().into())?;
            }
            Event::Message {
                channel, payload, ..
            } => match Packet::decode(payload) {
                Ok(Packet {
                    body:
                        Some(Body::EntityState(EntityState {
                            update: Some(u),
                            zone,
                        })),
                }) => info!(?channel, id = u.id, x = u.x, y = u.y, zone, "state"),
                Ok(Packet {
                    body: Some(Body::Spawned(s)),
                }) => info!(id = s.id, "spawned"),
                Ok(Packet {
                    body: Some(Body::Despawn(d)),
                }) => info!(id = d.id, "despawn"),
                Ok(packet) => warn!(?packet, "unexpected packet"),
                Err(e) => warn!(error = %e, "bad packet"),
            },
            Event::LargeAcked { .. } => {}
            Event::Disconnected { peer, reason } => info!(?peer, ?reason, "disconnected"),
        }
    }
    net.await.expect("udp::connect panicked")
}
