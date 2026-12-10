//! 링크 하나에서 sim tick당 datagram 수와 datagram당 EntityState 수를 잰다.
//!
//! 세기만 하고 그대로 넘기는 프록시를 사이에 두고, hub에 gw로 또는 gw에 클라이언트로 붙어 entity를 spawn한다.
//! 사용: hub, gw, node를 띄우고 `cargo run --example batch_check -- <gw|client> [entity 수, 기본 128] [--config <TOML>]`
//! 정상: spawn한 entity의 EntityState가 빠짐없이 오고, EntityState가 datagram의 두 배 이상이다(아니면 exit 1).
//! 평균이 둘 이상이면 여러 개를 실은 datagram이 있다. 구간의 처음과 끝에서 세는 시점이 한 sim tick만큼 어긋나도 판정이 바뀌지 않는다.

use std::collections::HashSet;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bytes::Bytes;
use prost::Message;
use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, oneshot};
use x2::SIM_TICK;
use x2::error::{Error, Result};
use x2::net::{Channel, Event, udp};
use x2::proto::packet::Body;
use x2::proto::{EntityState, FromClient, Packet, Spawn};
use x2::world::WORLD_MAX;

const TIMEOUT: Duration = Duration::from_secs(10);
const NET_TICK: Duration = Duration::from_millis(50);
const ENTITIES: u32 = 128;
/// 재는 구간. Spawned를 모두 받은 뒤부터다.
const WINDOW: Duration = Duration::from_secs(3);
/// ack만 든 Data 패킷의 길이(crc32 4 + 패킷 헤더 17). 이보다 긴 datagram만 세어 net tick의 heartbeat를 뺀다.
const ACK_ONLY_LEN: usize = 21;

/// `--config`로 읽는 설정. 빠진 값은 기본값(로컬 실행 주소)이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    hub_addr: String, // gw 모드에서 붙을 hub 주소
    gw_addr: String,  // client 모드에서 붙을 gw 주소
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hub_addr: "127.0.0.1:9002".into(),
            gw_addr: "127.0.0.1:9003".into(),
        }
    }
}

/// 세기만 하고 그대로 넘기는 프록시. server가 보낸 datagram 가운데 메시지가 실린 것을 센다.
/// 클라이언트는 마지막으로 패킷을 보낸 주소 하나만 기억한다.
async fn proxy(socket: UdpSocket, server: SocketAddr, datagrams: Arc<AtomicU64>) -> Result<()> {
    let mut buf = [0u8; udp::MAX_PACKET_SIZE];
    let mut client = None;
    loop {
        let (len, from) = socket.recv_from(&mut buf).await?;
        if from != server {
            client = Some(from);
            socket.send_to(&buf[..len], server).await?;
        } else if let Some(client) = client {
            if len > ACK_ONLY_LEN {
                datagrams.fetch_add(1, Ordering::Relaxed);
            }
            socket.send_to(&buf[..len], client).await?;
        }
    }
}

/// 다음 메시지의 body. ToClient나 ToClients면 그 안의 Packet을 푼다. gw로 붙으면 Spawned와 EntityState가 이렇게 온다.
/// 연결이 끝났으면 Err다.
async fn recv(events: &mut mpsc::UnboundedReceiver<Event>) -> Result<Body> {
    loop {
        let payload = match events.recv().await {
            Some(Event::Message { payload, .. }) => payload,
            Some(Event::Disconnected { .. }) | None => return Err(Error::Closed),
            Some(_) => continue,
        };
        let mut body = Packet::decode(payload).expect("bad packet").body;
        if let Some(
            Body::ToClient(x2::proto::ToClient { payload, .. })
            | Body::ToClients(x2::proto::ToClients { payload, .. }),
        ) = body
        {
            body = Packet::decode(payload).expect("bad packet").body;
        }
        if let Some(body) = body {
            return Ok(body);
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let (config, args): (Config, _) = x2::config::load()?;
    let mut args = args.into_iter();
    let (as_gw, link, server) = match args.next().as_deref() {
        Some("gw") => (true, "hub->gw", config.hub_addr),
        Some("client") => (false, "gw->client", config.gw_addr),
        _ => panic!("usage: batch_check <gw|client> [entities] [--config <path>]"),
    };
    let entities = args
        .next()
        .map_or(ENTITIES, |v| v.parse().expect("entities must be u32"));

    // 서버가 다른 호스트일 수 있어 gw, node의 보내는 소켓처럼 0.0.0.0에 bind한다.
    let proxy_socket = UdpSocket::bind("0.0.0.0:0").await?;
    let proxy_addr = SocketAddr::from((Ipv4Addr::LOCALHOST, proxy_socket.local_addr()?.port()));
    let datagrams = Arc::new(AtomicU64::new(0));
    tokio::spawn(proxy(
        proxy_socket,
        x2::config::resolve(&server).await?,
        Arc::clone(&datagrams),
    ));
    let (events_tx, mut events) = mpsc::unbounded_channel();
    // 끝나며 done을 drop해 disconnect를 보낸다. hub가 timeout을 기다리지 않고 spawn한 entity를 despawn한다.
    let (done, done_rx) = oneshot::channel::<()>();
    let net = tokio::spawn(udp::connect(
        UdpSocket::bind("127.0.0.1:0").await?,
        if as_gw { "hub" } else { "gw" },
        proxy_addr,
        events_tx,
        async move {
            let _ = done_rx.await;
        },
        TIMEOUT,
        NET_TICK,
    ));
    let Some(Event::Connected { tx, .. }) = events.recv().await else {
        return Err(Error::Timeout);
    };

    // 구역마다 같은 수가 가도록 x를 고르게 펴고 y는 아래 절반과 위 절반을 번갈아 고른다. 2×2 구역 배치에서는 entity 수가 4의 배수일 때 같다.
    let first_name = rand::random::<u64>();
    for i in 0..entities {
        let spawn = Spawn {
            nickname: format!(
                "{:012x}",
                first_name.wrapping_add(u64::from(i)) & 0xffff_ffff_ffff
            ),
            x: WORLD_MAX * (i as f32 + 0.5) / entities as f32,
            y: WORLD_MAX * if i % 2 == 0 { 0.25 } else { 0.75 },
            ..Default::default()
        };
        let mut packet = Packet {
            body: Some(Body::Spawn(spawn)),
        };
        if as_gw {
            packet = Packet {
                body: Some(Body::FromClient(FromClient {
                    client: 0,
                    payload: Bytes::from(packet.encode_to_vec()),
                })),
            };
        }
        tx.send(Channel::Ordered, Bytes::from(packet.encode_to_vec()))?;
    }
    tx.flush()?;

    let mut spawned = HashSet::new();
    while spawned.len() < entities as usize {
        match recv(&mut events).await? {
            Body::Spawned(s) => {
                spawned.insert(s.id);
            }
            Body::SpawnRejected(r) => {
                eprintln!("spawn rejected: {:?}", r.reason());
                std::process::exit(1);
            }
            _ => {}
        }
    }

    let before = datagrams.load(Ordering::Relaxed);
    let mut seen = HashSet::new();
    let mut states = 0u64;
    let deadline = tokio::time::sleep(WINDOW);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            body = recv(&mut events) => {
                if let Body::EntityState(EntityState { update: Some(u), .. }) = body? {
                    states += 1;
                    seen.insert(u.id);
                }
            }
            _ = &mut deadline => break,
        }
    }
    let datagrams = datagrams.load(Ordering::Relaxed) - before;
    drop(done);
    net.await.expect("udp::connect panicked")?;

    let ticks = WINDOW.as_secs_f64() / SIM_TICK.as_secs_f64();
    let ok = spawned.is_subset(&seen) && states >= 2 * datagrams;
    println!("{link}: {entities} entities, {ticks} sim ticks");
    println!(
        "datagrams {datagrams} ({:.1} per sim tick), EntityState {states} ({:.1} per datagram)",
        datagrams as f64 / ticks,
        states as f64 / datagrams as f64
    );
    println!(
        "entities seen {}/{entities}, ok: {ok}",
        spawned.intersection(&seen).count()
    );

    // 실패는 종료 코드로만 알린다.
    if !ok {
        std::process::exit(1);
    }
    Ok(())
}
