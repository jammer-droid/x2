use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};

use super::ack::RttEstimator;
use super::packet::{MAX_BATCH_BYTES, MSG_HEADER_LEN, Msg, PacketHeader};
use crate::error::Result;
use crate::net::{Delivery, DisconnectReason};
use crate::util::seq_gt;
use tracing::debug;

pub struct ReliableConfig {
    pub initial_rto: Duration,
    pub min_rto: Duration,
    pub max_rto: Duration,
    pub max_retries: u32,
}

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
    ) -> Result<Vec<Bytes>, DisconnectReason> {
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
                        return Err(DisconnectReason::RetriesExceeded);
                    }
                    debug!(delivery = ?key.0, msg_id = key.1, retries = pending.retries + 1, ?rto, "retransmit");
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
    use crate::net::udp::MAX_PACKET_SIZE;
    use crate::net::udp::packet::{PACKET_HEADER_LEN, Packet};

    fn msg(delivery: Delivery, msg_id: u16, payload: Bytes) -> Msg {
        Msg {
            delivery,
            msg_id,
            payload,
        }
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

        // max_retries(2) 도달 후 다시 rto 경과 시 RetriesExceeded 반환, seq 추가 소비 없음
        let t3 = t2 + Duration::from_millis(100);
        assert_eq!(
            sender.poll_packets(t3, 0, 0),
            Err(DisconnectReason::RetriesExceeded)
        );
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
        names
            .iter()
            .map(|n| Bytes::from_static(n.as_bytes()))
            .collect()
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
