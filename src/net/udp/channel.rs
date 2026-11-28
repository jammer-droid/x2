use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use bytes::Bytes;
use tracing::debug;

use super::packet::Msg;
use crate::error::Result;
use crate::net::{Channel, DisconnectReason};
use crate::util::seq_gt;

pub const COUNT: usize = 3;

/// 채널을 Channel 선언 순서대로 하나씩 만든다. Peer는 `channel as usize`로 찾는다.
pub fn new_all() -> [Chan; COUNT] {
    [
        Chan::Reliable(ChannelState::new(Channel::Ordered)),
        Chan::Reliable(ChannelState::new(Channel::Unordered)),
        Chan::Unreliable(Unreliable::default()),
    ]
}

/// Channel 종류
pub enum Chan {
    Reliable(ChannelState),
    Unreliable(Unreliable),
}

impl Chan {
    pub fn enqueue(&mut self, payload: Bytes) {
        match self {
            Chan::Reliable(c) => c.enqueue(payload),
            Chan::Unreliable(c) => c.enqueue(payload),
        }
    }

    pub fn take_sendable(
        &mut self,
        now: Instant,
        rto: Duration,
        max_retries: u32,
        out: &mut Vec<Msg>,
    ) -> Result<(), DisconnectReason> {
        match self {
            Chan::Reliable(c) => c.take_sendable(now, rto, max_retries, out),
            Chan::Unreliable(c) => {
                c.take_sendable(out);
                Ok(())
            }
        }
    }

    pub fn on_ack(&mut self, msg_id: u16) {
        match self {
            Chan::Reliable(c) => c.on_ack(msg_id),
            Chan::Unreliable(_) => { /* Unreliable은 메시지 수신 여부를 관리하지 않는다. */
            }
        }
    }

    pub fn is_pending(&self, msg_id: u16) -> bool {
        match self {
            Chan::Reliable(c) => c.is_pending(msg_id),
            Chan::Unreliable(_) => false,
        }
    }

    /// 앱에 올릴 payload를 out에 넣는다.
    pub fn receive(&mut self, msg_id: u16, payload: Bytes, out: &mut Vec<Bytes>) {
        match self {
            Chan::Reliable(c) => c.receive(msg_id, payload, out),
            Chan::Unreliable(_) => out.push(payload),
        }
    }
}

struct PendingMsg {
    payload: Bytes,
    last_sent_at: Option<Instant>, // None: 미전송, Some: 마지막 전송 시간
    retries: u32,
}

// Reliable Channel
pub struct ChannelState {
    /// 채널 식별자
    channel: Channel,
    /// true면 ack가 올 때까지 기억했다가 다시 보낸다. false면 한 번 내놓고 잊는다.
    resend: bool,
    /// 채널마다 msg_id를 관리한다.
    next_id: u16,
    /// 보낼 메시지와, 보냈지만 아직 ack를 받지 못한 메시지
    pending: HashMap<u16, PendingMsg>,
    /// pending에 있는 msg_id 목록
    order: VecDeque<u16>,
    /// Unreliable은 수신 상태가 없다.
    recv: Option<RecvWindow>,
}

impl ChannelState {
    fn new(channel: Channel) -> Self {
        let (resend, recv) = match channel {
            Channel::Ordered => (
                true,
                Some(RecvWindow {
                    hold: true,
                    ..Default::default()
                }),
            ),
            Channel::Unordered => (true, Some(RecvWindow::default())),
            Channel::Unreliable => (false, None),
        };
        Self {
            channel,
            resend,
            next_id: 0,
            pending: HashMap::new(),
            order: VecDeque::new(),
            recv,
        }
    }

    pub fn enqueue(&mut self, payload: Bytes) {
        let msg_id = self.next_id;
        self.next_id = msg_id.wrapping_add(1);

        self.pending.insert(
            msg_id,
            PendingMsg {
                payload,
                last_sent_at: None,
                retries: 0,
            },
        );
        self.order.push_back(msg_id);
    }

    /// pending 상태인 메시지와, rto가 지난 메시지를 out에 넣어 돌려준다.
    /// 재시도 한도를 초과한 메시지는 RetriesExceeded를 반환한다.
    pub fn take_sendable(
        &mut self,
        now: Instant,
        rto: Duration,
        max_retries: u32,
        out: &mut Vec<Msg>,
    ) -> Result<(), DisconnectReason> {
        for _ in 0..self.order.len() {
            let Some(msg_id) = self.order.pop_front() else {
                break;
            };
            // ack를 받아 pending에서 빠진 메시지는 order에서도 뺀다.
            let Some(pending) = self.pending.get_mut(&msg_id) else {
                continue;
            };

            match pending.last_sent_at {
                None => {}
                Some(t) if now.saturating_duration_since(t) >= rto => {
                    if pending.retries >= max_retries {
                        // 재전송 한도 초과
                        return Err(DisconnectReason::RetriesExceeded);
                    }
                    pending.retries += 1;
                    debug!(channel = ?self.channel, msg_id, retries = pending.retries, ?rto, "retransmit");
                }
                // rto가 아직 지나지 않은 메시지
                Some(_) => {
                    self.order.push_back(msg_id);
                    continue;
                }
            }

            pending.last_sent_at = Some(now);
            out.push(Msg {
                channel: self.channel,
                msg_id,
                payload: pending.payload.clone(),
            });

            if self.resend {
                self.order.push_back(msg_id);
            } else {
                self.pending.remove(&msg_id);
            }
        }
        Ok(())
    }

    /// 상대방이 받은 메시지를 pending 목록에서 지운다. order에 남은 msg_id는 take_sendable에서 정리된다.
    pub fn on_ack(&mut self, msg_id: u16) {
        self.pending.remove(&msg_id);
    }

    /// 아직 ack를 기다리는 메시지인지 확인한다.
    pub fn is_pending(&self, msg_id: u16) -> bool {
        self.pending.contains_key(&msg_id)
    }

    /// 사용자에게 전달할 payload를 out에 넣는다.
    pub fn receive(&mut self, msg_id: u16, payload: Bytes, out: &mut Vec<Bytes>) {
        match &mut self.recv {
            Some(window) => window.receive(msg_id, payload, out),
            None => out.push(payload),
        }
    }
}

/// Unreliable Channel: fire-and-forget
#[derive(Default)]
pub struct Unreliable {
    next_id: u16,
    queue: VecDeque<(u16, Bytes)>,
}

impl Unreliable {
    fn enqueue(&mut self, payload: Bytes) {
        let msg_id = self.next_id;
        self.next_id = msg_id.wrapping_add(1);
        self.queue.push_back((msg_id, payload));
    }

    /// 쌓인 메시지를 넣은 순서대로 모두 내놓는다.
    fn take_sendable(&mut self, out: &mut Vec<Msg>) {
        out.extend(self.queue.drain(..).map(|(msg_id, payload)| Msg {
            channel: Channel::Unreliable,
            msg_id,
            payload,
        }));
    }
}

/// Reliable 채널의 수신 윈도우
#[derive(Default)]
struct RecvWindow {
    next: u16,
    ahead: HashMap<u16, Bytes>,
    hold: bool,
}

impl RecvWindow {
    fn receive(&mut self, msg_id: u16, payload: Bytes, out: &mut Vec<Bytes>) {
        if msg_id == self.next {
            out.push(payload);
            self.next = self.next.wrapping_add(1);
            while let Some(held) = self.ahead.remove(&self.next) {
                if self.hold {
                    out.push(held);
                }
                self.next = self.next.wrapping_add(1);
            }
        } else if seq_gt(msg_id, self.next) && !self.ahead.contains_key(&msg_id) {
            if self.hold {
                self.ahead.insert(msg_id, payload);
            } else {
                // 이미 올렸으므로 payload는 두지 않는다.
                self.ahead.insert(msg_id, Bytes::new());
                out.push(payload);
            }
        }
        // 그 밖은 next보다 앞이거나 ahead에 이미 있다. 둘 다 중복이다.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Channel::{Ordered, Unordered, Unreliable};

    const RTO: Duration = Duration::from_millis(200);

    fn msg(channel: Channel, msg_id: u16, payload: &'static [u8]) -> Msg {
        Msg {
            channel,
            msg_id,
            payload: Bytes::from_static(payload),
        }
    }

    /// 채널이 지금 내놓는 메시지
    fn sendable(
        channel: &mut ChannelState,
        now: Instant,
        max_retries: u32,
    ) -> Result<Vec<Msg>, DisconnectReason> {
        let mut out = Vec::new();
        channel.take_sendable(now, RTO, max_retries, &mut out)?;
        Ok(out)
    }

    #[test]
    fn send_retransmits_after_rto_until_acked() {
        let mut channel = ChannelState::new(Ordered);
        let t0 = Instant::now();

        channel.enqueue(Bytes::from_static(b"hello"));

        // 최초 전송: retries 0
        assert_eq!(
            sendable(&mut channel, t0, 3).unwrap(),
            vec![msg(Ordered, 0, b"hello")]
        );
        assert_eq!(channel.pending[&0].retries, 0);

        // RTO(200ms) 미만 경과 시 다시 내놓지 않는다.
        let before_rto = sendable(&mut channel, t0 + Duration::from_millis(199), 3).unwrap();
        assert!(before_rto.is_empty());

        // RTO 이상 경과 시 같은 msg_id로 다시 내놓는다.
        let t1 = t0 + Duration::from_millis(200);
        assert_eq!(
            sendable(&mut channel, t1, 3).unwrap(),
            vec![msg(Ordered, 0, b"hello")]
        );
        assert_eq!(channel.pending[&0].retries, 1);

        // 재전송 직후에는 다시 rto 미만 동안 내놓지 않는다.
        let after_retrans = sendable(&mut channel, t1 + Duration::from_millis(199), 3).unwrap();
        assert!(after_retrans.is_empty());

        // ACK 수신 시 완료 처리 및 다음 take_sendable에서 order 정리
        channel.on_ack(0);
        assert!(!channel.is_pending(0));
        let after_ack = sendable(&mut channel, t1 + Duration::from_millis(400), 3).unwrap();
        assert!(after_ack.is_empty());
        assert!(channel.order.is_empty());
    }

    #[test]
    fn send_fails_after_max_retries() {
        let mut channel = ChannelState::new(Ordered);
        let t0 = Instant::now();

        // 최초 전송(retries 0) + 1차 재전송(retries 1) + 2차 재전송(retries 2)
        channel.enqueue(Bytes::from_static(b"ping"));
        assert_eq!(sendable(&mut channel, t0, 2).unwrap().len(), 1);

        let t1 = t0 + RTO;
        assert_eq!(sendable(&mut channel, t1, 2).unwrap().len(), 1);
        assert_eq!(channel.pending[&0].retries, 1);

        let t2 = t1 + RTO;
        assert_eq!(sendable(&mut channel, t2, 2).unwrap().len(), 1);
        assert_eq!(channel.pending[&0].retries, 2);

        // max_retries(2) 도달 후 다시 rto 경과 시 RetriesExceeded 반환
        let t3 = t2 + RTO;
        assert_eq!(
            sendable(&mut channel, t3, 2),
            Err(DisconnectReason::RetriesExceeded)
        );
    }

    #[test]
    fn send_counts_msg_ids_per_channel() {
        let mut channels = new_all();

        channels[Ordered as usize].enqueue(Bytes::from_static(b"o0"));
        channels[Unordered as usize].enqueue(Bytes::from_static(b"u0"));
        channels[Ordered as usize].enqueue(Bytes::from_static(b"o1"));
        channels[Unreliable as usize].enqueue(Bytes::from_static(b"x"));
        channels[Unordered as usize].enqueue(Bytes::from_static(b"u1"));

        // 채널마다 0부터 이어지는 msg_id를 받고, 채널 순서대로 나온다.
        let now = Instant::now();
        let mut msgs = Vec::new();
        for channel in &mut channels {
            channel.take_sendable(now, RTO, 3, &mut msgs).unwrap();
        }
        assert_eq!(
            msgs,
            vec![
                msg(Ordered, 0, b"o0"),
                msg(Ordered, 1, b"o1"),
                msg(Unordered, 0, b"u0"),
                msg(Unordered, 1, b"u1"),
                msg(Unreliable, 0, b"x"),
            ]
        );
    }

    #[test]
    fn send_unreliable_once_without_resend() {
        // Unreliable은 Channel variant로 import되어 있어 구조체는 super::로 부른다.
        let mut channel = super::Unreliable::default();

        channel.enqueue(Bytes::from_static(b"x"));
        let mut out = Vec::new();
        channel.take_sendable(&mut out);
        assert_eq!(out, vec![msg(Unreliable, 0, b"x")]);

        // ack가 오지 않아도 다시 내놓지 않는다.
        let mut later = Vec::new();
        channel.take_sendable(&mut later);
        assert!(later.is_empty());
    }

    /// RecvWindow가 이번에 앱에 올린 payload
    fn recv(window: &mut RecvWindow, msg_id: u16, payload: Bytes) -> Vec<Bytes> {
        let mut out = Vec::new();
        window.receive(msg_id, payload, &mut out);
        out
    }

    /// Unordered 창이 msg_id를 앱에 올렸는지
    fn accept(window: &mut RecvWindow, msg_id: u16) -> bool {
        !recv(window, msg_id, Bytes::new()).is_empty()
    }

    #[test]
    fn dedup_in_order_advances_watermark_without_buffering() {
        let mut dedup = RecvWindow::default();
        assert_eq!(dedup.next, 0);

        for id in 0..4 {
            assert!(accept(&mut dedup, id));
            assert_eq!(dedup.next, id + 1);
            assert!(dedup.ahead.is_empty());
        }
    }

    #[test]
    fn dedup_out_of_order_drains_contiguous_entries_on_gap_fill() {
        let mut dedup = RecvWindow::default();

        for id in [1, 2, 4] {
            assert!(accept(&mut dedup, id));
        }
        assert_eq!(dedup.next, 0);
        assert_eq!(dedup.ahead.len(), 3);

        // 0이 도착하면 1, 2까지 연쇄 전진하고 4만 남는다.
        assert!(accept(&mut dedup, 0));
        assert_eq!(dedup.next, 3);
        assert_eq!(dedup.ahead.len(), 1);
        assert!(dedup.ahead.contains_key(&4));

        // 3이 도착하면 4까지 연쇄 전진하고 집합이 비워진다.
        assert!(accept(&mut dedup, 3));
        assert_eq!(dedup.next, 5);
        assert!(dedup.ahead.is_empty());
    }

    #[test]
    fn dedup_rejects_past_and_buffered_duplicates() {
        let mut dedup = RecvWindow::default();

        assert!(accept(&mut dedup, 0));
        assert!(accept(&mut dedup, 1));
        assert_eq!(dedup.next, 2);

        // next 미만 과거 중복 거부
        assert!(!accept(&mut dedup, 0));
        assert!(!accept(&mut dedup, 1));
        assert_eq!(dedup.next, 2);
        assert!(dedup.ahead.is_empty());

        // 미래 번호 버퍼링 후 중복 거부
        assert!(accept(&mut dedup, 3));
        assert!(accept(&mut dedup, 5));
        assert!(!accept(&mut dedup, 3));
        assert!(!accept(&mut dedup, 5));
        assert_eq!(dedup.ahead.len(), 2);

        // 2 도착 -> 3까지 연쇄 전진 후 과거·버퍼 중복 모두 거부
        assert!(accept(&mut dedup, 2));
        assert_eq!(dedup.next, 4);
        assert!(!accept(&mut dedup, 2));
        assert!(!accept(&mut dedup, 3));
        assert!(!accept(&mut dedup, 5));
        assert_eq!(dedup.ahead.len(), 1);
        assert!(dedup.ahead.contains_key(&5));
    }

    #[test]
    fn dedup_wraparound_65535_to_0_and_32768_boundary() {
        let mut dedup = RecvWindow::default();
        dedup.next = 65534;

        // 65535 -> 0 wrap-around 너머 미래 번호가 먼저 도착
        assert!(accept(&mut dedup, 0));
        assert!(accept(&mut dedup, 1));
        assert!(!accept(&mut dedup, 0));
        assert_eq!(dedup.next, 65534);
        assert_eq!(dedup.ahead.len(), 2);

        assert!(accept(&mut dedup, 65534));
        assert_eq!(dedup.next, 65535);
        assert_eq!(dedup.ahead.len(), 2);

        // 65535 도착 시 0, 1까지 wrap-around 연쇄 전진
        assert!(accept(&mut dedup, 65535));
        assert_eq!(dedup.next, 2);
        assert!(dedup.ahead.is_empty());

        // wrap-around 이전 과거 번호 중복 거부
        for past in [65534, 65535, 0, 1] {
            assert!(!accept(&mut dedup, past));
        }

        // 32768 정반대 경계 거부 및 received 미삽입
        assert!(!accept(&mut dedup, 2u16.wrapping_add(32768)));
        assert!(dedup.ahead.is_empty());

        // 최대 과거(delta = -32767) 거부, 최대 미래(delta = +32767) 수락 후 중복 거부
        assert!(!accept(&mut dedup, 2u16.wrapping_sub(32767)));
        let max_future = 2u16.wrapping_add(32767);
        assert!(accept(&mut dedup, max_future));
        assert!(!accept(&mut dedup, max_future));
        assert_eq!(dedup.ahead.len(), 1);
    }

    fn payloads(names: &[&'static str]) -> Vec<Bytes> {
        names
            .iter()
            .map(|n| Bytes::from_static(n.as_bytes()))
            .collect()
    }

    #[test]
    fn ordered_in_order_deliver_immediately() {
        let mut buf = RecvWindow {
            hold: true,
            ..Default::default()
        };

        for i in 0..4 {
            let out = recv(&mut buf, i, Bytes::from(format!("msg-{i}")));
            assert_eq!(out, vec![Bytes::from(format!("msg-{i}"))]);
        }

        assert_eq!(buf.next, 4);
        assert!(buf.ahead.is_empty());
    }

    #[test]
    fn ordered_out_of_order_drains_contiguous_on_gap_fill() {
        let mut buf = RecvWindow {
            hold: true,
            ..Default::default()
        };

        // 1, 2, 4 먼저 도착 -> 모두 대기 버퍼에 보관, 방출 없음
        for id in [1u16, 2, 4] {
            let out = recv(&mut buf, id, Bytes::from(format!("msg-{id}")));
            assert!(out.is_empty());
        }
        assert_eq!(buf.next, 0);
        assert_eq!(buf.ahead.len(), 3);

        // 0 도착 -> 0, 1, 2만 순서대로 연쇄 방출, 4는 3을 기다리며 유지
        let out = recv(&mut buf, 0, Bytes::from_static(b"msg-0"));
        assert_eq!(out, payloads(&["msg-0", "msg-1", "msg-2"]));
        assert_eq!(buf.next, 3);
        assert_eq!(buf.ahead.len(), 1);

        // 3 도착 -> 3, 4 연쇄 방출 후 버퍼 비워짐
        let out = recv(&mut buf, 3, Bytes::from_static(b"msg-3"));
        assert_eq!(out, payloads(&["msg-3", "msg-4"]));
        assert_eq!(buf.next, 5);
        assert!(buf.ahead.is_empty());
    }

    #[test]
    fn ordered_ignores_past_and_buffered_duplicates() {
        let mut buf = RecvWindow {
            hold: true,
            ..Default::default()
        };

        assert_eq!(recv(&mut buf, 0, Bytes::from_static(b"m0")).len(), 1);
        assert_eq!(recv(&mut buf, 1, Bytes::from_static(b"m1")).len(), 1);
        assert_eq!(buf.next, 2);

        // 이미 전달된 과거 번호 중복 무시
        assert!(recv(&mut buf, 0, Bytes::from_static(b"dup-0")).is_empty());
        assert!(recv(&mut buf, 1, Bytes::from_static(b"dup-1")).is_empty());
        assert_eq!(buf.next, 2);
        assert!(buf.ahead.is_empty());

        // 버퍼에 대기 중인 미래 번호 중복 무시 및 기존 payload 유지
        assert!(recv(&mut buf, 4, Bytes::from_static(b"orig-4")).is_empty());
        assert!(recv(&mut buf, 4, Bytes::from_static(b"dup-4")).is_empty());
        assert_eq!(buf.ahead.len(), 1);

        // 2, 3 채워서 4까지 방출 시 orig-4가 그대로 나와야 한다
        assert_eq!(recv(&mut buf, 2, Bytes::from_static(b"m2")).len(), 1);
        let out = recv(&mut buf, 3, Bytes::from_static(b"m3"));
        assert_eq!(out, payloads(&["m3", "orig-4"]));
        assert_eq!(buf.next, 5);
        assert!(buf.ahead.is_empty());
    }

    #[test]
    fn ordered_wraparound_65535_to_0_and_32768_boundary() {
        let mut buf = RecvWindow {
            hold: true,
            ..Default::default()
        };
        buf.next = 65534;

        // 65535 -> 0 wrap-around 너머 미래 번호 선도착 버퍼링
        assert!(recv(&mut buf, 0, Bytes::from_static(b"m0")).is_empty());
        assert!(recv(&mut buf, 1, Bytes::from_static(b"m1")).is_empty());
        assert_eq!(buf.next, 65534);
        assert_eq!(buf.ahead.len(), 2);

        // 65534 도착 -> 65534만 방출
        let out = recv(&mut buf, 65534, Bytes::from_static(b"m65534"));
        assert_eq!(out, payloads(&["m65534"]));
        assert_eq!(buf.next, 65535);
        assert_eq!(buf.ahead.len(), 2);

        // 65535 도착 -> 65535, 0, 1 연쇄 방출
        let out = recv(&mut buf, 65535, Bytes::from_static(b"m65535"));
        assert_eq!(out, payloads(&["m65535", "m0", "m1"]));
        assert_eq!(buf.next, 2);
        assert!(buf.ahead.is_empty());

        // wrap-around 이전 과거 번호 중복 거부
        for past in [65534u16, 65535, 0, 1] {
            assert!(recv(&mut buf, past, Bytes::from_static(b"past")).is_empty());
        }
        assert!(buf.ahead.is_empty());

        // 차이 32768 정반대 경계 거부 및 버퍼 미삽입
        assert!(
            recv(
                &mut buf,
                2u16.wrapping_add(32768),
                Bytes::from_static(b"boundary")
            )
            .is_empty()
        );
        assert_eq!(buf.next, 2);
        assert!(buf.ahead.is_empty());
    }
}
