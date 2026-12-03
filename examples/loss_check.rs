//! UDP 신뢰 계층 전달 검증.
//!
//! 손실 프록시를 사이에 둔 연결은 common::start가 띄운다. 보내는 수는 환경변수 TOTAL로 바꾼다(기본 1000).
//! 정상: Ordered와 Unordered는 1000/1000(아니면 exit 1). Unreliable은 중복 제외 700/1000 안팎이고,
//! 걸린 시간은 5초 남짓이다.

mod common;

use std::time::Duration;

use bytes::{Buf, BufMut, Bytes, BytesMut};
use x2::error::Result;
use x2::net::{Channel, Event};

const TOTAL: u32 = 1000;
const SEND_EVERY: Duration = Duration::from_millis(5);
/// 다 보낸 뒤 신뢰 메시지가 마저 오기를 기다리는 시간.
const DEADLINE_AFTER_SEND: Duration = Duration::from_secs(10);

const CHANNELS: [Channel; 3] = [Channel::Ordered, Channel::Unordered, Channel::Unreliable];

/// 한 프로세스에서 udp::serve, 프록시, udp::connect를 띄우고, 클라이언트가 세 채널을 TOTAL개씩 보낸다.
/// 서버가 받은 것을 세어 Ordered는 0..TOTAL이 순서대로 한 번씩,
/// Unordered는 0..TOTAL이 순서와 상관없이 한 번씩 왔는지 본다.
/// Unreliable은 받은 수를 센다. 프록시가 복제한 datagram은 걸러지지 않아 중복을 뺀 수와 전체 수를 함께 찍는다.
#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let total: u32 = std::env::var("TOTAL").map_or(TOTAL, |v| v.parse().expect("TOTAL must be u32"));
    let (tx, mut server_events) = common::start().await?;
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(SEND_EVERY);
        for i in 0..total {
            interval.tick().await;
            for (tag, channel) in CHANNELS.into_iter().enumerate() {
                let mut payload = BytesMut::with_capacity(5);
                payload.put_u8(tag as u8);
                payload.put_u32(i);
                tx.send(channel, payload.freeze()).expect("client closed");
            }
        }
    });

    let mut received: [Vec<u32>; 3] = Default::default();
    let deadline_after = SEND_EVERY * total + DEADLINE_AFTER_SEND;
    let deadline = tokio::time::sleep(deadline_after);
    tokio::pin!(deadline);
    let started = tokio::time::Instant::now();

    while received[0].len() < total as usize || received[1].len() < total as usize {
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
                println!("deadline {deadline_after:?} passed");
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

    let expected: Vec<u32> = (0..total).collect();
    let ordered_ok = received[0] == expected;
    let mut unordered = received[1].clone();
    unordered.sort_unstable();
    let unordered_ok = unordered == expected;

    println!("elapsed {elapsed:?}");
    println!(
        "Ordered    received {:>5}/{total} in order: {ordered_ok}",
        received[0].len()
    );
    println!(
        "Unordered  received {:>5}/{total} each once: {unordered_ok}",
        received[1].len()
    );
    let mut unreliable = received[2].clone();
    unreliable.sort_unstable();
    unreliable.dedup();
    println!(
        "Unreliable received {:>5}/{total} unique, {} total",
        unreliable.len(),
        received[2].len()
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
