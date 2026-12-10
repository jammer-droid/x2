//! Fragment 채널 전달 검증.
//!
//! 손실 프록시를 사이에 두고 클라이언트가 1–4조각짜리 메시지를 Fragment로 tick마다 하나씩 보낸다.
//! 서버가 받은 메시지를 조각 수별로 세어 완성 비율을 찍고, 중복 전달과 깨진 바이트가 없는지 본다.
//! 정상: 기한까지 연결을 유지하고 조각 수마다 하나 이상 완성되며 중복과 깨짐은 0이다(아니면 exit 1).
//! 완성 비율은 1–4조각에 0.44, 0.20, 0.09, 0.12 근처로,
//! 찍히는 기대값보다 낮다. 조립이 없는 1조각도 낮으므로 차이는 손실이 아니라, 지연으로 순서가 뒤바뀌어
//! 더 새 메시지가 먼저 오면 옛 메시지를 버리는 몫이다.

mod common;

use std::time::Duration;

use bytes::{Buf, BufMut, Bytes, BytesMut};
use x2::error::{Error, Result};
use x2::net::{Channel, Event, MAX_FRAGMENT_LEN};

/// udp::packet::FRAGMENT_LEN. 정확히 1, 2, 3, 4조각이 되는 크기를 돌아가며 보낸다.
const FRAGMENT_LEN: usize = 1183;
const SIZES: [usize; 4] = [
    FRAGMENT_LEN,
    2 * FRAGMENT_LEN,
    3 * FRAGMENT_LEN,
    MAX_FRAGMENT_LEN,
];
const TOTAL: u32 = 1000;
/// common의 Data tick과 같다. 스냅샷처럼 tick마다 하나씩 보낸다.
const SEND_EVERY: Duration = Duration::from_millis(20);
/// 마지막 메시지를 보낸 뒤 늦게 오는 조각을 기다리는 시간. 프록시 지연(최대 80ms)보다 길다.
const DRAIN: Duration = Duration::from_millis(500);
/// 조각 하나가 도착할 확률. loss_check의 Unreliable 비율(중복 제외 약 0.72)이다.
const ARRIVAL: f64 = 0.72;

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let (tx, mut server_events) = common::start().await?;

    let too_large = tx.send(
        Channel::Fragment,
        Bytes::from(vec![0; MAX_FRAGMENT_LEN + 1]),
    );
    let too_large_ok = matches!(too_large, Err(Error::TooLarge));
    println!("{:>5} B rejected: {too_large_ok}", MAX_FRAGMENT_LEN + 1);

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(SEND_EVERY);
        for id in 0..TOTAL {
            interval.tick().await;
            if tx.send(Channel::Fragment, payload(id)).is_err() {
                return;
            }
        }
        // tx를 쥐고 있어 연결이 끝나지 않게 한다.
        std::future::pending::<()>().await;
    });

    let mut seen = vec![false; TOTAL as usize];
    let mut completed = [0u32; SIZES.len()];
    let (mut duplicates, mut corrupted) = (0, 0);
    let send_time = SEND_EVERY * TOTAL;
    let deadline = tokio::time::sleep(send_time + DRAIN);
    tokio::pin!(deadline);
    let reached_deadline = loop {
        tokio::select! {
            event = server_events.recv() => match event {
                Some(Event::Message { payload: msg, .. }) => {
                    let id = (&msg[..]).get_u32();
                    if msg != payload(id) {
                        corrupted += 1;
                    } else if std::mem::replace(&mut seen[id as usize], true) {
                        duplicates += 1;
                    } else {
                        completed[id as usize % SIZES.len()] += 1;
                    }
                }
                Some(Event::Connected { .. }) => {}
                Some(Event::LargeAcked { .. }) => {}
                Some(Event::Disconnected { .. }) | None => {
                    println!("disconnected before the deadline");
                    break false;
                }
            },
            _ = &mut deadline => break true,
        }
    };

    let per_size = TOTAL / SIZES.len() as u32;
    for (n, &done) in completed.iter().enumerate() {
        let n = n + 1;
        println!(
            "{n} fragments: {done:>3}/{per_size} = {:.2} (expected ~{:.2})",
            done as f64 / per_size as f64,
            ARRIVAL.powi(n as i32)
        );
    }
    println!("duplicates {duplicates}, corrupted {corrupted}");

    if !reached_deadline
        || completed.contains(&0)
        || !too_large_ok
        || duplicates != 0
        || corrupted != 0
    {
        std::process::exit(1);
    }
    Ok(())
}

/// [id: u32] 뒤를 메시지마다 다른 바이트로 채운다. 251은 FRAGMENT_LEN의 약수가 아니라서 조각이 다른 자리에 쓰이면 드러난다.
fn payload(id: u32) -> Bytes {
    let len = SIZES[id as usize % SIZES.len()];
    let mut buf = BytesMut::with_capacity(len);
    buf.put_u32(id);
    buf.extend((4..len).map(|j| (j % 251) as u8 ^ id as u8));
    buf.freeze()
}
