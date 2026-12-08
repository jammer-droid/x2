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
// 첫 동기화가 마지막 TimeSync 뒤 답을 모으는 시간. 손실 프록시의 최대 RTT(160ms)보다 길다.
const SYNC_WAIT: Duration = Duration::from_millis(200);
// 재동기화는 직전 묶음을 다음 묶음을 보낼 때 마감한다.
const RESYNC_EVERY: Duration = Duration::from_secs(5);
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
    best: Option<Sample>, // 모으는 묶음에서 RTT가 가장 작은 답
    used: Option<Sample>, // 쓰는 offset과 마지막 묶음의 RTT. 첫 동기화 전에는 None
    due: Instant,         // 모으는 묶음을 마감하고 다음 묶음을 보낼 때
}

impl Clock {
    /// 첫 묶음을 hub에 보낸다.
    pub fn new(hub: &PeerSender, start: Instant) -> Self {
        let mut clock = Self {
            start,
            best: None,
            used: None,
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
        let recv = micros(self.start);
        let rtt = recv - reply.sender_time;
        let offset = (reply.hub_time + rtt / 2) as i64 - recv as i64;
        if self.best.is_none_or(|b| rtt < b.rtt) {
            self.best = Some(Sample { rtt, offset });
        }
    }

    /// due에 부른다. 모은 묶음을 마감하고 다음 묶음을 보내고, 쓰는 offset과 마지막 묶음의 RTT를 돌려준다. 첫 동기화를 마치기 전에는 None이다.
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
        self.send(hub);
        self.used
    }

    /// TimeSync 묶음을 보내고 due를 정한다. 첫 동기화 전에는 마지막 TimeSync 뒤 SYNC_WAIT까지 답을 모은다.
    fn send(&mut self, hub: &PeerSender) {
        self.due = Instant::now()
            + match self.used {
                Some(_) => RESYNC_EVERY,
                None => SYNC_GAP * (SYNC_SAMPLES - 1) + SYNC_WAIT,
            };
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
