use std::io::BufRead;
use std::net::SocketAddr;
use std::time::Duration;

use prost::Message;
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::mpsc;
use tracing::{info, warn};
use x2::error::Result;
use x2::net::tcp::{FrameReader, FrameWriter};
use x2::net::{Channel, Event, PeerSender, udp};
use x2::proto::packet::Body;
use x2::proto::{EntityState, Merge, Packet, Replace, Spawn, Split, ZoneInfo, ZoneLayout};

const GW_TIMEOUT: Duration = Duration::from_secs(10);
const GW_NET_TICK: Duration = Duration::from_millis(50);

/// gw에 붙어 표준 입력의 명령을 한 줄씩 보내고, 받은 메시지를 출력한다. Unity 없이 서버 쪽 경로를 따로 확인한다.
/// 명령:
///   spawn x y [n]  (x, y)부터 1 간격 격자에 entity n개(기본 1)를 spawn한다
///   split zone     구역 zone의 분할을 요청한다
///   replace zone   구역 zone의 소유 node 교체를 요청한다
///   merge a b      구역 a와 b의 병합을 요청한다
/// 사용: cargo run --example gw_client -- [gw 주소, 기본 127.0.0.1:9003] [운영자 주소, 기본 127.0.0.1:9004]
#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let gw: SocketAddr = std::env::args()
        .nth(1)
        .as_deref()
        .unwrap_or("127.0.0.1:9003")
        .parse()
        .expect("gw 주소 형식: 127.0.0.1:9003");
    let operator = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "127.0.0.1:9004".into());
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
                // 표준 입력은 막히는 읽기라 런타임 밖 스레드에서 읽는다. main이 끝나면 함께 끝난다.
                let (requests, mut rx) = mpsc::unbounded_channel();
                let address = operator.clone();
                tokio::spawn(async move {
                    while let Some(first) = rx.recv().await {
                        if let Err(e) = operate(&address, first, &mut rx).await {
                            warn!(error = %e, "operator connection failed");
                        }
                    }
                });
                std::thread::spawn(move || commands(tx, requests));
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
                }) => info!(
                    ?channel,
                    id = u.id,
                    tick = u.tick,
                    x = u.x,
                    y = u.y,
                    zone,
                    "state"
                ),
                Ok(Packet {
                    body: Some(Body::Spawned(s)),
                }) => info!(id = s.id, "spawned"),
                Ok(Packet {
                    body: Some(Body::Despawn(d)),
                }) => info!(id = d.id, "despawn"),
                Ok(Packet {
                    body:
                        Some(Body::ZoneLayout(ZoneLayout {
                            zones,
                            pending,
                            standby_nodes,
                        })),
                }) => {
                    let show = |zones: Vec<ZoneInfo>| {
                        zones
                            .iter()
                            .map(|z| {
                                format!(
                                    "{} x={}..{} y={}..{} node={:?} from_tick={} until_tick={:?}",
                                    z.zone,
                                    z.x_min,
                                    z.x_max,
                                    z.y_min,
                                    z.y_max,
                                    z.node,
                                    z.from_tick,
                                    z.until_tick
                                )
                            })
                            .collect::<Vec<_>>()
                    };
                    info!(standby_nodes, zones = ?show(zones), pending = ?show(pending), "zone layout");
                }
                Ok(packet) => warn!(?packet, "unexpected packet"),
                Err(e) => warn!(error = %e, "bad packet"),
            },
            Event::LargeAcked { .. } => {}
            Event::Disconnected { peer, reason } => info!(?peer, ?reason, "disconnected"),
        }
    }
    net.await.expect("udp::connect panicked")
}

/// 운영 명령이 있을 때만 붙는다. 같은 연결에서 거절 이유와 이후의 구역 배치를 받는다.
async fn operate(
    address: &str,
    first: Vec<u8>,
    requests: &mut mpsc::UnboundedReceiver<Vec<u8>>,
) -> Result<()> {
    let (read, write) = TcpStream::connect(address).await?.into_split();
    let mut reader = FrameReader::new(read);
    let mut writer = FrameWriter::new(write);
    writer.write_frame(&first).await?;
    loop {
        tokio::select! {
            Some(request) = requests.recv() => writer.write_frame(&request).await?,
            frame = reader.read_frame() => {
                let Some(frame) = frame? else { return Ok(()) };
                match Packet::decode(frame) {
                    Ok(Packet { body: Some(Body::RequestRejected(reply)) }) => warn!(reason = %reply.reason, "request rejected"),
                    Ok(Packet { body: Some(Body::ZoneLayout(layout)) }) => info!(?layout, "operator zone layout"),
                    _ => warn!("unexpected operator packet"),
                }
            }
        }
    }
}

/// spawn은 gw로, 분할과 병합은 hub의 운영자 입구로 보낸다.
fn commands(tx: PeerSender, requests: mpsc::UnboundedSender<Vec<u8>>) {
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { return };
        let words: Vec<&str> = line.split_whitespace().collect();
        let arg = |i: usize| words.get(i).copied().unwrap_or("");
        let packets: Vec<Body> = match words.first() {
            Some(&"spawn")
                if let (Ok(x), Ok(y)) = (arg(1).parse::<f32>(), arg(2).parse::<f32>()) =>
            {
                let n: usize = arg(3).parse().unwrap_or(1);
                let side = (n as f32).sqrt().ceil() as usize;
                (0..n)
                    .map(|i| {
                        Body::Spawn(Spawn {
                            id: 0,
                            x: x + (i % side) as f32,
                            y: y + (i / side) as f32,
                            ..Default::default()
                        })
                    })
                    .collect()
            }
            Some(&"split") if let Ok(zone) = arg(1).parse() => vec![Body::Split(Split { zone })],
            Some(&"replace") if let Ok(zone) = arg(1).parse() => {
                vec![Body::Replace(Replace { zone })]
            }
            Some(&"merge") if let (Ok(a), Ok(b)) = (arg(1).parse(), arg(2).parse()) => {
                vec![Body::Merge(Merge { a, b })]
            }
            _ => {
                warn!(line, "unknown command");
                continue;
            }
        };
        info!(line, "sent");
        for body in packets {
            let packet = Packet { body: Some(body) };
            if matches!(
                packet.body,
                Some(Body::Split(_) | Body::Merge(_) | Body::Replace(_))
            ) {
                if requests.send(packet.encode_to_vec()).is_err() {
                    return;
                }
                continue;
            }
            if tx
                .send_now(Channel::Ordered, packet.encode_to_vec().into())
                .is_err()
            {
                return;
            }
        }
    }
}
