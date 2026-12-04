//! UDP 채널 하나의 전달 검증. 한 run에 고른 채널 하나만 보낸다.
//!
//! 손실 프록시를 사이에 둔 연결은 common::start가 띄운다. 보내는 수는 환경변수 TOTAL로 바꾼다(기본 1000).
//! 사용: `cargo run --example loss_check -- <ordered|unordered|unreliable>`
//! 정상: ordered는 0..TOTAL이 순서대로 한 번씩, unordered는 순서와 상관없이 한 번씩 온다(아니면 exit 1).
//! unreliable은 받은 수를 찍기만 한다. 로컬 프록시를 사이에 두면 중복 제외 700/1000 안팎이다.

mod common;

use std::time::Duration;

use bytes::{Buf, Bytes};
use x2::error::Result;
use x2::net::{Channel, Event};

const TOTAL: u32 = 1000;
const SEND_EVERY: Duration = Duration::from_millis(5);
/// 다 보낸 뒤 신뢰 메시지가 마저 오기를 기다리는 시간.
const RELIABLE_WAIT: Duration = Duration::from_secs(10);
/// 다 보낸 뒤 늦게 오는 Unreliable을 기다리는 시간. 프록시 지연(최대 80ms)보다 길다.
const UNRELIABLE_WAIT: Duration = Duration::from_millis(500);

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let channel = match std::env::args().nth(1).as_deref() {
        Some("ordered") => Channel::Ordered,
        Some("unordered") => Channel::Unordered,
        Some("unreliable") => Channel::Unreliable,
        _ => panic!("usage: loss_check <ordered|unordered|unreliable>"),
    };
    let total: u32 =
        std::env::var("TOTAL").map_or(TOTAL, |v| v.parse().expect("TOTAL must be u32"));
    let (tx, mut events) = common::start().await?;
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(SEND_EVERY);
        for i in 0..total {
            interval.tick().await;
            tx.send(channel, Bytes::copy_from_slice(&i.to_be_bytes()))
                .expect("client closed");
        }
        // tx를 쥐고 있어 연결이 끝나지 않게 한다.
        std::future::pending::<()>().await;
    });

    let wait = if channel == Channel::Unreliable {
        UNRELIABLE_WAIT
    } else {
        RELIABLE_WAIT
    };
    let deadline = tokio::time::sleep(SEND_EVERY * total + wait);
    tokio::pin!(deadline);
    let started = tokio::time::Instant::now();
    let mut received = Vec::new();
    // Unreliable은 프록시 복제로 total을 넘길 수 있어 기한까지 받는다.
    while channel == Channel::Unreliable || received.len() < total as usize {
        tokio::select! {
            event = events.recv() => match event {
                Some(Event::Message { mut payload, .. }) => received.push(payload.get_u32()),
                Some(Event::Connected { .. }) => {}
                Some(Event::LargeAcked { .. }) => {}
                Some(Event::Disconnected { .. }) | None => {
                    println!("disconnected before all messages arrived");
                    break;
                }
            },
            _ = &mut deadline => break,
        }
    }
    let elapsed = started.elapsed();

    let expected: Vec<u32> = (0..total).collect();
    let mut unique = received.clone();
    unique.sort_unstable();
    let ok = match channel {
        Channel::Ordered => received == expected,
        Channel::Unordered => unique == expected,
        _ => true,
    };
    unique.dedup();
    println!("elapsed {elapsed:?}");
    println!(
        "{channel:?} received {}/{total} unique, {} total, ok: {ok}",
        unique.len(),
        received.len()
    );

    // 결과는 위에서 찍었다. 실패는 종료 코드로만 알린다.
    if !ok {
        std::process::exit(1);
    }
    Ok(())
}
