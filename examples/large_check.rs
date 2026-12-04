//! Large 채널 전달 검증.
//!
//! 손실 프록시를 사이에 두고 클라이언트가 크기가 다른 메시지를 Large로 보낸다.
//! 서버가 받은 메시지가 보낸 순서대로, 바이트 그대로인지 본다.
//! 정상: 7/7이 순서·바이트 그대로(아니면 exit 1). 1MiB는 하나에 3–4초씩 걸려 차례로 온다.

mod common;

use std::time::{Duration, Instant};

use bytes::Bytes;
use x2::error::{Error, Result};
use x2::net::{Channel, Event, MAX_LARGE_LEN};

const DEADLINE: Duration = Duration::from_secs(120);
/// udp::packet::SLICE_LEN. 슬라이스 하나에 꽉 차는 크기와 하나를 넘는 크기를 본다.
const SLICE_LEN: usize = 1181;
const SIZES: [usize; 7] = [
    0,
    SLICE_LEN,
    SLICE_LEN + 1,
    MAX_LARGE_LEN,
    MAX_LARGE_LEN,
    MAX_LARGE_LEN,
    MAX_LARGE_LEN,
];

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let (tx, mut server_events) = common::start().await?;

    let too_large = tx.send(Channel::Large, Bytes::from(vec![0; MAX_LARGE_LEN + 1]));
    let too_large_ok = matches!(too_large, Err(Error::TooLarge));
    println!("{:>8} B rejected: {too_large_ok}", MAX_LARGE_LEN + 1);

    let sent: Vec<Bytes> = SIZES
        .iter()
        .enumerate()
        .map(|(i, &len)| payload(i, len))
        .collect();
    let started = Instant::now();
    for payload in &sent {
        tx.send(Channel::Large, payload.clone())?;
    }

    let mut received = Vec::new();
    let deadline = tokio::time::sleep(DEADLINE);
    tokio::pin!(deadline);
    while received.len() < sent.len() {
        tokio::select! {
            event = server_events.recv() => match event {
                Some(Event::Message { payload, .. }) => received.push((payload, started.elapsed())),
                Some(Event::Connected { .. }) => {}
                Some(Event::LargeAcked { .. }) => {}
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

    // 받은 순서대로 보낸 것과 견준다. 순서가 바뀌거나 바이트가 다르면 그 자리에서 false다.
    for (i, (payload, at)) in received.iter().enumerate() {
        let same = sent[i] == payload;
        println!("{i}: {:>8} B at {at:?} same: {same}", payload.len());
    }
    let all_ok = too_large_ok
        && received.len() == sent.len()
        && received.iter().zip(&sent).all(|((r, _), s)| r == s);
    println!(
        "received {}/{} in order, bytes equal: {all_ok}",
        received.len(),
        sent.len()
    );

    // 결과는 위에서 찍었다. 실패는 종료 코드로만 알린다.
    if !all_ok {
        std::process::exit(1);
    }
    Ok(())
}

/// 메시지마다 다른 바이트로 채운다. 251은 SLICE_LEN의 약수가 아니라서 슬라이스가 다른 자리에 쓰이면 드러난다.
fn payload(i: usize, len: usize) -> Bytes {
    (0..len).map(|j| (j % 251) as u8 ^ i as u8).collect()
}
