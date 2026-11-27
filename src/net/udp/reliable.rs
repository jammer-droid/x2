use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Error, ErrorKind};
use std::time::{Duration, Instant};

use bytes::{Buf, BufMut, Bytes, BytesMut};
use tokio::io;

use super::MAX_PACKET_SIZE;
use crate::net::Delivery;

/*
 * 데이터: [type=0: u8][seq: u16][ack: u16][ack_bits: u32]  // 9 bytes
 *         [delivery: u8][msg_id: u16][len: u16][payload]   // 5 bytes + @, 반복
 * 제어:   [type=1 connect | 2 accept | 3 disconnect: u8][conn_id: u32]  // 5 bytes
 */

const DATA: u8 = 0;
const CONNECT: u8 = 1;
const ACCEPT: u8 = 2;
const DISCONNECT: u8 = 3;

pub const PACKET_HEADER_LEN: usize = 9;
pub const MSG_HEADER_LEN: usize = 5; // delivery: u8 + msg_id: u16 + len: u16
const CONTROL_LEN: usize = 5;
const MAX_BATCH_BYTES: usize = MAX_PACKET_SIZE - PACKET_HEADER_LEN;

/*
 * 미수신 상태 규약
 * - 상대에게 패킷을 한 번도 받기 전에는
 *      - ack = u16::MAX, ack_bits = 0 을 사용한다.
 */
#[derive(Debug, PartialEq, Eq)]
pub struct PacketHeader {
    pub seq: u16,
    pub ack: u16,
    pub ack_bits: u32,
}

impl PacketHeader {
    pub fn new(seq: u16, ack: u16, ack_bits: u32) -> Self {
        Self { seq, ack, ack_bits }
    }
}

/// 연결을 맺고 끊는 패킷. conn_id는 connect를 보낸 쪽이 정하고, 같은 연결의 제어 패킷은 모두 같은 값을 싣는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Connect,
    Accept,
    Disconnect,
}

impl Control {
    pub fn encode(self, conn_id: u32) -> Bytes {
        let mut buf = BytesMut::with_capacity(CONTROL_LEN);
        buf.put_u8(match self {
            Control::Connect => CONNECT,
            Control::Accept => ACCEPT,
            Control::Disconnect => DISCONNECT,
        });
        buf.put_u32(conn_id);
        buf.freeze()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Packet {
    Data(PacketHeader, Vec<Msg>),
    Control(Control, u32),
}

impl Packet {
    pub fn decode(mut buf: &[u8]) -> io::Result<Packet> {
        if buf.is_empty() {
            return Err(Error::new(ErrorKind::InvalidData, "empty packet"));
        }
        let control = match buf.get_u8() {
            DATA => {
                if buf.len() < PACKET_HEADER_LEN - 1 {
                    return Err(Error::new(ErrorKind::InvalidData, "packet too short"));
                }
                let header = PacketHeader {
                    seq: buf.get_u16(),
                    ack: buf.get_u16(),
                    ack_bits: buf.get_u32(),
                };
                return Ok(Packet::Data(header, Msg::decode_message(buf)?));
            }
            CONNECT => Control::Connect,
            ACCEPT => Control::Accept,
            DISCONNECT => Control::Disconnect,
            _ => return Err(Error::new(ErrorKind::InvalidData, "unknown packet type")),
        };
        if buf.len() != CONTROL_LEN - 1 {
            return Err(Error::new(ErrorKind::InvalidData, "bad control packet length"));
        }
        Ok(Packet::Control(control, buf.get_u32()))
    }
}

pub fn seq_gt(a: u16, b: u16) -> bool {
    (a.wrapping_sub(b) as i16) > 0
}

struct RecvAck {
    latest: u16,
    bits: u32,
}

impl RecvAck {
    fn new(seq: u16) -> Self {
        Self {
            latest: seq,
            bits: 0,
        }
    }

    fn on_recv(&mut self, seq: u16) {
        if seq_gt(seq, self.latest) {
            let delta = seq.wrapping_sub(self.latest) as u32;
            let shifted = self.bits.checked_shl(delta).unwrap_or(0);
            let prev_latest = 1u32.checked_shl(delta - 1).unwrap_or(0);
            self.bits = shifted | prev_latest;
            self.latest = seq;
        } else if seq_gt(self.latest, seq) {
            let delta = self.latest.wrapping_sub(seq) as u32;
            if delta <= 32 {
                self.bits |= 1u32 << (delta - 1);
            }
        }
        // 차이 0(중복)과 32768(정반대 경계)은 무시한다.
    }
}

pub struct RecvAckState(Option<RecvAck>);

impl RecvAckState {
    pub fn new() -> Self {
        Self(None)
    }

    pub fn on_recv(&mut self, seq: u16) {
        match &mut self.0 {
            Some(ack) => ack.on_recv(seq),
            None => self.0 = Some(RecvAck::new(seq)),
        }
    }

    pub fn to_header_ack(&self) -> (u16, u32) {
        match &self.0 {
            Some(ack) => (ack.latest, ack.bits),
            None => (u16::MAX, 0),
        }
    }
}

fn encode_delivery(delivery: Delivery) -> u8 {
    match delivery {
        Delivery::ReliableOrdered => 0,
        Delivery::ReliableUnordered => 1,
        Delivery::Unreliable => 2,
    }
}

fn decode_delivery(byte: u8) -> io::Result<Delivery> {
    match byte {
        0 => Ok(Delivery::ReliableOrdered),
        1 => Ok(Delivery::ReliableUnordered),
        2 => Ok(Delivery::Unreliable),
        _ => Err(Error::new(ErrorKind::InvalidData, "unknown delivery")),
    }
}

// [delivery: u8][msg_id: u16][len: u16][payload]
// Unreliable 메시지는 msg_id를 쓰지 않고 0으로 보낸다.
#[derive(Debug, PartialEq, Eq)]
pub struct Msg {
    pub delivery: Delivery,
    pub msg_id: u16,
    pub payload: Bytes,
}

impl Msg {
    pub fn encode_packet(
        header: &PacketHeader,
        msgs: &[Msg],
        dst: &mut BytesMut,
    ) -> io::Result<()> {
        let mut total_len: usize = PACKET_HEADER_LEN;

        total_len += msgs
            .iter()
            .map(|msg| MSG_HEADER_LEN + msg.payload.len())
            .sum::<usize>();

        if total_len > MAX_PACKET_SIZE {
            return Err(Error::new(ErrorKind::InvalidInput, "packet too large"));
        }

        dst.reserve(total_len);

        // assemble packet header
        dst.put_u8(DATA);
        dst.put_u16(header.seq);
        dst.put_u16(header.ack);
        dst.put_u32(header.ack_bits);

        // assemble msgs
        for msg in msgs {
            dst.put_u8(encode_delivery(msg.delivery));
            dst.put_u16(msg.msg_id);
            dst.put_u16(msg.payload.len() as u16);
            dst.extend_from_slice(&msg.payload);
        }

        Ok(())
    }

    /// buf: 9바이트 패킷 헤더를 제외한 나머지 메시지 전용 바이트
    pub fn decode_message(mut buf: &[u8]) -> io::Result<Vec<Msg>> {
        let mut msgs: Vec<Msg> = Vec::new();

        while !buf.is_empty() {
            // 미완성 헤더
            if buf.len() < MSG_HEADER_LEN {
                return Err(Error::new(ErrorKind::InvalidData, "incomplete header"));
            }
            let delivery = decode_delivery(buf.get_u8())?;
            let msg_id = buf.get_u16();
            let msg_len = buf.get_u16() as usize;

            if buf.len() < msg_len {
                return Err(Error::new(ErrorKind::InvalidData, "incomplete payload"));
            }

            let payload = Bytes::copy_from_slice(&buf[..msg_len]);
            buf.advance(msg_len);
            msgs.push(Msg {
                delivery,
                msg_id,
                payload,
            });
        }

        Ok(msgs)
    }
}

struct RttEstimator {
    srtt: Option<Duration>,
    initial_rto: Duration,
    min_rto: Duration,
    max_rto: Duration,
}

impl RttEstimator {
    fn new(initial_rto: Duration, min_rto: Duration, max_rto: Duration) -> Self {
        assert!(min_rto <= max_rto);
        Self {
            srtt: None,
            initial_rto,
            min_rto,
            max_rto,
        }
    }

    fn rto(&self) -> Duration {
        match self.srtt {
            Some(s) => s.saturating_mul(2).clamp(self.min_rto, self.max_rto),
            None => self.initial_rto,
        }
    }

    fn update(&mut self, sample: Duration) {
        self.srtt = Some(match self.srtt {
            None => sample,
            Some(prev) => prev.mul_f64(0.9) + sample.mul_f64(0.1),
        })
    }
}

pub struct ReliableConfig {
    pub initial_rto: Duration,
    pub min_rto: Duration,
    pub max_rto: Duration,
    pub max_retries: u32,
}

#[derive(Debug, PartialEq, Eq)]
pub struct MaxRetriesExceeded;

/// msg_id는 종류마다 따로 세므로 신뢰 메시지는 (종류, msg_id)로 구분한다.
type MsgKey = (Delivery, u16);

struct PendingMsg {
    payload: Bytes,
    last_sent_at: Option<Instant>, // None: 미전송, Some: 마지막 전송 시간
    retries: u32,
}

struct SentPacket {
    sent_at: Instant,
    msg_ids: Vec<MsgKey>,
}

/*
 * 1. 배칭 송신
 * 2. 동적 RTO 재전송
 * 3. N : M ACK 패킷 정리
 * 4. RTT 샘플링
 * 5. 최대 재시도 실패 판정
 *
 * 세 종류 모두 같은 seq 공간에서 패킷 번호를 받는다.
 * pending_msgs: 신뢰 메시지의 전송 대기열 + 아직 상대의 ACK를 받지 못한 미완료 메시지 저장소
 * unreliable: 다음 poll_packets에서 한 번만 보내고 잊는 메시지
 */
pub struct ReliableSender {
    next_seq: u16,
    next_ordered_id: u16,
    next_unordered_id: u16,
    pending_msgs: HashMap<MsgKey, PendingMsg>,
    pending_order: VecDeque<MsgKey>,
    unreliable: Vec<Bytes>,
    sent_packets: HashMap<u16, SentPacket>,
    rtt: RttEstimator,
    max_retries: u32,
}

impl ReliableSender {
    pub fn new(config: &ReliableConfig) -> Self {
        Self {
            next_seq: 0,
            next_ordered_id: 0,
            next_unordered_id: 0,
            pending_msgs: HashMap::new(),
            pending_order: VecDeque::new(),
            unreliable: Vec::new(),
            sent_packets: HashMap::new(),
            rtt: RttEstimator::new(config.initial_rto, config.min_rto, config.max_rto),
            max_retries: config.max_retries,
        }
    }

    /// 받는 쪽이 종류마다 빈틈없이 이어지는 msg_id를 기다리므로 카운터를 따로 쓴다.
    pub fn enqueue(&mut self, delivery: Delivery, payload: Bytes) {
        let next_id = match delivery {
            Delivery::ReliableOrdered => &mut self.next_ordered_id,
            Delivery::ReliableUnordered => &mut self.next_unordered_id,
            Delivery::Unreliable => {
                self.unreliable.push(payload);
                return;
            }
        };
        let key = (delivery, *next_id);
        *next_id = next_id.wrapping_add(1);

        self.pending_msgs.insert(
            key,
            PendingMsg {
                payload,
                last_sent_at: None,
                retries: 0,
            },
        );
        self.pending_order.push_back(key);
    }

    fn remove_sent_msg(&mut self, packet: SentPacket, removed_msg_id: &mut Vec<MsgKey>) {
        for key in packet.msg_ids {
            if self.pending_msgs.remove(&key).is_some() {
                removed_msg_id.push(key);
            }
        }
    }

    pub fn on_ack(&mut self, ack: u16, ack_bits: u32, now: Instant) -> Vec<MsgKey> {
        let mut removed_msg_id: Vec<MsgKey> = Vec::new();

        for i in (0..32).rev() {
            // 과거 32개 패킷 수신 확인
            if (ack_bits >> i) & 1 == 0 {
                continue;
            }

            // 과거에 보냈을 때의 seq
            let seq = ack.wrapping_sub(i + 1);
            let Some(pkt) = self.sent_packets.remove(&seq) else {
                continue;
            };
            self.remove_sent_msg(pkt, &mut removed_msg_id);
        }

        if let Some(pkt) = self.sent_packets.remove(&ack) {
            self.rtt.update(now.saturating_duration_since(pkt.sent_at));
            self.remove_sent_msg(pkt, &mut removed_msg_id);
        }

        removed_msg_id
    }

    fn flush_batch(
        &mut self,
        batch: &mut Vec<Msg>,
        now: Instant,
        ack: u16,
        ack_bits: u32,
        out: &mut Vec<Bytes>,
    ) {
        if batch.is_empty() {
            return;
        }

        let seq = self.next_seq;
        self.next_seq = seq.wrapping_add(1);

        let header = PacketHeader::new(seq, ack, ack_bits);
        let mut buf = BytesMut::new();
        Msg::encode_packet(&header, batch, &mut buf).expect("batch size fits with MAX_PACKET_SIZE");
        out.push(buf.freeze());

        let mut msg_ids: Vec<MsgKey> = Vec::with_capacity(batch.len());
        for msg in batch.drain(..) {
            if msg.delivery == Delivery::Unreliable {
                continue;
            }
            let key = (msg.delivery, msg.msg_id);
            if let Some(pending) = self.pending_msgs.get_mut(&key) {
                if pending.last_sent_at.is_some() {
                    pending.retries += 1;
                }
                pending.last_sent_at = Some(now);
            }
            msg_ids.push(key);
        }

        // seq to [msg_id1, msg_id2 ...]
        self.sent_packets.insert(
            seq,
            SentPacket {
                sent_at: now,
                msg_ids,
            },
        );
    }

    pub fn poll_packets(
        &mut self,
        now: Instant,
        ack: u16,
        ack_bits: u32,
    ) -> Result<Vec<Bytes>, MaxRetriesExceeded> {
        let rto = self.rtt.rto();
        let order_len = self.pending_order.len();
        let mut to_send: Vec<Msg> = Vec::new();

        // 전송 대상 선별
        for _ in 0..order_len {
            let Some(key) = self.pending_order.pop_front() else {
                break;
            };

            // on_ack에서 상대방 수신 확인한 경우에는 전송 후보에서 제외
            let Some(pending) = self.pending_msgs.get(&key) else {
                continue;
            };

            self.pending_order.push_back(key);

            match pending.last_sent_at {
                None => {}
                Some(t) if now.saturating_duration_since(t) >= rto => {
                    if pending.retries >= self.max_retries {
                        return Err(MaxRetriesExceeded);
                    }
                }
                Some(_) => continue,
            }

            to_send.push(Msg {
                delivery: key.0,
                msg_id: key.1,
                payload: pending.payload.clone(),
            });
        }

        for payload in self.unreliable.drain(..) {
            to_send.push(Msg {
                delivery: Delivery::Unreliable,
                msg_id: 0,
                payload,
            });
        }

        // assemble batch
        let mut packets: Vec<Bytes> = Vec::new();
        let mut current_batch: Vec<Msg> = Vec::new();
        let mut batch_bytes: usize = 0;

        for msg in to_send {
            let entry_len = MSG_HEADER_LEN + msg.payload.len();
            if !current_batch.is_empty() && batch_bytes + entry_len > MAX_BATCH_BYTES {
                self.flush_batch(&mut current_batch, now, ack, ack_bits, &mut packets);
                batch_bytes = 0;
            }

            batch_bytes += entry_len;
            current_batch.push(msg);
        }
        self.flush_batch(&mut current_batch, now, ack, ack_bits, &mut packets);

        // 모두 전송한 패킷 정리
        self.sent_packets.retain(|_, sent| {
            sent.msg_ids
                .iter()
                .any(|key| self.pending_msgs.contains_key(key))
        });

        Ok(packets)
    }

    // 보낼 메시지는 없고, ack만 송신할 때
    // msg 송신이 없기 때문에 pending_msgs, sent_packets에는 등록하지 않는다.
    pub fn build_ack_only(&mut self, ack: u16, ack_bits: u32) -> Bytes {
        let seq = self.next_seq;
        self.next_seq = seq.wrapping_add(1);

        let header = PacketHeader::new(seq, ack, ack_bits);
        let mut buf = BytesMut::new();
        Msg::encode_packet(&header, &[], &mut buf).unwrap();

        buf.freeze()
    }
}

/// ReliableUnordered 수신: 처음 받은 msg_id만 통과시킨다.
#[derive(Default)]
pub struct MsgDeduplicator {
    next_base: u16,
    received: HashSet<u16>,
}

impl MsgDeduplicator {
    pub fn accept(&mut self, msg_id: u16) -> bool {
        if msg_id == self.next_base {
            self.next_base = self.next_base.wrapping_add(1);
            while self.received.remove(&self.next_base) {
                self.next_base = self.next_base.wrapping_add(1);
            }
            true
        }
        // over watermark: future msg
        // received에 이미 있는 id -> 중복으로 insert fail -> false
        // received에 없는 id -> insert success -> true
        else if seq_gt(msg_id, self.next_base) {
            self.received.insert(msg_id)
        }
        // under watermark: 이미 next_base에 반영됨(중복)
        // or ambiguous
        else {
            false
        }
    }
}

/// ReliableOrdered 수신: msg_id 순서대로 이어지는 payload만 내보내고, 앞선 번호가 빠졌으면 기다린다.
#[derive(Default)]
pub struct OrderedRecvBuffer {
    next_expected: u16,
    buffered: HashMap<u16, Bytes>,
}

impl OrderedRecvBuffer {
    pub fn push(&mut self, msg_id: u16, payload: Bytes) -> Vec<Bytes> {
        let mut ordered: Vec<Bytes> = Vec::new();
        if msg_id == self.next_expected {
            ordered.push(payload);
            self.next_expected = self.next_expected.wrapping_add(1);

            while let Some(received_bytes) = self.buffered.remove(&self.next_expected) {
                ordered.push(received_bytes);
                self.next_expected = self.next_expected.wrapping_add(1);
            }
        }
        // 미래의 msg_id
        else if seq_gt(msg_id, self.next_expected) {
            self.buffered.entry(msg_id).or_insert(payload);
        }

        ordered
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::Delivery::{ReliableOrdered, ReliableUnordered, Unreliable};
    use crate::net::MAX_MESSAGE_LEN;

    fn msg(delivery: Delivery, msg_id: u16, payload: Bytes) -> Msg {
        Msg {
            delivery,
            msg_id,
            payload,
        }
    }

    #[test]
    fn data_packet_decode_rejects_short_header() {
        for short in [&[][..], &[DATA][..], &[0u8; PACKET_HEADER_LEN - 1][..]] {
            let err = Packet::decode(short).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidData);
        }
    }

    #[test]
    fn control_packet_round_trip() {
        for control in [Control::Connect, Control::Accept, Control::Disconnect] {
            let buf = control.encode(0xdead_beef);
            assert_eq!(buf.len(), CONTROL_LEN);
            assert_eq!(
                Packet::decode(&buf).unwrap(),
                Packet::Control(control, 0xdead_beef)
            );
        }
    }

    #[test]
    fn packet_decode_rejects_unknown_type_and_bad_control_length() {
        // 텍스트 datagram은 첫 바이트가 알 수 없는 type이 된다.
        let err = Packet::decode(b"raw text").unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);

        for bad in [&[CONNECT, 0, 0, 0][..], &[ACCEPT, 0, 0, 0, 0, 0][..]] {
            let err = Packet::decode(bad).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidData);
        }
    }

    #[test]
    fn seq_gt_handles_order_wraparound_and_boundaries() {
        assert!(seq_gt(1, 0));
        assert!(!seq_gt(0, 1));
        assert!(!seq_gt(42, 42));

        // 65535 -> 0 wrap-around
        assert!(seq_gt(0, 65535));
        assert!(!seq_gt(65535, 0));
        assert!(seq_gt(10, 65530));
        assert!(!seq_gt(65530, 10));

        // 반원 경계: 32767은 미래, 32768은 양방향 모두 false
        assert!(seq_gt(32767, 0));
        assert!(!seq_gt(0, 32767));
        assert!(!seq_gt(32768, 0));
        assert!(!seq_gt(0, 32768));
        assert!(!seq_gt(32762, 65530));
        assert!(!seq_gt(65530, 32762));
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

    #[test]
    fn encode_and_decode_ack_only_packet() {
        let header = PacketHeader::new(125, 125, 8);
        let mut buf = BytesMut::new();

        Msg::encode_packet(&header, &[], &mut buf).unwrap();
        assert_eq!(buf.len(), PACKET_HEADER_LEN);
        assert_eq!(decode_packet(&buf), (header, vec![]));
    }

    #[test]
    fn encode_and_decode_batched_messages_round_trip() {
        let header = PacketHeader::new(0x0102, 0x0304, 0x0506_0708);
        let msgs = vec![
            msg(ReliableOrdered, 0x0001, Bytes::from_static(b"hello")),
            msg(ReliableUnordered, 0x0002, Bytes::new()), // 빈 payload 메시지
            msg(Unreliable, 0, Bytes::from_static(b"world!")),
        ];
        let mut buf = BytesMut::new();

        Msg::encode_packet(&header, &msgs, &mut buf).unwrap();

        #[rustfmt::skip]
        let expected_wire: &[u8] = &[
            // type=0, PacketHeader: seq=0x0102, ack=0x0304, ack_bits=0x05060708
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08,
            // msg 1: ReliableOrdered, id=0x0001, len=5, "hello"
            0x00, 0x00, 0x01, 0x00, 0x05, b'h', b'e', b'l', b'l', b'o',
            // msg 2: ReliableUnordered, id=0x0002, len=0, ""
            0x01, 0x00, 0x02, 0x00, 0x00,
            // msg 3: Unreliable, id=0, len=6, "world!"
            0x02, 0x00, 0x00, 0x00, 0x06, b'w', b'o', b'r', b'l', b'd', b'!',
        ];
        assert_eq!(&buf[..], expected_wire);

        assert_eq!(decode_packet(&buf), (header, msgs));
    }

    #[test]
    fn encode_packet_size_boundary_and_overflow() {
        let header = PacketHeader::new(1, 0, 0);

        // MAX_MESSAGE_LEN 메시지 하나가 패킷 한 개(1200B)를 꽉 채운다.
        let max_msg = vec![msg(
            ReliableOrdered,
            10,
            Bytes::from(vec![0xaa; MAX_MESSAGE_LEN]),
        )];
        let mut buf = BytesMut::new();
        Msg::encode_packet(&header, &max_msg, &mut buf).unwrap();
        assert_eq!(buf.len(), MAX_PACKET_SIZE);
        assert_eq!(decode_packet(&buf), (PacketHeader::new(1, 0, 0), max_msg));

        // 단일 메시지 최대 크기 + 1 -> InvalidInput, dst 미변경
        let over_single = vec![msg(
            ReliableOrdered,
            11,
            Bytes::from(vec![0xbb; MAX_MESSAGE_LEN + 1]),
        )];
        let mut untouched = BytesMut::new();
        let err = Msg::encode_packet(&header, &over_single, &mut untouched).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(untouched.is_empty());

        // 다중 메시지 합산이 정확히 MAX_PACKET_SIZE(9 + (5 + 590) + (5 + 591) = 1200)이면 성공
        let exact_batch = vec![
            msg(ReliableOrdered, 1, Bytes::from(vec![0x11; 590])),
            msg(ReliableOrdered, 2, Bytes::from(vec![0x22; 591])),
        ];
        let mut exact_buf = BytesMut::new();
        Msg::encode_packet(&header, &exact_batch, &mut exact_buf).unwrap();
        assert_eq!(exact_buf.len(), MAX_PACKET_SIZE);

        // 개별 메시지는 한도 이하이지만 합산이 MAX_PACKET_SIZE를 1바이트 초과하면 실패, dst 미변경
        let over_batch = vec![
            msg(ReliableOrdered, 1, Bytes::from(vec![0x11; 591])),
            msg(ReliableOrdered, 2, Bytes::from(vec![0x22; 591])),
        ];
        let mut untouched_batch = BytesMut::from(&b"keep"[..]);
        let err = Msg::encode_packet(&header, &over_batch, &mut untouched_batch).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert_eq!(&untouched_batch[..], b"keep");
    }

    #[test]
    fn decode_message_rejects_truncated_header() {
        // 남은 바이트가 1..MSG_HEADER_LEN인 경우
        for len in 1..MSG_HEADER_LEN {
            let buf = vec![0u8; len];
            let err = Msg::decode_message(&buf).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidData);
        }

        // 정상 메시지 뒤에 잘린 헤더가 붙은 경우
        let trailing_truncated: &[u8] = &[
            0x00, 0x00, 0x01, 0x00, 0x02, b'o', b'k', // 정상 메시지 1개
            0x00, 0x00, 0x02, // 3바이트만 남은 잘린 헤더
        ];
        let err = Msg::decode_message(trailing_truncated).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn decode_message_rejects_truncated_payload() {
        // len = 5인데 payload가 0바이트 또는 3바이트만 남은 경우
        let missing_all: &[u8] = &[0x00, 0x00, 0x01, 0x00, 0x05];
        let err = Msg::decode_message(missing_all).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);

        let partial_payload: &[u8] = &[0x00, 0x00, 0x01, 0x00, 0x05, b'h', b'e', b'l'];
        let err = Msg::decode_message(partial_payload).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);

        // 첫 메시지는 정상이지만 두 번째 메시지의 payload가 잘린 경우
        let second_truncated: &[u8] = &[
            0x00, 0x00, 0x01, 0x00, 0x02, b'h', b'i', // 정상 메시지
            0x00, 0x00, 0x02, 0x00, 0x04, b'a', b'b', // 2바이트 부족
        ];
        let err = Msg::decode_message(second_truncated).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn decode_message_rejects_unknown_delivery() {
        let unknown: &[u8] = &[0x03, 0x00, 0x01, 0x00, 0x00];
        let err = Msg::decode_message(unknown).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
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

    const TEST_CONFIG: ReliableConfig = ReliableConfig {
        initial_rto: Duration::from_millis(200),
        min_rto: Duration::from_millis(50),
        max_rto: Duration::from_secs(1),
        max_retries: 3,
    };

    fn decode_packet(pkt: &[u8]) -> (PacketHeader, Vec<Msg>) {
        match Packet::decode(pkt).unwrap() {
            Packet::Data(header, msgs) => (header, msgs),
            other => panic!("expected data packet, got {other:?}"),
        }
    }

    fn msg_ids(msgs: &[Msg]) -> Vec<u16> {
        msgs.iter().map(|m| m.msg_id).collect()
    }

    #[test]
    fn reliable_sender_batches_and_splits_by_packet_budget() {
        let mut sender = ReliableSender::new(&TEST_CONFIG);
        let t0 = Instant::now();

        // 595B + 596B = 1191B == MAX_BATCH_BYTES -> 두 개가 패킷 1개(1200B)에 딱 맞게 배칭,
        // 세 번째 메시지는 예산을 넘겨 두 번째 패킷으로 분할된다.
        let p0 = Bytes::from(vec![1u8; 590]);
        let p1 = Bytes::from(vec![2u8; 591]);
        let p2 = Bytes::from_static(b"overflow");

        sender.enqueue(ReliableOrdered, p0.clone());
        sender.enqueue(ReliableOrdered, p1.clone());
        sender.enqueue(ReliableOrdered, p2.clone());
        assert_eq!(sender.pending_msgs.len(), 3);

        let packets = sender.poll_packets(t0, 42, 0b101).unwrap();
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].len(), MAX_PACKET_SIZE);

        let (h0, m0) = decode_packet(&packets[0]);
        assert_eq!(h0, PacketHeader::new(0, 42, 0b101));
        assert_eq!(
            m0,
            vec![msg(ReliableOrdered, 0, p0), msg(ReliableOrdered, 1, p1)]
        );

        let (h1, m1) = decode_packet(&packets[1]);
        assert_eq!(h1, PacketHeader::new(1, 42, 0b101));
        assert_eq!(m1, vec![msg(ReliableOrdered, 2, p2)]);

        // ACK 전에는 pending_msgs가 그대로 유지된다.
        assert_eq!(sender.pending_msgs.len(), 3);
    }

    #[test]
    fn reliable_sender_retransmits_after_rto_with_new_seq_and_latest_ack() {
        let mut sender = ReliableSender::new(&TEST_CONFIG);
        let t0 = Instant::now();

        sender.enqueue(ReliableOrdered, Bytes::from_static(b"hello"));

        // 최초 전송: seq 0, retries 0
        let packets = sender.poll_packets(t0, 10, 0b1).unwrap();
        assert_eq!(packets.len(), 1);
        let (h0, m0) = decode_packet(&packets[0]);
        assert_eq!(h0, PacketHeader::new(0, 10, 0b1));
        assert_eq!(
            m0,
            vec![msg(ReliableOrdered, 0, Bytes::from_static(b"hello"))]
        );
        assert_eq!(sender.pending_msgs[&(ReliableOrdered, 0)].retries, 0);

        // RTO(200ms) 미만 경과 시 재전송하지 않고 seq도 소비하지 않는다.
        let before_rto = sender
            .poll_packets(t0 + Duration::from_millis(199), 12, 0b11)
            .unwrap();
        assert!(before_rto.is_empty());
        assert_eq!(sender.next_seq, 1);

        // RTO 이상 경과 시 새 seq(1)와 최신 (ack, ack_bits)로 재전송
        let t1 = t0 + Duration::from_millis(200);
        let retrans = sender.poll_packets(t1, 15, 0b110).unwrap();
        assert_eq!(retrans.len(), 1);
        let (h1, m1) = decode_packet(&retrans[0]);
        assert_eq!(h1, PacketHeader::new(1, 15, 0b110));
        assert_eq!(m1, m0);
        assert_eq!(sender.pending_msgs[&(ReliableOrdered, 0)].retries, 1);

        // 재전송 직후에는 다시 rto 미만 동안 재전송하지 않는다.
        assert!(
            sender
                .poll_packets(t1 + Duration::from_millis(199), 15, 0b110)
                .unwrap()
                .is_empty()
        );

        // ACK 수신 시 완료 처리 및 다음 poll에서 sent_packets / pending_order 정리
        assert_eq!(
            sender.on_ack(1, 0, t1 + Duration::from_millis(50)),
            vec![(ReliableOrdered, 0)]
        );
        assert!(sender.pending_msgs.is_empty());
        assert!(
            sender
                .poll_packets(t1 + Duration::from_millis(50), 15, 0b110)
                .unwrap()
                .is_empty()
        );
        assert!(sender.sent_packets.is_empty());
        assert!(sender.pending_order.is_empty());
    }

    #[test]
    fn reliable_sender_n_to_m_delayed_ack_and_retain_cleanup() {
        // 공통 상황 구성:
        // - seq 0: [msg 0(10B)] (t0)
        // - seq 1: [msg 1(590B), msg 2(591B)] (t0 + 100ms, 1191B 풀 배칭)
        // - t0 + 300ms 재전송 시 pending_order [0, 1, 2] 순으로 배칭되어
        //   seq 2: [msg 0, msg 1], seq 3: [msg 2]로 갈라진다.
        let setup = |t0: Instant| {
            let mut sender = ReliableSender::new(&TEST_CONFIG);
            sender.enqueue(ReliableOrdered, Bytes::from(vec![0u8; 10]));
            let p0 = sender.poll_packets(t0, 0, 0).unwrap();
            assert_eq!(p0.len(), 1);

            let t_mid = t0 + Duration::from_millis(100);
            sender.enqueue(ReliableOrdered, Bytes::from(vec![1u8; 590]));
            sender.enqueue(ReliableOrdered, Bytes::from(vec![2u8; 591]));
            let p1 = sender.poll_packets(t_mid, 0, 0).unwrap();
            assert_eq!(p1.len(), 1);
            let (h1, m1) = decode_packet(&p1[0]);
            assert_eq!(h1.seq, 1);
            assert_eq!(msg_ids(&m1), vec![1, 2]);

            let t_retrans = t0 + Duration::from_millis(300);
            let pr = sender.poll_packets(t_retrans, 0, 0).unwrap();
            assert_eq!(pr.len(), 2);
            let (h2, m2) = decode_packet(&pr[0]);
            let (h3, m3) = decode_packet(&pr[1]);
            assert_eq!(h2.seq, 2);
            assert_eq!(msg_ids(&m2), vec![0, 1]);
            assert_eq!(h3.seq, 3);
            assert_eq!(msg_ids(&m3), vec![2]);

            (sender, t_retrans)
        };

        // 분기 A: seq 2가 먼저 ACK되어 msg 0, 1이 완료돼도, seq 1은 미완료 msg 2를 포함하므로
        // retain 후 유지되고 뒤늦은 seq 1 ACK로 msg 2만 중복 없이 완료된다.
        let t0 = Instant::now();
        let (mut sender_a, t_retrans) = setup(t0);
        let t_ack1 = t_retrans + Duration::from_millis(20);
        assert_eq!(
            sender_a.on_ack(2, 0, t_ack1),
            vec![(ReliableOrdered, 0), (ReliableOrdered, 1)]
        );
        assert_eq!(sender_a.pending_msgs.len(), 1);

        assert!(sender_a.poll_packets(t_ack1, 0, 0).unwrap().is_empty());
        assert!(!sender_a.sent_packets.contains_key(&0)); // msg 0 완료로 retain 정리
        assert!(sender_a.sent_packets.contains_key(&1)); // msg 2 미완료로 유지
        assert!(sender_a.sent_packets.contains_key(&3));

        let t_ack2 = t_retrans + Duration::from_millis(40);
        assert_eq!(sender_a.on_ack(1, 0, t_ack2), vec![(ReliableOrdered, 2)]);
        assert!(sender_a.pending_msgs.is_empty());
        assert!(sender_a.poll_packets(t_ack2, 0, 0).unwrap().is_empty());
        assert!(sender_a.sent_packets.is_empty());

        // 분기 B: seq 2와 seq 3 ACK로 모든 메시지가 완료되면, 끝내 ACK가 안 온 유실 seq 1도
        // 다음 poll_packets의 retain에서 자동 제거된다.
        let (mut sender_b, t_retrans) = setup(t0);
        let t_ack = t_retrans + Duration::from_millis(20);
        assert_eq!(
            sender_b.on_ack(2, 0, t_ack),
            vec![(ReliableOrdered, 0), (ReliableOrdered, 1)]
        );
        assert_eq!(sender_b.on_ack(3, 0, t_ack), vec![(ReliableOrdered, 2)]);
        assert!(sender_b.pending_msgs.is_empty());
        assert!(sender_b.sent_packets.contains_key(&1)); // retain 전에는 남아 있음

        assert!(sender_b.poll_packets(t_ack, 0, 0).unwrap().is_empty());
        assert!(sender_b.sent_packets.is_empty());
    }

    #[test]
    fn reliable_sender_updates_rtt_only_on_direct_ack() {
        let mut sender = ReliableSender::new(&TEST_CONFIG);
        let t0 = Instant::now();

        // seq 0 (t0), seq 1 (t0 + 40ms) 전송
        sender.enqueue(ReliableOrdered, Bytes::from_static(b"a"));
        assert_eq!(sender.poll_packets(t0, 0, 0).unwrap().len(), 1);

        let t1 = t0 + Duration::from_millis(40);
        sender.enqueue(ReliableOrdered, Bytes::from_static(b"b"));
        assert_eq!(sender.poll_packets(t1, 0, 0).unwrap().len(), 1);

        // header.ack = 2(미등록)이고 ack_bits로만 seq 0이 확인된 경우:
        // msg 0은 완료되지만 RTT는 갱신되지 않는다.
        let acked = sender.on_ack(2, 1 << 1, t0 + Duration::from_millis(100));
        assert_eq!(acked, vec![(ReliableOrdered, 0)]);
        assert_eq!(sender.rtt.srtt, None);
        assert_eq!(sender.rtt.rto(), Duration::from_millis(200));

        // seq 2 (t0 + 100ms) 추가 전송 후, seq 1은 ack_bits로 / seq 2는 header.ack로 동시 확인
        let t2 = t0 + Duration::from_millis(100);
        sender.enqueue(ReliableOrdered, Bytes::from_static(b"c"));
        assert_eq!(sender.poll_packets(t2, 0, 0).unwrap().len(), 1);

        // t0 + 150ms: seq 1 경과 110ms(ack_bits, 무시), seq 2 경과 50ms(직접 ack, 반영)
        let acked = sender.on_ack(2, 1 << 0, t0 + Duration::from_millis(150));
        assert_eq!(acked, vec![(ReliableOrdered, 1), (ReliableOrdered, 2)]);
        assert_eq!(sender.rtt.srtt, Some(Duration::from_millis(50)));
        assert_eq!(sender.rtt.rto(), Duration::from_millis(100));
    }

    #[test]
    fn reliable_sender_max_retries_exceeded_and_ack_only_packet() {
        let mut sender = ReliableSender::new(&ReliableConfig {
            initial_rto: Duration::from_millis(100),
            min_rto: Duration::from_millis(50),
            max_rto: Duration::from_secs(1),
            max_retries: 2,
        });
        let t0 = Instant::now();

        // build_ack_only는 seq를 소비하지만 sent_packets에는 등록하지 않는다.
        let ack_pkt = sender.build_ack_only(99, 0xDEAD_BEEF);
        assert_eq!(ack_pkt.len(), PACKET_HEADER_LEN);
        let (ack_hdr, ack_msgs) = decode_packet(&ack_pkt);
        assert_eq!(ack_hdr, PacketHeader::new(0, 99, 0xDEAD_BEEF));
        assert!(ack_msgs.is_empty());
        assert!(sender.sent_packets.is_empty());
        assert_eq!(sender.next_seq, 1);

        // 최초 전송(seq 1, retries 0) + 1차 재전송(seq 2, retries 1) + 2차 재전송(seq 3, retries 2)
        sender.enqueue(ReliableOrdered, Bytes::from_static(b"ping"));
        assert_eq!(sender.poll_packets(t0, 0, 0).unwrap().len(), 1);

        let t1 = t0 + Duration::from_millis(100);
        assert_eq!(sender.poll_packets(t1, 0, 0).unwrap().len(), 1);
        assert_eq!(sender.pending_msgs[&(ReliableOrdered, 0)].retries, 1);

        let t2 = t1 + Duration::from_millis(100);
        assert_eq!(sender.poll_packets(t2, 0, 0).unwrap().len(), 1);
        assert_eq!(sender.pending_msgs[&(ReliableOrdered, 0)].retries, 2);

        // max_retries(2) 도달 후 다시 rto 경과 시 MaxRetriesExceeded 반환, seq 추가 소비 없음
        let t3 = t2 + Duration::from_millis(100);
        assert_eq!(sender.poll_packets(t3, 0, 0), Err(MaxRetriesExceeded));
        assert_eq!(sender.next_seq, 4);
        assert_eq!(sender.sent_packets.len(), 3);
    }

    #[test]
    fn reliable_sender_counts_msg_ids_per_delivery() {
        let mut sender = ReliableSender::new(&TEST_CONFIG);

        sender.enqueue(ReliableOrdered, Bytes::from_static(b"o0"));
        sender.enqueue(ReliableUnordered, Bytes::from_static(b"u0"));
        sender.enqueue(ReliableOrdered, Bytes::from_static(b"o1"));
        sender.enqueue(Unreliable, Bytes::from_static(b"x"));
        sender.enqueue(ReliableUnordered, Bytes::from_static(b"u1"));

        // 신뢰 메시지는 종류마다 0부터 이어지는 msg_id를 받고, Unreliable은 뒤에 붙는다.
        let packets = sender.poll_packets(Instant::now(), 0, 0).unwrap();
        assert_eq!(packets.len(), 1);
        let (_, msgs) = decode_packet(&packets[0]);
        assert_eq!(
            msgs,
            vec![
                msg(ReliableOrdered, 0, Bytes::from_static(b"o0")),
                msg(ReliableUnordered, 0, Bytes::from_static(b"u0")),
                msg(ReliableOrdered, 1, Bytes::from_static(b"o1")),
                msg(ReliableUnordered, 1, Bytes::from_static(b"u1")),
                msg(Unreliable, 0, Bytes::from_static(b"x")),
            ]
        );
    }

    #[test]
    fn reliable_sender_sends_unreliable_once_without_tracking() {
        let mut sender = ReliableSender::new(&TEST_CONFIG);
        let t0 = Instant::now();

        sender.enqueue(Unreliable, Bytes::from_static(b"x"));
        let packets = sender.poll_packets(t0, 0, 0).unwrap();
        assert_eq!(packets.len(), 1);
        assert!(sender.pending_msgs.is_empty());
        assert!(sender.sent_packets.is_empty());

        // ACK가 오지 않아도 RTO 뒤에 다시 보내지 않는다.
        assert!(
            sender
                .poll_packets(t0 + Duration::from_secs(1), 0, 0)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn dedup_in_order_advances_watermark_without_buffering() {
        let mut dedup = MsgDeduplicator::default();
        assert_eq!(dedup.next_base, 0);

        for id in 0..4 {
            assert!(dedup.accept(id));
            assert_eq!(dedup.next_base, id + 1);
            assert!(dedup.received.is_empty());
        }
    }

    #[test]
    fn dedup_out_of_order_drains_contiguous_entries_on_gap_fill() {
        let mut dedup = MsgDeduplicator::default();

        for id in [1, 2, 4] {
            assert!(dedup.accept(id));
        }
        assert_eq!(dedup.next_base, 0);
        assert_eq!(dedup.received.len(), 3);

        // 0이 도착하면 1, 2까지 연쇄 전진하고 4만 남는다.
        assert!(dedup.accept(0));
        assert_eq!(dedup.next_base, 3);
        assert_eq!(dedup.received.len(), 1);
        assert!(dedup.received.contains(&4));

        // 3이 도착하면 4까지 연쇄 전진하고 집합이 비워진다.
        assert!(dedup.accept(3));
        assert_eq!(dedup.next_base, 5);
        assert!(dedup.received.is_empty());
    }

    #[test]
    fn dedup_rejects_past_and_buffered_duplicates() {
        let mut dedup = MsgDeduplicator::default();

        assert!(dedup.accept(0));
        assert!(dedup.accept(1));
        assert_eq!(dedup.next_base, 2);

        // next_base 미만 과거 중복 거부
        assert!(!dedup.accept(0));
        assert!(!dedup.accept(1));
        assert_eq!(dedup.next_base, 2);
        assert!(dedup.received.is_empty());

        // 미래 번호 버퍼링 후 중복 거부
        assert!(dedup.accept(3));
        assert!(dedup.accept(5));
        assert!(!dedup.accept(3));
        assert!(!dedup.accept(5));
        assert_eq!(dedup.received.len(), 2);

        // 2 도착 -> 3까지 연쇄 전진 후 과거·버퍼 중복 모두 거부
        assert!(dedup.accept(2));
        assert_eq!(dedup.next_base, 4);
        assert!(!dedup.accept(2));
        assert!(!dedup.accept(3));
        assert!(!dedup.accept(5));
        assert_eq!(dedup.received.len(), 1);
        assert!(dedup.received.contains(&5));
    }

    #[test]
    fn dedup_wraparound_65535_to_0_and_32768_boundary() {
        let mut dedup = MsgDeduplicator::default();
        dedup.next_base = 65534;

        // 65535 -> 0 wrap-around 너머 미래 번호가 먼저 도착
        assert!(dedup.accept(0));
        assert!(dedup.accept(1));
        assert!(!dedup.accept(0));
        assert_eq!(dedup.next_base, 65534);
        assert_eq!(dedup.received.len(), 2);

        assert!(dedup.accept(65534));
        assert_eq!(dedup.next_base, 65535);
        assert_eq!(dedup.received.len(), 2);

        // 65535 도착 시 0, 1까지 wrap-around 연쇄 전진
        assert!(dedup.accept(65535));
        assert_eq!(dedup.next_base, 2);
        assert!(dedup.received.is_empty());

        // wrap-around 이전 과거 번호 중복 거부
        for past in [65534, 65535, 0, 1] {
            assert!(!dedup.accept(past));
        }

        // 32768 정반대 경계 거부 및 received 미삽입
        assert!(!dedup.accept(2u16.wrapping_add(32768)));
        assert!(dedup.received.is_empty());

        // 최대 과거(delta = -32767) 거부, 최대 미래(delta = +32767) 수락 후 중복 거부
        assert!(!dedup.accept(2u16.wrapping_sub(32767)));
        let max_future = 2u16.wrapping_add(32767);
        assert!(dedup.accept(max_future));
        assert!(!dedup.accept(max_future));
        assert_eq!(dedup.received.len(), 1);
    }

    fn payloads(names: &[&'static str]) -> Vec<Bytes> {
        names.iter().map(|n| Bytes::from_static(n.as_bytes())).collect()
    }

    #[test]
    fn ordered_in_order_deliver_immediately() {
        let mut buf = OrderedRecvBuffer::default();

        for i in 0..4 {
            let out = buf.push(i, Bytes::from(format!("msg-{i}")));
            assert_eq!(out, vec![Bytes::from(format!("msg-{i}"))]);
        }

        assert_eq!(buf.next_expected, 4);
        assert!(buf.buffered.is_empty());
    }

    #[test]
    fn ordered_out_of_order_drains_contiguous_on_gap_fill() {
        let mut buf = OrderedRecvBuffer::default();

        // 1, 2, 4 먼저 도착 -> 모두 대기 버퍼에 보관, 방출 없음
        for id in [1u16, 2, 4] {
            let out = buf.push(id, Bytes::from(format!("msg-{id}")));
            assert!(out.is_empty());
        }
        assert_eq!(buf.next_expected, 0);
        assert_eq!(buf.buffered.len(), 3);

        // 0 도착 -> 0, 1, 2만 순서대로 연쇄 방출, 4는 3을 기다리며 유지
        let out = buf.push(0, Bytes::from_static(b"msg-0"));
        assert_eq!(out, payloads(&["msg-0", "msg-1", "msg-2"]));
        assert_eq!(buf.next_expected, 3);
        assert_eq!(buf.buffered.len(), 1);

        // 3 도착 -> 3, 4 연쇄 방출 후 버퍼 비워짐
        let out = buf.push(3, Bytes::from_static(b"msg-3"));
        assert_eq!(out, payloads(&["msg-3", "msg-4"]));
        assert_eq!(buf.next_expected, 5);
        assert!(buf.buffered.is_empty());
    }

    #[test]
    fn ordered_ignores_past_and_buffered_duplicates() {
        let mut buf = OrderedRecvBuffer::default();

        assert_eq!(buf.push(0, Bytes::from_static(b"m0")).len(), 1);
        assert_eq!(buf.push(1, Bytes::from_static(b"m1")).len(), 1);
        assert_eq!(buf.next_expected, 2);

        // 이미 전달된 과거 번호 중복 무시
        assert!(buf.push(0, Bytes::from_static(b"dup-0")).is_empty());
        assert!(buf.push(1, Bytes::from_static(b"dup-1")).is_empty());
        assert_eq!(buf.next_expected, 2);
        assert!(buf.buffered.is_empty());

        // 버퍼에 대기 중인 미래 번호 중복 무시 및 기존 payload 유지
        assert!(buf.push(4, Bytes::from_static(b"orig-4")).is_empty());
        assert!(buf.push(4, Bytes::from_static(b"dup-4")).is_empty());
        assert_eq!(buf.buffered.len(), 1);

        // 2, 3 채워서 4까지 방출 시 orig-4가 그대로 나와야 한다
        assert_eq!(buf.push(2, Bytes::from_static(b"m2")).len(), 1);
        let out = buf.push(3, Bytes::from_static(b"m3"));
        assert_eq!(out, payloads(&["m3", "orig-4"]));
        assert_eq!(buf.next_expected, 5);
        assert!(buf.buffered.is_empty());
    }

    #[test]
    fn ordered_wraparound_65535_to_0_and_32768_boundary() {
        let mut buf = OrderedRecvBuffer::default();
        buf.next_expected = 65534;

        // 65535 -> 0 wrap-around 너머 미래 번호 선도착 버퍼링
        assert!(buf.push(0, Bytes::from_static(b"m0")).is_empty());
        assert!(buf.push(1, Bytes::from_static(b"m1")).is_empty());
        assert_eq!(buf.next_expected, 65534);
        assert_eq!(buf.buffered.len(), 2);

        // 65534 도착 -> 65534만 방출
        let out = buf.push(65534, Bytes::from_static(b"m65534"));
        assert_eq!(out, payloads(&["m65534"]));
        assert_eq!(buf.next_expected, 65535);
        assert_eq!(buf.buffered.len(), 2);

        // 65535 도착 -> 65535, 0, 1 연쇄 방출
        let out = buf.push(65535, Bytes::from_static(b"m65535"));
        assert_eq!(out, payloads(&["m65535", "m0", "m1"]));
        assert_eq!(buf.next_expected, 2);
        assert!(buf.buffered.is_empty());

        // wrap-around 이전 과거 번호 중복 거부
        for past in [65534u16, 65535, 0, 1] {
            assert!(buf.push(past, Bytes::from_static(b"past")).is_empty());
        }
        assert!(buf.buffered.is_empty());

        // 차이 32768 정반대 경계 거부 및 버퍼 미삽입
        assert!(
            buf.push(2u16.wrapping_add(32768), Bytes::from_static(b"boundary"))
                .is_empty()
        );
        assert_eq!(buf.next_expected, 2);
        assert!(buf.buffered.is_empty());
    }
}
