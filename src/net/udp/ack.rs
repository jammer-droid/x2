use std::collections::HashMap;
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};

use super::packet::{MAX_BATCH_BYTES, Msg, MsgChannel, PacketHeader};
use crate::util::seq_gt;

/// 마지막으로 헤더를 보낸 뒤 latest가 이만큼 전진하면 ack만 담은 패킷을 보낸다 (ADR 0004).
const ACK_EVERY: u32 = 16;

struct RecvAck {
    latest: u16,
    bits: u32,
    /// 마지막으로 헤더를 보낸 뒤 latest가 전진한 칸 수
    advanced: u32,
}

impl RecvAck {
    fn new(seq: u16) -> Self {
        Self {
            latest: seq,
            bits: 0,
            advanced: 0,
        }
    }

    fn on_recv(&mut self, seq: u16) {
        if seq_gt(seq, self.latest) {
            let delta = seq.wrapping_sub(self.latest) as u32;
            let shifted = self.bits.checked_shl(delta).unwrap_or(0);
            let prev_latest = 1u32.checked_shl(delta - 1).unwrap_or(0);
            self.bits = shifted | prev_latest;
            self.latest = seq;
            self.advanced += delta;
        } else if seq_gt(self.latest, seq) {
            let delta = self.latest.wrapping_sub(seq) as u32;
            if delta <= 32 {
                self.bits |= 1u32 << (delta - 1);
            }
        }
        // 차이 0(중복)과 32768(정반대 경계)은 무시한다.
    }
}

/// 내가 상대방으로부터 받은 패킷을 기억해 상대에게 알려 줄 ACK를 만든다.
pub struct RecvAckState(Option<RecvAck>);

impl RecvAckState {
    pub fn new() -> Self {
        Self(None)
    }

    fn on_recv(&mut self, seq: u16) {
        match &mut self.0 {
            Some(ack) => ack.on_recv(seq),
            None => self.0 = Some(RecvAck::new(seq)),
        }
    }

    /// seq를 기록하고, 받은 기록이 ack 창 밖으로 밀리기 전에 보낼 ack를 send에 넘긴다.
    /// 한 번에 ACK_EVERY칸 넘게 건너뛰면 앞쪽 기록이 밀려나므로, 기록하기 전 상태를 먼저 넘긴다.
    pub fn receive(&mut self, seq: u16, mut send: impl FnMut(u16, u32)) {
        if let Some(ack) = &self.0
            && seq_gt(seq, ack.latest)
            && seq.wrapping_sub(ack.latest) as u32 > ACK_EVERY
        {
            let (latest, bits) = self.take_header_ack();
            send(latest, bits);
        }
        self.on_recv(seq);
        if self.0.as_ref().is_some_and(|ack| ack.advanced >= ACK_EVERY) {
            let (latest, bits) = self.take_header_ack();
            send(latest, bits);
        }
    }

    fn to_header_ack(&self) -> (u16, u32) {
        match &self.0 {
            Some(ack) => (ack.latest, ack.bits),
            None => (u16::MAX, 0),
        }
    }

    /// 헤더에 실을 ack. 헤더를 보낼 때 부르고, 셈을 0으로 돌린다.
    pub fn take_header_ack(&mut self) -> (u16, u32) {
        if let Some(ack) = &mut self.0 {
            ack.advanced = 0;
        }
        self.to_header_ack()
    }
}

pub struct RttEstimator {
    pub srtt: Option<Duration>,
    initial_rto: Duration,
    min_rto: Duration,
    max_rto: Duration,
}

impl RttEstimator {
    pub fn new(initial_rto: Duration, min_rto: Duration, max_rto: Duration) -> Self {
        assert!(min_rto <= max_rto);
        Self {
            srtt: None,
            initial_rto,
            min_rto,
            max_rto,
        }
    }

    pub fn rto(&self) -> Duration {
        match self.srtt {
            Some(s) => s.saturating_mul(2).clamp(self.min_rto, self.max_rto),
            None => self.initial_rto,
        }
    }

    pub fn update(&mut self, sample: Duration) {
        self.srtt = Some(match self.srtt {
            None => sample,
            Some(prev) => prev.mul_f64(0.9) + sample.mul_f64(0.1),
        })
    }
}

/// msg_id는 채널마다 따로 세므로 패킷에 실린 메시지는 (채널, msg_id)로 구분한다.
pub type MsgKey = (MsgChannel, u16);

struct SentPacket {
    sent_at: Instant,
    msg_ids: Vec<MsgKey>,
}

/*
 * 1. 배칭 송신
 * 2. N : M ACK 패킷 정리
 * 3. RTT 샘플링
 *
 * 세 채널 모두 같은 seq 공간에서 패킷 번호를 받는다.
 * 무엇을 보낼지, 언제 다시 보낼지, 몇 번까지 다시 보낼지는 채널이 정한다 (channel.rs).
 * sent_packets: 보낸 패킷마다 보낸 시각과 실린 메시지
 */
/// 내가 보낸 패킷을 기억해 상대방이 보낸 ACK를 해석한다.
pub struct SendAckState {
    next_seq: u16,
    sent_packets: HashMap<u16, SentPacket>,
    rtt: RttEstimator,
}

impl SendAckState {
    pub fn new(initial_rto: Duration, min_rto: Duration, max_rto: Duration) -> Self {
        Self {
            next_seq: 0,
            sent_packets: HashMap::new(),
            rtt: RttEstimator::new(initial_rto, min_rto, max_rto),
        }
    }

    pub fn rto(&self) -> Duration {
        self.rtt.rto()
    }

    /// ack된 패킷에 실렸던 메시지마다 f를 부른다.
    /// 재전송으로 여러 패킷에 실린 메시지는 패킷마다 한 번씩 불린다.
    pub fn on_ack(&mut self, ack: u16, ack_bits: u32, now: Instant, mut f: impl FnMut(MsgKey)) {
        for i in (0..32).rev() {
            // 과거 32개 패킷 수신 확인
            if (ack_bits >> i) & 1 == 0 {
                continue;
            }

            // 과거에 보냈을 때의 seq
            let seq = ack.wrapping_sub(i + 1);
            if let Some(pkt) = self.sent_packets.remove(&seq) {
                pkt.msg_ids.into_iter().for_each(&mut f);
            }
        }

        if let Some(pkt) = self.sent_packets.remove(&ack) {
            self.rtt.update(now.saturating_duration_since(pkt.sent_at));
            pkt.msg_ids.into_iter().for_each(&mut f);
        }
    }

    /// batch를 패킷 하나로 buf에 쓰고 떼어 낸다.
    fn flush_batch(
        &mut self,
        batch: &[Msg],
        now: Instant,
        token: u64,
        ack: u16,
        ack_bits: u32,
        buf: &mut BytesMut,
    ) -> Bytes {
        let seq = self.next_seq;
        self.next_seq = seq.wrapping_add(1);

        let header = PacketHeader::new(token, seq, ack, ack_bits);
        Msg::encode_packet(&header, batch, buf).expect("batch size fits with MAX_PACKET_SIZE");

        // seq to [msg_id1, msg_id2 ...]
        let msg_ids = batch.iter().map(|msg| (msg.channel, msg.msg_id)).collect();
        self.sent_packets.insert(
            seq,
            SentPacket {
                sent_at: now,
                msg_ids,
            },
        );
        buf.split().freeze()
    }

    /// 채널이 반환한 메시지를 batching 하여 out에 패킷으로 넣는다.
    /// seq 1개 : msg_ids N개
    /// 패킷은 buf에 이어 쓴다. 보낸 패킷이 모두 drop되면 buf는 같은 메모리를 다시 쓴다.
    #[allow(clippy::too_many_arguments)] // 인자가 하나씩 따로 쓰여 묶을 단위가 없다
    pub fn send(
        &mut self,
        msgs: &[Msg],
        now: Instant,
        token: u64,
        ack: u16,
        ack_bits: u32,
        buf: &mut BytesMut,
        out: &mut Vec<Bytes>,
    ) {
        let mut start = 0;
        let mut batch_bytes: usize = 0;

        for (i, msg) in msgs.iter().enumerate() {
            let entry_len = msg.wire_len();
            if i > start && batch_bytes + entry_len > MAX_BATCH_BYTES {
                out.push(self.flush_batch(&msgs[start..i], now, token, ack, ack_bits, buf));
                start = i;
                batch_bytes = 0;
            }
            batch_bytes += entry_len;
        }
        if start < msgs.len() {
            out.push(self.flush_batch(&msgs[start..], now, token, ack, ack_bits, buf));
        }
    }

    /// is_pending 조건을 만족하는 패킷만 유지한다.
    pub fn forget(&mut self, is_pending: impl Fn(MsgKey) -> bool) {
        self.sent_packets
            .retain(|_, sent| sent.msg_ids.iter().any(|key| is_pending(*key)));
    }

    /// ack 전용 패킷을 만든다.
    /// msg 송신이 없기 때문에 sent_packets에는 등록하지 않는다.
    pub fn build_ack_only(
        &mut self,
        token: u64,
        ack: u16,
        ack_bits: u32,
        buf: &mut BytesMut,
    ) -> Bytes {
        let seq = self.next_seq;
        self.next_seq = seq.wrapping_add(1);

        let header = PacketHeader::new(token, seq, ack, ack_bits);
        Msg::encode_packet(&header, &[], buf).unwrap();
        buf.split().freeze()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::net::udp::MAX_PACKET_SIZE;
    use crate::net::udp::packet::MsgChannel::Ordered;
    use crate::net::udp::packet::{CRC_LEN, PACKET_HEADER_LEN, Packet};

    fn msg(channel: MsgChannel, msg_id: u16, payload: Bytes) -> Msg {
        Msg {
            channel,
            msg_id,
            head: Bytes::new(),
            payload,
        }
    }

    /// initial_rto 200ms, min_rto 50ms, max_rto 1s
    fn send_ack() -> SendAckState {
        SendAckState::new(
            Duration::from_millis(200),
            Duration::from_millis(50),
            Duration::from_secs(1),
        )
    }

    fn decode_packet(pkt: &[u8]) -> (PacketHeader, Vec<Msg>) {
        let mut msgs = Vec::new();
        match Packet::decode(Bytes::copy_from_slice(pkt), &mut msgs).unwrap() {
            Packet::Data(header) => (header, msgs),
            other => panic!("expected data packet, got {other:?}"),
        }
    }

    /// send가 이번에 내놓은 패킷
    fn send_msgs(
        sender: &mut SendAckState,
        msgs: Vec<Msg>,
        now: Instant,
        token: u64,
        ack: u16,
        ack_bits: u32,
    ) -> Vec<Bytes> {
        let (mut buf, mut out) = (BytesMut::new(), Vec::new());
        sender.send(&msgs, now, token, ack, ack_bits, &mut buf, &mut out);
        out
    }

    /// on_ack이 이번에 알린 메시지
    fn acked(sender: &mut SendAckState, ack: u16, ack_bits: u32, now: Instant) -> Vec<MsgKey> {
        let mut keys = Vec::new();
        sender.on_ack(ack, ack_bits, now, |key| keys.push(key));
        keys
    }

    fn msg_ids(msgs: &[Msg]) -> Vec<u16> {
        msgs.iter().map(|m| m.msg_id).collect()
    }

    #[test]
    fn recv_ack_initial_none_vs_seq_zero() {
        let mut ack = RecvAckState::new();
        assert_eq!(ack.to_header_ack(), (u16::MAX, 0));

        ack.on_recv(0);
        assert_eq!(ack.to_header_ack(), (0, 0));
    }

    #[test]
    fn recv_ack_in_order_and_out_of_order_recovery() {
        let mut ack = RecvAckState::new();
        for seq in [0, 1, 2, 3] {
            ack.on_recv(seq);
        }
        assert_eq!(ack.to_header_ack(), (3, 0b111));

        let mut lossy = RecvAckState::new();
        for seq in [0, 2, 3] {
            lossy.on_recv(seq);
        }
        assert_eq!(lossy.to_header_ack(), (3, 0b101));

        // 유실됐던 1이 뒤늦게 도착하면 bit 1이 채워진다.
        lossy.on_recv(1);
        assert_eq!(lossy.to_header_ack(), (3, 0b111));
    }

    #[test]
    fn recv_ack_past_window_boundary_32_vs_33() {
        let mut ack = RecvAckState::new();
        ack.on_recv(40);
        assert_eq!(ack.to_header_ack(), (40, 0));

        // delta = 32 -> bit 31 반영
        ack.on_recv(8);
        assert_eq!(ack.to_header_ack(), (40, 1u32 << 31));

        // delta = 33 -> 창 밖이므로 무시
        ack.on_recv(7);
        assert_eq!(ack.to_header_ack(), (40, 1u32 << 31));

        // delta = 1 -> bit 0 반영
        ack.on_recv(39);
        assert_eq!(ack.to_header_ack(), (40, (1u32 << 31) | 1));
    }

    #[test]
    fn recv_ack_large_forward_jump_without_shift_overflow() {
        let mut ack32 = RecvAckState::new();
        ack32.on_recv(0);
        ack32.on_recv(1);
        // delta = 32: 기존 bits는 창 밖, 이전 latest(1)만 bit 31에 남는다.
        ack32.on_recv(33);
        assert_eq!(ack32.to_header_ack(), (33, 1u32 << 31));

        let mut ack33 = RecvAckState::new();
        ack33.on_recv(0);
        ack33.on_recv(1);
        // delta = 33: 이전 latest까지 창 밖이므로 bits는 0이다.
        ack33.on_recv(34);
        assert_eq!(ack33.to_header_ack(), (34, 0));

        // 최대 미래 점프 delta = 32767
        let mut max_jump = RecvAckState::new();
        max_jump.on_recv(0);
        max_jump.on_recv(32767);
        assert_eq!(max_jump.to_header_ack(), (32767, 0));
    }

    #[test]
    fn recv_ack_ignores_duplicate_and_32768_boundary() {
        let mut ack = RecvAckState::new();
        for seq in [10, 12, 13] {
            ack.on_recv(seq);
        }
        let expected = (13, 0b101);
        assert_eq!(ack.to_header_ack(), expected);

        // delta == 0 (중복)
        ack.on_recv(13);
        assert_eq!(ack.to_header_ack(), expected);

        // delta == 32768 (반대편 경계)
        ack.on_recv(13u16.wrapping_add(32768));
        assert_eq!(ack.to_header_ack(), expected);
    }

    #[test]
    fn recv_ack_wraparound_forward_and_past() {
        let mut ack = RecvAckState::new();
        ack.on_recv(65534);
        ack.on_recv(0); // delta = 2 -> bit 1 = 65534, bit 0 = 65535(미수신)
        assert_eq!(ack.to_header_ack(), (0, 0b10));

        ack.on_recv(1); // delta = 1 -> bit 0 = 0, bit 1 = 65535(미수신), bit 2 = 65534
        assert_eq!(ack.to_header_ack(), (1, 0b101));

        // 65535가 뒤늦게 도착 (delta = 2 -> bit 1)
        ack.on_recv(65535);
        assert_eq!(ack.to_header_ack(), (1, 0b111));

        // wrap-around 과거 창 경계: latest = 1에서 65505(delta = 32), 65504(delta = 33)
        ack.on_recv(65505);
        assert_eq!(ack.to_header_ack(), (1, (1u32 << 31) | 0b111));

        ack.on_recv(65504);
        assert_eq!(ack.to_header_ack(), (1, (1u32 << 31) | 0b111));
    }

    /// receive가 바로 보내라고 넘긴 ack
    fn receive(ack: &mut RecvAckState, seq: u16) -> Vec<(u16, u32)> {
        let mut sent = Vec::new();
        ack.receive(seq, |latest, bits| sent.push((latest, bits)));
        sent
    }

    #[test]
    fn recv_ack_sends_ack_only_after_16_seq_advance() {
        let mut ack = RecvAckState::new();
        for seq in 0..=15 {
            assert!(receive(&mut ack, seq).is_empty());
        }
        assert_eq!(receive(&mut ack, 16), vec![(16, 0xFFFF)]);

        // 유실이 섞여도 받은 개수가 아니라 seq 거리로 센다.
        assert!(receive(&mut ack, 24).is_empty());
        assert_eq!(receive(&mut ack, 32), vec![(32, 0xFFFF_8080)]);

        // flush나 tick이 헤더를 실으면 셈을 0으로 돌린다.
        assert!(receive(&mut ack, 40).is_empty());
        ack.take_header_ack();
        assert!(receive(&mut ack, 55).is_empty());
        assert_eq!(receive(&mut ack, 56).len(), 1);
    }

    #[test]
    fn recv_ack_sends_earlier_records_before_large_jump() {
        let mut ack = RecvAckState::new();
        for seq in 0..=9 {
            assert!(receive(&mut ack, seq).is_empty());
        }
        // 50을 기록하면 0..=9는 창 밖으로 밀린다. 그 전에 지금 상태를 먼저 보낸다.
        assert_eq!(receive(&mut ack, 50), vec![(9, 0x1FF), (50, 0)]);
    }

    fn assert_duration_close(actual: Duration, expected: Duration, tolerance: Duration) {
        assert!(
            actual.abs_diff(expected) <= tolerance,
            "duration mismatch: actual={actual:?}, expected={expected:?}, tolerance={tolerance:?}"
        );
    }

    #[test]
    fn rtt_initial_state_and_first_sample() {
        let mut rtt = RttEstimator::new(
            Duration::from_millis(250),
            Duration::from_millis(50),
            Duration::from_secs(1),
        );

        assert_eq!(rtt.srtt, None);
        assert_eq!(rtt.rto(), Duration::from_millis(250));

        rtt.update(Duration::from_millis(100));
        assert_eq!(rtt.srtt, Some(Duration::from_millis(100)));
        assert_eq!(rtt.rto(), Duration::from_millis(200));
    }

    #[test]
    fn rtt_ewma_dampens_spike_and_tracks_sustained_change() {
        let eps = Duration::from_micros(1);

        // 단발 스파이크 억제: 100ms -> 500ms 1회는 140ms까지만 반영
        let mut spike = RttEstimator::new(
            Duration::from_millis(200),
            Duration::from_millis(50),
            Duration::from_secs(1),
        );
        spike.update(Duration::from_millis(100));
        spike.update(Duration::from_millis(500));
        assert_duration_close(spike.srtt.unwrap(), Duration::from_millis(140), eps);
        assert_duration_close(spike.rto(), Duration::from_millis(280), eps);

        // 하강 케이스(sample < prev): 100ms -> 50ms = 95ms (언더플로 없이 감소)
        let mut drop = RttEstimator::new(
            Duration::from_millis(200),
            Duration::from_millis(50),
            Duration::from_secs(1),
        );
        drop.update(Duration::from_millis(100));
        drop.update(Duration::from_millis(50));
        assert_duration_close(drop.srtt.unwrap(), Duration::from_millis(95), eps);
        assert_duration_close(drop.rto(), Duration::from_millis(190), eps);

        // 지속 지연 추종: 100ms에서 200ms를 40회 반복하면 200ms 근처로 수렴
        let mut sustained = RttEstimator::new(
            Duration::from_millis(200),
            Duration::from_millis(50),
            Duration::from_secs(1),
        );
        sustained.update(Duration::from_millis(100));
        for _ in 0..40 {
            sustained.update(Duration::from_millis(200));
        }
        let srtt = sustained.srtt.unwrap();
        assert!(srtt > Duration::from_millis(195) && srtt <= Duration::from_millis(200));
        assert!(
            sustained.rto() > Duration::from_millis(390)
                && sustained.rto() <= Duration::from_millis(400)
        );
    }

    #[test]
    fn rtt_clamps_rto_without_mutating_srtt() {
        let eps = Duration::from_micros(1);

        // 하한 클램프: srtt는 5ms 원본 유지, rto만 min_rto(50ms)로 클램프
        let mut low = RttEstimator::new(
            Duration::from_millis(200),
            Duration::from_millis(50),
            Duration::from_secs(1),
        );
        low.update(Duration::from_millis(5));
        assert_eq!(low.srtt, Some(Duration::from_millis(5)));
        assert_eq!(low.rto(), Duration::from_millis(50));

        // 다음 업데이트가 원본 5ms 기준으로 계산되는지 확인 (0.9 * 5 + 0.1 * 105 = 15ms)
        low.update(Duration::from_millis(105));
        assert_duration_close(low.srtt.unwrap(), Duration::from_millis(15), eps);
        assert_eq!(low.rto(), Duration::from_millis(50));

        // 0ms 샘플도 정상 처리
        let mut zero = RttEstimator::new(
            Duration::from_millis(200),
            Duration::from_millis(50),
            Duration::from_secs(1),
        );
        zero.update(Duration::ZERO);
        assert_eq!(zero.srtt, Some(Duration::ZERO));
        assert_eq!(zero.rto(), Duration::from_millis(50));

        // 상한 클램프: srtt는 800ms 원본 유지, rto만 max_rto(1000ms)로 클램프
        let mut high = RttEstimator::new(
            Duration::from_millis(200),
            Duration::from_millis(50),
            Duration::from_secs(1),
        );
        high.update(Duration::from_millis(800));
        assert_eq!(high.srtt, Some(Duration::from_millis(800)));
        assert_eq!(high.rto(), Duration::from_secs(1));

        // 다음 업데이트가 원본 800ms 기준으로 계산되는지 확인 (0.9 * 800 + 0.1 * 300 = 750ms)
        high.update(Duration::from_millis(300));
        assert_duration_close(high.srtt.unwrap(), Duration::from_millis(750), eps);
        assert_eq!(high.rto(), Duration::from_secs(1));
    }

    #[test]
    #[should_panic]
    fn rtt_new_panics_when_min_exceeds_max() {
        let _ = RttEstimator::new(
            Duration::from_millis(200),
            Duration::from_millis(500),
            Duration::from_millis(100),
        );
    }

    #[test]
    fn send_ack_batches_and_splits_by_packet_budget() {
        let mut sender = send_ack();
        let t0 = Instant::now();

        // 589B + 590B = 1179B == MAX_BATCH_BYTES -> 두 개가 패킷 1개(1200B)에 딱 맞게 배칭,
        // 세 번째 메시지는 예산을 넘겨 두 번째 패킷으로 분할된다.
        let p0 = Bytes::from(vec![1u8; 584]);
        let p1 = Bytes::from(vec![2u8; 585]);
        let p2 = Bytes::from_static(b"overflow");

        let msgs = vec![
            msg(Ordered, 0, p0.clone()),
            msg(Ordered, 1, p1.clone()),
            msg(Ordered, 2, p2.clone()),
        ];
        let packets = send_msgs(&mut sender, msgs, t0, 7, 42, 0b101);
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].len(), MAX_PACKET_SIZE);

        let (h0, m0) = decode_packet(&packets[0]);
        assert_eq!(h0, PacketHeader::new(7, 0, 42, 0b101));
        assert_eq!(m0, vec![msg(Ordered, 0, p0), msg(Ordered, 1, p1)]);

        let (h1, m1) = decode_packet(&packets[1]);
        assert_eq!(h1, PacketHeader::new(7, 1, 42, 0b101));
        assert_eq!(m1, vec![msg(Ordered, 2, p2)]);

        // 패킷마다 실린 메시지를 기억한다.
        assert_eq!(
            sender.sent_packets[&0].msg_ids,
            vec![(Ordered, 0), (Ordered, 1)]
        );
        assert_eq!(sender.sent_packets[&1].msg_ids, vec![(Ordered, 2)]);
    }

    #[test]
    fn send_ack_n_to_m_delayed_ack_and_forget_cleanup() {
        // 공통 상황 구성:
        // - seq 0: [msg 0(10B)] (t0)
        // - seq 1: [msg 1(584B), msg 2(585B)] (t0 + 100ms, 1179B 풀 배칭)
        // - t0 + 300ms에 채널이 [0, 1, 2]를 다시 내놓으면
        //   seq 2: [msg 0, msg 1], seq 3: [msg 2]로 갈라진다.
        let m0 = || msg(Ordered, 0, Bytes::from(vec![0u8; 10]));
        let m1 = || msg(Ordered, 1, Bytes::from(vec![1u8; 584]));
        let m2 = || msg(Ordered, 2, Bytes::from(vec![2u8; 585]));
        let setup = |t0: Instant| {
            let mut sender = send_ack();
            let p0 = send_msgs(&mut sender, vec![m0()], t0, 0, 0, 0);
            assert_eq!(p0.len(), 1);

            let t_mid = t0 + Duration::from_millis(100);
            let p1 = send_msgs(&mut sender, vec![m1(), m2()], t_mid, 0, 0, 0);
            assert_eq!(p1.len(), 1);
            let (h1, sent1) = decode_packet(&p1[0]);
            assert_eq!(h1.seq, 1);
            assert_eq!(msg_ids(&sent1), vec![1, 2]);

            let t_retrans = t0 + Duration::from_millis(300);
            let pr = send_msgs(&mut sender, vec![m0(), m1(), m2()], t_retrans, 0, 0, 0);
            assert_eq!(pr.len(), 2);
            let (h2, sent2) = decode_packet(&pr[0]);
            let (h3, sent3) = decode_packet(&pr[1]);
            assert_eq!(h2.seq, 2);
            assert_eq!(msg_ids(&sent2), vec![0, 1]);
            assert_eq!(h3.seq, 3);
            assert_eq!(msg_ids(&sent3), vec![2]);

            (sender, t_retrans)
        };

        // 분기 A: seq 2가 먼저 ACK되어 msg 0, 1이 완료돼도, seq 1은 미완료 msg 2를 포함하므로
        // forget 후 유지되고 뒤늦은 seq 1 ACK로 msg 2가 완료된다.
        let t0 = Instant::now();
        let (mut sender_a, t_retrans) = setup(t0);
        let mut pending: HashSet<u16> = HashSet::from([0, 1, 2]);
        let t_ack1 = t_retrans + Duration::from_millis(20);
        assert_eq!(
            acked(&mut sender_a, 2, 0, t_ack1),
            vec![(Ordered, 0), (Ordered, 1)]
        );
        pending.remove(&0);
        pending.remove(&1);

        sender_a.forget(|(_, msg_id)| pending.contains(&msg_id));
        assert!(!sender_a.sent_packets.contains_key(&0)); // msg 0 완료로 정리
        assert!(sender_a.sent_packets.contains_key(&1)); // msg 2 미완료로 유지
        assert!(sender_a.sent_packets.contains_key(&3));

        // seq 1에는 이미 완료된 msg 1도 실려 있었다. 함께 돌려주고, 채널의 on_ack이 무시한다.
        let t_ack2 = t_retrans + Duration::from_millis(40);
        assert_eq!(
            acked(&mut sender_a, 1, 0, t_ack2),
            vec![(Ordered, 1), (Ordered, 2)]
        );
        pending.remove(&2);
        sender_a.forget(|(_, msg_id)| pending.contains(&msg_id));
        assert!(sender_a.sent_packets.is_empty());

        // 분기 B: seq 2와 seq 3 ACK로 모든 메시지가 완료되면, 끝내 ACK가 안 온 유실 seq 1도
        // 다음 forget에서 제거된다.
        let (mut sender_b, t_retrans) = setup(t0);
        let t_ack = t_retrans + Duration::from_millis(20);
        assert_eq!(
            acked(&mut sender_b, 2, 0, t_ack),
            vec![(Ordered, 0), (Ordered, 1)]
        );
        assert_eq!(acked(&mut sender_b, 3, 0, t_ack), vec![(Ordered, 2)]);
        assert!(sender_b.sent_packets.contains_key(&1)); // forget 전에는 남아 있음

        sender_b.forget(|_| false);
        assert!(sender_b.sent_packets.is_empty());
    }

    #[test]
    fn send_ack_updates_rtt_only_on_direct_ack() {
        let mut sender = send_ack();
        let t0 = Instant::now();

        // seq 0 (t0), seq 1 (t0 + 40ms) 전송
        let a = vec![msg(Ordered, 0, Bytes::from_static(b"a"))];
        assert_eq!(send_msgs(&mut sender, a, t0, 0, 0, 0).len(), 1);

        let t1 = t0 + Duration::from_millis(40);
        let b = vec![msg(Ordered, 1, Bytes::from_static(b"b"))];
        assert_eq!(send_msgs(&mut sender, b, t1, 0, 0, 0).len(), 1);

        // header.ack = 2(미등록)이고 ack_bits로만 seq 0이 확인된 경우:
        // msg 0은 완료되지만 RTT는 갱신되지 않는다.
        let acked_keys = acked(&mut sender, 2, 1 << 1, t0 + Duration::from_millis(100));
        assert_eq!(acked_keys, vec![(Ordered, 0)]);
        assert_eq!(sender.rtt.srtt, None);
        assert_eq!(sender.rto(), Duration::from_millis(200));

        // seq 2 (t0 + 100ms) 추가 전송 후, seq 1은 ack_bits로 / seq 2는 header.ack로 동시 확인
        let t2 = t0 + Duration::from_millis(100);
        let c = vec![msg(Ordered, 2, Bytes::from_static(b"c"))];
        assert_eq!(send_msgs(&mut sender, c, t2, 0, 0, 0).len(), 1);

        // t0 + 150ms: seq 1 경과 110ms(ack_bits, 무시), seq 2 경과 50ms(직접 ack, 반영)
        let acked_keys = acked(&mut sender, 2, 1 << 0, t0 + Duration::from_millis(150));
        assert_eq!(acked_keys, vec![(Ordered, 1), (Ordered, 2)]);
        assert_eq!(sender.rtt.srtt, Some(Duration::from_millis(50)));
        assert_eq!(sender.rto(), Duration::from_millis(100));
    }

    #[test]
    fn send_ack_ack_only_packet_consumes_seq_without_tracking() {
        let mut sender = send_ack();

        // build_ack_only는 seq를 소비하지만 sent_packets에는 등록하지 않는다.
        let ack_pkt = sender.build_ack_only(7, 99, 0xDEAD_BEEF, &mut BytesMut::new());
        assert_eq!(ack_pkt.len(), CRC_LEN + PACKET_HEADER_LEN);
        let (ack_hdr, ack_msgs) = decode_packet(&ack_pkt);
        assert_eq!(ack_hdr, PacketHeader::new(7, 0, 99, 0xDEAD_BEEF));
        assert!(ack_msgs.is_empty());
        assert!(sender.sent_packets.is_empty());
        assert_eq!(sender.next_seq, 1);
    }
}
