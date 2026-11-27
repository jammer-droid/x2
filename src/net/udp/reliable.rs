use std::io::{Error, ErrorKind};

use bytes::{Buf, BufMut, Bytes, BytesMut};
use tokio::io;

use super::MAX_PACKET_SIZE;

/*
 * [seq: u16][ack: u16][ack_bits: u32]      // 8 bytes
 * [msg_id: u16][len: u16][payload: Bytes]  // 4 bytes + @
 */

pub const PACKET_HEADER_LEN: usize = 8;
pub const MSG_HEADER_LEN: usize = 4; // msg_id: u16 + len: u16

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

    /// decode packet header
    pub fn decode(mut buf: &[u8]) -> io::Result<(PacketHeader, &[u8])> {
        if buf.len() < PACKET_HEADER_LEN {
            return Err(Error::new(ErrorKind::InvalidData, "packet too short"));
        }

        let packet_header = PacketHeader {
            seq: buf.get_u16(),
            ack: buf.get_u16(),
            ack_bits: buf.get_u32(),
        };

        Ok((packet_header, buf))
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

// [msg_id: u16][len: u16][payload]
#[derive(Debug, PartialEq, Eq)]
pub struct ReliableMsg {
    pub msg_id: u16,
    pub payload: Bytes,
}

impl ReliableMsg {
    pub fn encode_packet(
        header: &PacketHeader,
        msgs: &[ReliableMsg],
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
        dst.put_u16(header.seq);
        dst.put_u16(header.ack);
        dst.put_u32(header.ack_bits);

        // assemble msgs
        for msg in msgs {
            dst.put_u16(msg.msg_id);
            dst.put_u16(msg.payload.len() as u16);
            dst.extend_from_slice(&msg.payload);
        }

        Ok(())
    }

    /// buf: 8바이트 헤더를 제외한 나머지 메시지 전용 바이트
    pub fn decode_message(mut buf: &[u8]) -> io::Result<Vec<ReliableMsg>> {
        let mut msgs: Vec<ReliableMsg> = Vec::new();

        while !buf.is_empty() {
            // 미완성 헤더
            if buf.len() < MSG_HEADER_LEN {
                return Err(Error::new(ErrorKind::InvalidData, "incomplete header"));
            }
            let msg_id = buf.get_u16();
            let msg_len = buf.get_u16() as usize;

            if buf.len() < msg_len {
                return Err(Error::new(ErrorKind::InvalidData, "incomplete payload"));
            }

            let payload = Bytes::copy_from_slice(&buf[..msg_len]);
            buf.advance(msg_len);
            msgs.push(ReliableMsg { msg_id, payload });
        }

        Ok(msgs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::MAX_MESSAGE_LEN;

    #[test]
    fn packet_header_decode_rejects_short_packet() {
        for short in [&[][..], &[0u8; PACKET_HEADER_LEN - 1][..]] {
            let err = PacketHeader::decode(short).unwrap_err();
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

        ReliableMsg::encode_packet(&header, &[], &mut buf).unwrap();
        assert_eq!(buf.len(), PACKET_HEADER_LEN);

        let (decoded_header, payload) = PacketHeader::decode(&buf).unwrap();
        assert_eq!(decoded_header, header);
        assert!(ReliableMsg::decode_message(payload).unwrap().is_empty());
    }

    #[test]
    fn encode_and_decode_batched_messages_round_trip() {
        let header = PacketHeader::new(0x0102, 0x0304, 0x0506_0708);
        let msgs = vec![
            ReliableMsg {
                msg_id: 0x0001,
                payload: Bytes::from_static(b"hello"),
            },
            ReliableMsg {
                msg_id: 0x0002,
                payload: Bytes::new(), // 빈 payload 메시지
            },
            ReliableMsg {
                msg_id: 0xabcd,
                payload: Bytes::from_static(b"world!"),
            },
        ];
        let mut buf = BytesMut::new();

        ReliableMsg::encode_packet(&header, &msgs, &mut buf).unwrap();

        #[rustfmt::skip]
        let expected_wire: &[u8] = &[
            // PacketHeader: seq=0x0102, ack=0x0304, ack_bits=0x05060708
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08,
            // msg 1: id=0x0001, len=5, "hello"
            0x00, 0x01, 0x00, 0x05, b'h', b'e', b'l', b'l', b'o',
            // msg 2: id=0x0002, len=0, ""
            0x00, 0x02, 0x00, 0x00,
            // msg 3: id=0xabcd, len=6, "world!"
            0xab, 0xcd, 0x00, 0x06, b'w', b'o', b'r', b'l', b'd', b'!',
        ];
        assert_eq!(&buf[..], expected_wire);

        let (decoded_header, payload) = PacketHeader::decode(&buf).unwrap();
        assert_eq!(decoded_header, header);
        assert_eq!(ReliableMsg::decode_message(payload).unwrap(), msgs);
    }

    #[test]
    fn encode_packet_size_boundary_and_overflow() {
        let header = PacketHeader::new(1, 0, 0);

        // MAX_MESSAGE_LEN 메시지 하나가 패킷 한 개(1200B)를 꽉 채운다.
        let max_msg = vec![ReliableMsg {
            msg_id: 10,
            payload: Bytes::from(vec![0xaa; MAX_MESSAGE_LEN]),
        }];
        let mut buf = BytesMut::new();
        ReliableMsg::encode_packet(&header, &max_msg, &mut buf).unwrap();
        assert_eq!(buf.len(), MAX_PACKET_SIZE);
        let (decoded_header, payload) = PacketHeader::decode(&buf).unwrap();
        assert_eq!(decoded_header, header);
        assert_eq!(ReliableMsg::decode_message(payload).unwrap(), max_msg);

        // 단일 메시지 최대 크기 + 1 -> InvalidInput, dst 미변경
        let over_single = vec![ReliableMsg {
            msg_id: 11,
            payload: Bytes::from(vec![0xbb; MAX_MESSAGE_LEN + 1]),
        }];
        let mut untouched = BytesMut::new();
        let err = ReliableMsg::encode_packet(&header, &over_single, &mut untouched).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(untouched.is_empty());

        // 다중 메시지 합산이 정확히 MAX_PACKET_SIZE(8 + 2 * (4 + 592) = 1200)이면 성공
        let exact_batch = vec![
            ReliableMsg {
                msg_id: 1,
                payload: Bytes::from(vec![0x11; 592]),
            },
            ReliableMsg {
                msg_id: 2,
                payload: Bytes::from(vec![0x22; 592]),
            },
        ];
        let mut exact_buf = BytesMut::new();
        ReliableMsg::encode_packet(&header, &exact_batch, &mut exact_buf).unwrap();
        assert_eq!(exact_buf.len(), MAX_PACKET_SIZE);

        // 개별 메시지는 한도 이하이지만 합산이 MAX_PACKET_SIZE를 1바이트 초과하면 실패, dst 미변경
        let over_batch = vec![
            ReliableMsg {
                msg_id: 1,
                payload: Bytes::from(vec![0x11; 592]),
            },
            ReliableMsg {
                msg_id: 2,
                payload: Bytes::from(vec![0x22; 593]),
            },
        ];
        let mut untouched_batch = BytesMut::from(&b"keep"[..]);
        let err =
            ReliableMsg::encode_packet(&header, &over_batch, &mut untouched_batch).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert_eq!(&untouched_batch[..], b"keep");
    }

    #[test]
    fn decode_message_rejects_truncated_header() {
        // 남은 바이트가 1..MSG_HEADER_LEN인 경우
        for len in 1..MSG_HEADER_LEN {
            let buf = vec![0u8; len];
            let err = ReliableMsg::decode_message(&buf).unwrap_err();
            assert_eq!(err.kind(), ErrorKind::InvalidData);
        }

        // 정상 메시지 뒤에 잘린 헤더가 붙은 경우
        let trailing_truncated: &[u8] = &[
            0x00, 0x01, 0x00, 0x02, b'o', b'k', // 정상 메시지 1개
            0x00, 0x02, // 2바이트만 남은 잘린 헤더
        ];
        let err = ReliableMsg::decode_message(trailing_truncated).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn decode_message_rejects_truncated_payload() {
        // len = 5인데 payload가 0바이트 또는 3바이트만 남은 경우
        let missing_all: &[u8] = &[0x00, 0x01, 0x00, 0x05];
        let err = ReliableMsg::decode_message(missing_all).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);

        let partial_payload: &[u8] = &[0x00, 0x01, 0x00, 0x05, b'h', b'e', b'l'];
        let err = ReliableMsg::decode_message(partial_payload).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);

        // 첫 메시지는 정상이지만 두 번째 메시지의 payload가 잘린 경우
        let second_truncated: &[u8] = &[
            0x00, 0x01, 0x00, 0x02, b'h', b'i', // 정상 메시지
            0x00, 0x02, 0x00, 0x04, b'a', b'b', // 2바이트 부족
        ];
        let err = ReliableMsg::decode_message(second_truncated).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }
}
