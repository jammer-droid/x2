//! hub 시계 맞추기(docs/adr/0006). node와 Unity 플러그인이 같은 코드로 맞춘다(docs/adr/0019).

use std::time::Duration;

use bytes::Bytes;
use prost::Message;
use tokio::time::{Instant, sleep};

use crate::net::{Channel, PeerSender};
use crate::proto::packet::Body;
use crate::proto::{Packet, TimeSync, TimeSyncReply};

// 동기화 묶음: TimeSync를 SYNC_GAP 간격으로 하나씩 flush한다. 한 번에 flush하면 한 패킷에 묶여 샘플이 독립이 아니다.
const SYNC_SAMPLES: u32 = 8;
const SYNC_GAP: Duration = Duration::from_millis(10);
// 마지막 TimeSync 뒤 답을 모으는 시간. 손실 프록시의 최대 RTT(160ms)보다 길다.
const SYNC_WAIT: Duration = Duration::from_millis(200);
const SYNC_WINDOW: Duration = SYNC_GAP
    .saturating_mul(SYNC_SAMPLES - 1)
    .saturating_add(SYNC_WAIT);
// 묶음을 보내기 시작한 때부터 1초 뒤에 다음 묶음을 보낸다.
const RESYNC_EVERY: Duration = Duration::from_secs(1);
// 새 offset이 쓰는 offset과 이만큼 넘게 다를 때만 바꾼다. 측정 잡음(localhost 1ms 미만)은 따르지 않는다.
const RESYNC_THRESHOLD_US: i64 = 2_000;

// [DEBUG-clk] 같은 시계를 쓰는 환경에서도 Unity 플러그인만 1.5% 느리게 간다.
pub(crate) static SLOW_CLIENT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 내 시계: start부터 흐른 µs
pub fn micros(start: Instant) -> u64 {
    let us = start.elapsed().as_micros() as u64;
    if SLOW_CLIENT.load(std::sync::atomic::Ordering::Relaxed) {
        us * 197 / 200
    } else {
        us
    }
}

/// TimeSync 답 하나. offset = hub 시계 − 내 시계(µs)
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub rtt: u64,
    pub offset: i64,
}

/// 묶음을 보내고 받는 즉시 답을 적어, 묶음마다 RTT가 가장 작은 답으로 offset을 정한다.
pub struct Clock {
    start: Instant,
    best: Option<Sample>,     // 모으는 묶음에서 RTT가 가장 작은 답
    used: Option<Sample>,     // 쓰는 offset과 마지막 묶음의 RTT. 첫 동기화 전에는 None
    batch_start: Option<u64>, // 이전 묶음의 늦은 답은 쓰지 않는다.
    due: Instant,
}

impl Clock {
    /// 첫 묶음을 hub에 보낸다.
    pub fn new(hub: &PeerSender, start: Instant) -> Self {
        let mut clock = Self {
            start,
            best: None,
            used: None,
            batch_start: None,
            due: Instant::now(),
        };
        clock.send(hub);
        clock
    }

    /// close를 부를 때
    pub fn due(&self) -> Instant {
        self.due
    }

    /// TimeSyncReply를 받는 즉시 부른다. 미루면 그 대기가 RTT에 섞인다.
    pub fn reply(&mut self, reply: TimeSyncReply) {
        if self.batch_start.is_none_or(|t| reply.sender_time < t) {
            return;
        }
        let recv = micros(self.start);
        let rtt = recv - reply.sender_time;
        let offset = (reply.hub_time + rtt / 2) as i64 - recv as i64;
        if self.best.is_none_or(|b| rtt < b.rtt) {
            self.best = Some(Sample { rtt, offset });
        }
    }

    /// due에 모은 묶음을 마감하거나 다음 묶음을 보낸다. 쓰는 값을 돌려주고, 첫 동기화 전에는 None이다.
    /// 첫 동기화는 답이 하나라도 오면 마치고, 그 뒤로는 offset이 RESYNC_THRESHOLD_US 넘게 다를 때만 바꾼다. RTT는 묶음마다 바꾼다.
    pub fn close(&mut self, hub: &PeerSender) -> Option<Sample> {
        if let Some(best) = self.best.take() {
            self.used = Some(match self.used {
                Some(used) if (best.offset - used.offset).abs() <= RESYNC_THRESHOLD_US => Sample {
                    rtt: best.rtt,
                    offset: used.offset,
                },
                _ => best,
            });
        }
        if self.batch_start.take().is_some() && self.used.is_some() {
            self.due += RESYNC_EVERY - SYNC_WINDOW;
        } else {
            self.send(hub);
        }
        self.used
    }

    fn send(&mut self, hub: &PeerSender) {
        self.batch_start = Some(micros(self.start));
        self.due = Instant::now() + SYNC_WINDOW;
        let (hub, start) = (hub.clone(), self.start);
        tokio::spawn(async move {
            for _ in 0..SYNC_SAMPLES {
                let packet = Packet {
                    body: Some(Body::TimeSync(TimeSync {
                        sender_time: micros(start),
                    })),
                };
                if hub
                    .send_now(Channel::Unreliable, Bytes::from(packet.encode_to_vec()))
                    .is_err()
                {
                    return;
                }
                sleep(SYNC_GAP).await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{sync::mpsc, time::sleep_until};

    #[tokio::test(start_paused = true)]
    async fn resync_applies_each_batch_within_its_collection_window() {
        let (tx, mut probes) = mpsc::unbounded_channel();
        let hub = PeerSender::tcp(tx);
        let start = Instant::now();
        let mut clock = Clock::new(&hub, start);
        for (second, offset) in [0, 5_000, 10_000].into_iter().enumerate() {
            let expected_send = start + Duration::from_secs(second as u64);
            let mut sent = None;
            loop {
                tokio::select! {
                    probe = probes.recv() => {
                        let Some(Body::TimeSync(probe)) = Packet::decode(probe.unwrap()).unwrap().body else {
                            panic!("expected TimeSync")
                        };
                        sent.get_or_insert(Instant::now());
                        clock.reply(TimeSyncReply {
                            sender_time: probe.sender_time,
                            hub_time: probe.sender_time + offset,
                        });
                    }
                    _ = sleep_until(clock.due()) => {
                        assert!(Instant::now() <= expected_send + Duration::from_millis(270));
                        let sample = clock.close(&hub);
                        if let Some(sent) = sent {
                            assert_eq!(sample.unwrap().offset, offset as i64);
                            assert_eq!(sent.elapsed(), Duration::from_millis(270));
                            assert_eq!(sent, expected_send);
                            break;
                        }
                    }
                }
            }
        }
    }
}
