//! UDP 신뢰 계층 전달 검증 (docs/plans/net.md N2, N3-4).
//!
//! 클라이언트는 서버 대신 중계 프록시에 connect한다. 지금 프록시는 손실 없이 넘기기만 한다.

use std::net::SocketAddr;
use std::time::Duration;

use bytes::{Buf, BufMut, Bytes, BytesMut};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use x2::error::{Error, Result};
use x2::net::{Delivery, Event, udp};

const TOTAL: u32 = 1000;
const SEND_EVERY: Duration = Duration::from_millis(5);
const DEADLINE: Duration = Duration::from_secs(60);
const IDLE: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_millis(20);

const KINDS: [Delivery; 3] = [
    Delivery::ReliableOrdered,
    Delivery::ReliableUnordered,
    Delivery::Unreliable,
];

/// 한 프로세스에서 udp::serve, 프록시, udp::connect를 띄우고, 클라이언트가 세 종류를 TOTAL개씩 보낸다.
/// 서버가 받은 것을 세어 ReliableOrdered는 0..TOTAL이 순서대로 한 번씩,
/// ReliableUnordered는 0..TOTAL이 순서와 상관없이 한 번씩 왔는지 본다. Unreliable은 받은 수만 센다.
#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let server_sock = UdpSocket::bind("127.0.0.1:0").await?;
    let server_addr = server_sock.local_addr()?;
    let proxy_sock = UdpSocket::bind("127.0.0.1:0").await?;
    let proxy_addr = proxy_sock.local_addr()?;
    let client_sock = UdpSocket::bind("127.0.0.1:0").await?;
    let (server_events_tx, mut server_events) = mpsc::unbounded_channel();
    let (client_events_tx, mut client_events) = mpsc::unbounded_channel();

    tokio::spawn(udp::serve(
        server_sock,
        server_events_tx,
        std::future::pending::<()>(),
        IDLE,
        TICK,
    ));
    tokio::spawn(proxy(proxy_sock, server_addr));
    tokio::spawn(udp::connect(
        client_sock,
        proxy_addr,
        client_events_tx,
        std::future::pending::<()>(),
        IDLE,
        TICK,
    ));

    // connect가 accept를 받지 못하고 끝나면 events가 닫힌다.
    let Some(Event::Connected { tx, .. }) = client_events.recv().await else {
        return Err(Error::Timeout);
    };
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(SEND_EVERY);
        for i in 0..TOTAL {
            interval.tick().await;
            for (tag, delivery) in KINDS.into_iter().enumerate() {
                let mut payload = BytesMut::with_capacity(5);
                payload.put_u8(tag as u8);
                payload.put_u32(i);
                tx.send(delivery, payload.freeze()).expect("client closed");
            }
        }
        // 다 받을 때까지 연결을 유지하려고 tx를 쥐고 기다린다.
        std::future::pending::<()>().await
    });

    let mut received: [Vec<u32>; 3] = Default::default();
    let deadline = tokio::time::sleep(DEADLINE);
    tokio::pin!(deadline);
    let started = tokio::time::Instant::now();

    while received[0].len() < TOTAL as usize || received[1].len() < TOTAL as usize {
        tokio::select! {
            event = server_events.recv() => match event {
                Some(Event::Message { payload, .. }) => record(&mut received, payload),
                Some(Event::Connected { .. }) => {}
                Some(Event::Disconnected { .. }) | None => {
                    println!("disconnected before all messages arrived");
                    break;
                }
            },
            _ = &mut deadline => {
                println!("deadline {DEADLINE:?} passed");
                break;
            }
        }
    }
    let elapsed = started.elapsed();

    // 한 패킷 안에서 Unreliable은 신뢰 메시지 뒤에 붙으므로, 마지막 패킷의 Unreliable까지 받는다.
    let drain = Duration::from_millis(200);
    while let Ok(Some(Event::Message { payload, .. })) =
        tokio::time::timeout(drain, server_events.recv()).await
    {
        record(&mut received, payload);
    }

    let expected: Vec<u32> = (0..TOTAL).collect();
    let ordered_ok = received[0] == expected;
    let mut unordered = received[1].clone();
    unordered.sort_unstable();
    let unordered_ok = unordered == expected;

    println!("elapsed {elapsed:?}");
    println!(
        "ReliableOrdered   received {:>5}/{TOTAL} in order: {ordered_ok}",
        received[0].len()
    );
    println!(
        "ReliableUnordered received {:>5}/{TOTAL} each once: {unordered_ok}",
        received[1].len()
    );
    println!(
        "Unreliable        received {:>5}/{TOTAL} ({:.1}% lost)",
        received[2].len(),
        100.0 * (TOTAL as f64 - received[2].len() as f64) / TOTAL as f64
    );

    // 결과는 위에서 찍었다. 실패는 종료 코드로만 알린다.
    if !(ordered_ok && unordered_ok) {
        std::process::exit(1);
    }
    Ok(())
}

fn record(received: &mut [Vec<u32>; 3], mut payload: Bytes) {
    let tag = payload.get_u8() as usize;
    received[tag].push(payload.get_u32());
}

/// 소켓 하나로 클라이언트와 서버 사이를 중계한다. 보낸 주소가 서버면 클라이언트로, 아니면 서버로 넘긴다.
/// 클라이언트는 마지막으로 패킷을 보낸 주소 하나만 기억한다.
async fn proxy(socket: UdpSocket, server: SocketAddr) -> Result<()> {
    let mut buf = [0u8; udp::MAX_PACKET_SIZE];
    let mut client = None;
    loop {
        let (len, from) = socket.recv_from(&mut buf).await?;
        if from == server {
            if let Some(client) = client {
                socket.send_to(&buf[..len], client).await?;
            }
        } else {
            client = Some(from);
            socket.send_to(&buf[..len], server).await?;
        }
    }
}
