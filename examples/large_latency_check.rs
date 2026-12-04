//! Large를 보내는 동안의 Ordered 지연.
//!
//! 손실 프록시를 사이에 두고 클라이언트가 Ordered를 20ms마다 보낸다.
//! 먼저 Large 없이 기준 지연을 재고, 다음에 1MiB 4개를 Large로 보내는 동안 같은 지연을 잰다.
//! 지연은 앱이 send한 때부터 서버 앱이 받은 때까지다. 한 프로세스라 같은 Instant로 잰다.
//! 정상: 두 줄의 p50이 비슷하다(둘 다 260ms 안팎). 기준 지연이 큰 것은 손실 0.3에서 빠진 메시지의 재전송을 기다려서다.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bytes::{Buf, BufMut, Bytes, BytesMut};
use x2::error::Result;
use x2::net::{Channel, Event, MAX_LARGE_LEN};

const SEND_EVERY: Duration = Duration::from_millis(20);
/// 기준 구간에서 보내는 Ordered 수(약 4초).
const BASELINE: u32 = 200;
const LARGE_COUNT: usize = 4;
/// 마지막 Ordered를 보낸 뒤 재전송까지 기다리는 시간.
const DRAIN: Duration = Duration::from_secs(2);
const DEADLINE: Duration = Duration::from_secs(120);

/// Ordered payload: [phase: u8][보낸 시각: started부터 μs, u64]
const BASE: u8 = 0;
const DURING_LARGE: u8 = 1;

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let (tx, mut server_events) = common::start().await?;
    let started = Instant::now();
    let large_done = Arc::new(AtomicBool::new(false));

    let sender_done = Arc::clone(&large_done);
    let sender = tokio::spawn(async move {
        let mut interval = tokio::time::interval(SEND_EVERY);
        for _ in 0..BASELINE {
            interval.tick().await;
            tx.send(Channel::Ordered, ordered(BASE, started))?;
        }
        for _ in 0..LARGE_COUNT {
            tx.send(Channel::Large, Bytes::from(vec![0xAB; MAX_LARGE_LEN]))?;
        }
        let mut sent = 0;
        while !sender_done.load(Ordering::Relaxed) {
            interval.tick().await;
            tx.send(Channel::Ordered, ordered(DURING_LARGE, started))?;
            sent += 1;
        }
        // tx를 쥐고 있어 연결이 끝나지 않게 한다. 보낸 수를 먼저 돌려준다.
        Ok::<_, x2::error::Error>((sent, tx))
    });

    let mut latencies: [Vec<Duration>; 2] = Default::default();
    let mut large_at = Vec::new();
    let deadline = tokio::time::sleep(DEADLINE);
    tokio::pin!(deadline);
    while large_at.len() < LARGE_COUNT {
        tokio::select! {
            event = server_events.recv() => match event {
                Some(Event::Message { payload, .. }) => record(payload, started, &mut latencies, &mut large_at),
                Some(Event::Connected { .. }) => {}
                Some(Event::LargeAcked { .. }) => {}
                Some(Event::Disconnected { .. }) | None => {
                    println!("disconnected before all large messages arrived");
                    break;
                }
            },
            _ = &mut deadline => {
                println!("deadline {DEADLINE:?} passed");
                break;
            }
        }
    }
    large_done.store(true, Ordering::Relaxed);
    let (sent_during, _tx) = sender.await.expect("sender panicked")?;

    while let Ok(Some(Event::Message { payload, .. })) =
        tokio::time::timeout(DRAIN, server_events.recv()).await
    {
        record(payload, started, &mut latencies, &mut large_at);
    }

    let at: Vec<String> = large_at
        .iter()
        .map(|t| format!("{:.2}s", t.as_secs_f64()))
        .collect();
    println!("large 1MiB x{LARGE_COUNT} arrived at {}", at.join(", "));
    let [baseline, during] = &mut latencies;
    for (name, sent, lat) in [
        ("baseline    ", BASELINE, baseline),
        ("during large", sent_during, during),
    ] {
        lat.sort_unstable();
        let pick = |q: usize| lat[(lat.len() * q / 100).min(lat.len() - 1)].as_millis();
        println!(
            "{name} ordered {:>3}/{sent:<3} p50 {:>4}ms p95 {:>4}ms max {:>4}ms",
            lat.len(),
            pick(50),
            pick(95),
            lat.last().unwrap().as_millis()
        );
    }
    Ok(())
}

fn ordered(phase: u8, started: Instant) -> Bytes {
    let mut buf = BytesMut::with_capacity(9);
    buf.put_u8(phase);
    buf.put_u64(started.elapsed().as_micros() as u64);
    buf.freeze()
}

/// Large는 도착 시각을, Ordered는 phase별로 지연을 남긴다.
fn record(
    mut payload: Bytes,
    started: Instant,
    latencies: &mut [Vec<Duration>; 2],
    large_at: &mut Vec<Duration>,
) {
    let now = started.elapsed();
    if payload.len() == MAX_LARGE_LEN {
        large_at.push(now);
        return;
    }
    let phase = payload.get_u8() as usize;
    let sent_at = Duration::from_micros(payload.get_u64());
    latencies[phase].push(now - sent_at);
}
