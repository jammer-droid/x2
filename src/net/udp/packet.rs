use bytes::{Buf, BufMut, Bytes, BytesMut};

use super::MAX_PACKET_SIZE;
use crate::error::{Error, Result};
use crate::net::{MAX_FRAGMENT_LEN, MAX_LARGE_LEN};

/*
 * 모든 datagram: [crc32: u32][type: u8][본문]
 *   crc32는 PROTOCOL_ID, type, 본문을 모두 이용해 만든다.
 *
 * data      [type=0: u8][token: u64][seq: u16][ack: u16][ack_bits: u32]   // 17 bytes
 *           [channel: u8][len: u16][채널 바이트]                             // 3 bytes + len, 반복. len은 채널 바이트 전체를 센다
 *             Ordered, Unordered: [msg_id: u16][payload]
 *             Unreliable:         [payload]
 * control   [type=1 request][client_salt: u64][0 패딩]                              // crc32 포함 PADDED_LEN
 *           [type=2 challenge][client_salt: u64][server_salt: u64]                // 17 bytes
 *           [type=3 response][client_salt: u64][server_salt: u64][0 패딩]         // crc32 포함 PADDED_LEN
 *           [type=4 accept | 5 disconnect][token: u64]                           // 9 bytes
 * slice     [type=6][token: u64][chunk_id: u16][slice_id: u16][num_slices: u16][slice]  // 15 bytes + SLICE_LEN 이하
 * slice_ack [type=7][token: u64][chunk_id: u16][received: num_slices 비트]               // 11 bytes + 비트필드
 * fragment  [type=8][token: u64][group: u16][index: u8][count: u8][조각]                 // 13 bytes + FRAGMENT_LEN 이하
 */

/// 이 프로토콜(과 버전)의 이름표. 패킷에 싣지 않고 crc32 계산에만 넣는다.
/// 값이 다른 쪽이 보낸 패킷은 crc32가 맞지 않아 type을 읽기 전에 버려진다.
const PROTOCOL_ID: u64 = 0x7832_0000_0000_0001;
pub const CRC_LEN: usize = 4;
/// request와 response는 datagram 전체를 이 길이로 0을 채워 보낸다. 서버는 길이가 다르면 버린다.
/// 주소를 위조한 request가 그보다 큰 challenge를 끌어내지 못하게 한다. MAX_PACKET_SIZE 안이다.
const PADDED_LEN: usize = 1024;
/// 패딩한 control에서 crc32와 type 뒤의 길이.
const PADDED_BODY_LEN: usize = PADDED_LEN - CRC_LEN - 1;

const DATA: u8 = 0;
const REQUEST: u8 = 1;
const CHALLENGE: u8 = 2;
const RESPONSE: u8 = 3;
const ACCEPT: u8 = 4;
const DISCONNECT: u8 = 5;
const SLICE: u8 = 6;
const SLICE_ACK: u8 = 7;
const FRAGMENT: u8 = 8;

pub const PACKET_HEADER_LEN: usize = 17; // crc32 뒤의 데이터 헤더
pub const MSG_HEADER_LEN: usize = 3; // channel: u8 + len: u16. 채널 바이트는 세지 않는다
const MSG_ID_LEN: usize = 2;
pub const MAX_BATCH_BYTES: usize = MAX_PACKET_SIZE - CRC_LEN - PACKET_HEADER_LEN;
/// 패킷 하나에 들어가는 메시지 수의 상한. 빈 Unreliable 메시지(헤더 3B)만 채웠을 때다.
pub const MAX_MSGS_PER_PACKET: usize = MAX_BATCH_BYTES / MSG_HEADER_LEN;

const SLICE_HEADER_LEN: usize = 15; // crc32 뒤의 slice 헤더
const SLICE_ACK_HEADER_LEN: usize = 11; // crc32 뒤의 slice_ack 헤더
/// 마지막이 아닌 슬라이스는 정확히 이 길이이고, 마지막 슬라이스는 이 길이 이하다.
pub const SLICE_LEN: usize = MAX_PACKET_SIZE - CRC_LEN - SLICE_HEADER_LEN;
pub const MAX_SLICES: usize = MAX_LARGE_LEN.div_ceil(SLICE_LEN);

const FRAGMENT_HEADER_LEN: usize = 13; // crc32 뒤의 fragment 헤더
/// 마지막이 아닌 조각은 정확히 이 길이이고, 마지막 조각은 이 길이 이하다.
pub const FRAGMENT_LEN: usize = MAX_PACKET_SIZE - CRC_LEN - FRAGMENT_HEADER_LEN;
pub const MAX_FRAGMENTS: usize = MAX_FRAGMENT_LEN.div_ceil(FRAGMENT_LEN);

/*
 * 미수신 상태 규약
 * - 상대에게 패킷을 한 번도 받기 전에는
 *      - ack = u16::MAX, ack_bits = 0 을 사용한다.
 */
#[derive(Debug, PartialEq, Eq)]
pub struct PacketHeader {
    pub token: u64,
    pub seq: u16,
    pub ack: u16,
    pub ack_bits: u32,
}

impl PacketHeader {
    pub fn new(token: u64, seq: u16, ack: u16, ack_bits: u32) -> Self {
        Self {
            token,
            seq,
            ack,
            ack_bits,
        }
    }
}

/// 연결을 맺고 끊는 패킷. token은 client_salt ^ server_salt이고 연결 하나를 가리킨다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Request { client_salt: u64 },
    Challenge { client_salt: u64, server_salt: u64 },
    Response { client_salt: u64, server_salt: u64 },
    Accept { token: u64 },
    Disconnect { token: u64 },
}

impl Control {
    pub fn encode(self) -> Bytes {
        let mut buf = BytesMut::with_capacity(PADDED_LEN); // 가장 긴 control은 패딩한 request, response
        buf.put_u32(0); // crc32 자리
        match self {
            Control::Request { client_salt } => {
                buf.put_u8(REQUEST);
                buf.put_u64(client_salt);
                buf.resize(PADDED_LEN, 0);
            }
            Control::Challenge {
                client_salt,
                server_salt,
            } => {
                buf.put_u8(CHALLENGE);
                buf.put_u64(client_salt);
                buf.put_u64(server_salt);
            }
            Control::Response {
                client_salt,
                server_salt,
            } => {
                buf.put_u8(RESPONSE);
                buf.put_u64(client_salt);
                buf.put_u64(server_salt);
                buf.resize(PADDED_LEN, 0);
            }
            Control::Accept { token } => {
                buf.put_u8(ACCEPT);
                buf.put_u64(token);
            }
            Control::Disconnect { token } => {
                buf.put_u8(DISCONNECT);
                buf.put_u64(token);
            }
        }
        write_crc(&mut buf);
        buf.freeze()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Packet {
    Data(PacketHeader), // 메시지는 decode에 넘긴 msgs에 채워진다
    Control(Control),
    Slice(Slice),
    SliceAck {
        token: u64,
        chunk_id: u16,
        received: SliceBits,
    },
    Fragment(Fragment),
}

/// Fragment 메시지 하나(group)를 FRAGMENT_LEN씩 나눈 조각. data는 datagram 안을 가리킨다.
#[derive(Debug, PartialEq, Eq)]
pub struct Fragment {
    pub token: u64,
    pub group: u16, // Fragment 메시지 식별자
    pub index: u8,  // 현재 index
    pub count: u8,  // 파편 개수
    pub data: Bytes,
}

/// Large 메시지 하나(chunk)를 SLICE_LEN씩 나눈 조각. data는 datagram 안을 가리킨다.
#[derive(Debug, PartialEq, Eq)]
pub struct Slice {
    pub token: u64,
    pub chunk_id: u16,
    pub slice_id: u16,
    pub num_slices: u16,
    pub data: Bytes,
}

/// SLICE_ACK에 실린, chunk의 슬라이스마다 받았는지를 담은 비트필드. datagram 안을 가리킨다.
/// 슬라이스 i는 바이트 i / 8의 비트 i % 8(LSB부터)이다. 비트 순서는 이 타입과 encode_slice_ack만 안다.
#[derive(Debug, PartialEq, Eq)]
pub struct SliceBits(Bytes);

impl SliceBits {
    /// 길이가 num_slices개 비트를 담는 바이트 수와 맞는지 본다. 코덱은 지금 chunk의 num_slices를 모른다.
    pub fn fits(&self, num_slices: usize) -> bool {
        self.0.len() == num_slices.div_ceil(8)
    }

    /// i < num_slices여야 한다. fits로 먼저 본다.
    pub fn get(&self, i: usize) -> bool {
        self.0[i / 8] >> (i % 8) & 1 == 1
    }
}

impl Packet {
    /// msgs를 비우고, 데이터 패킷이면 그 메시지를 채운다. 받는 쪽은 패킷마다 같은 Vec을 다시 쓴다.
    /// 메시지 payload는 datagram을 복사하지 않고 그 안을 가리킨다.
    pub fn decode(mut buf: Bytes, msgs: &mut Vec<Msg>) -> Result<Packet> {
        msgs.clear();
        check_crc(&buf)?;
        buf.advance(CRC_LEN);
        if buf.is_empty() {
            return Err(Error::Malformed("empty packet"));
        }
        let control = match buf.get_u8() {
            DATA => {
                if buf.len() < PACKET_HEADER_LEN - 1 {
                    return Err(Error::Malformed("packet too short"));
                }
                let header = PacketHeader {
                    token: buf.get_u64(),
                    seq: buf.get_u16(),
                    ack: buf.get_u16(),
                    ack_bits: buf.get_u32(),
                };
                Msg::decode_message(buf, msgs)?;
                return Ok(Packet::Data(header));
            }
            // 필드는 적힌 순서대로 읽힌다.
            REQUEST => {
                control_len(&buf, PADDED_BODY_LEN)?; // 패딩 내용은 보지 않는다
                Control::Request {
                    client_salt: buf.get_u64(),
                }
            }
            CHALLENGE => {
                control_len(&buf, 16)?;
                Control::Challenge {
                    client_salt: buf.get_u64(),
                    server_salt: buf.get_u64(),
                }
            }
            RESPONSE => {
                control_len(&buf, PADDED_BODY_LEN)?;
                Control::Response {
                    client_salt: buf.get_u64(),
                    server_salt: buf.get_u64(),
                }
            }
            ACCEPT => {
                control_len(&buf, 8)?;
                Control::Accept {
                    token: buf.get_u64(),
                }
            }
            DISCONNECT => {
                control_len(&buf, 8)?;
                Control::Disconnect {
                    token: buf.get_u64(),
                }
            }
            SLICE => return decode_slice(buf),
            SLICE_ACK => {
                if buf.len() < SLICE_ACK_HEADER_LEN - 1 {
                    return Err(Error::Malformed("packet too short"));
                }
                return Ok(Packet::SliceAck {
                    token: buf.get_u64(),
                    chunk_id: buf.get_u16(),
                    received: SliceBits(buf),
                });
            }
            FRAGMENT => return decode_fragment(buf),
            _ => return Err(Error::Malformed("unknown packet type")),
        };
        Ok(Packet::Control(control))
    }

    /// dst 뒤에 SLICE 패킷 하나를 쓴다. 부르는 쪽이 여러 슬라이스를 이어 쓰고 패킷마다 split한다.
    pub fn encode_slice(
        token: u64,
        chunk_id: u16,
        slice_id: u16,
        num_slices: u16,
        data: &[u8],
        dst: &mut BytesMut,
    ) {
        let start = dst.len();
        dst.reserve(CRC_LEN + SLICE_HEADER_LEN + data.len());
        dst.put_u32(0); // crc32 자리
        dst.put_u8(SLICE);
        dst.put_u64(token);
        dst.put_u16(chunk_id);
        dst.put_u16(slice_id);
        dst.put_u16(num_slices);
        dst.extend_from_slice(data);
        write_crc(&mut dst[start..]);
    }

    /// dst 뒤에 SLICE_ACK 패킷 하나를 쓴다. received[i]는 슬라이스 i를 받았는지다.
    pub fn encode_slice_ack(token: u64, chunk_id: u16, received: &[bool], dst: &mut BytesMut) {
        let start = dst.len();
        dst.reserve(CRC_LEN + SLICE_ACK_HEADER_LEN + received.len().div_ceil(8));
        dst.put_u32(0); // crc32 자리
        dst.put_u8(SLICE_ACK);
        dst.put_u64(token);
        dst.put_u16(chunk_id);
        // bool 8개씩 끊어 바이트로 packing
        for bits in received.chunks(8) {
            let byte = bits
                .iter()
                .enumerate()
                .fold(0u8, |byte, (i, &bit)| byte | (bit as u8) << i);
            dst.put_u8(byte);
        }
        write_crc(&mut dst[start..]);
    }

    /// dst 뒤에 FRAGMENT 패킷 하나를 쓴다. 부르는 쪽이 여러 조각을 이어 쓰고 패킷마다 split한다.
    pub fn encode_fragment(
        token: u64,
        group: u16,
        index: u8,
        count: u8,
        data: &[u8],
        dst: &mut BytesMut,
    ) {
        let start = dst.len();
        dst.reserve(CRC_LEN + FRAGMENT_HEADER_LEN + data.len());
        dst.put_u32(0); // crc32 자리
        dst.put_u8(FRAGMENT);
        dst.put_u64(token);
        dst.put_u16(group);
        dst.put_u8(index);
        dst.put_u8(count);
        dst.extend_from_slice(data);
        write_crc(&mut dst[start..]);
    }
}

/// 받는 쪽은 num_slices로 버퍼를 잡고 slice_id로 쓸 위치를 정한다.
/// 상대가 보낸 값으로 큰 메모리를 잡거나 버퍼 밖에 쓰지 않도록 여기서 막는다.
fn decode_slice(mut buf: Bytes) -> Result<Packet> {
    if buf.len() < SLICE_HEADER_LEN - 1 {
        return Err(Error::Malformed("packet too short"));
    }
    let token = buf.get_u64();
    let chunk_id = buf.get_u16();
    let slice_id = buf.get_u16();
    let num_slices = buf.get_u16();
    if num_slices == 0 || num_slices as usize > MAX_SLICES {
        return Err(Error::Malformed("bad num_slices"));
    }
    if slice_id >= num_slices {
        return Err(Error::Malformed("slice_id out of range"));
    }
    // 마지막 슬라이스만 짧을 수 있다. 그래야 slice_id * SLICE_LEN이 메시지 안의 위치가 된다.
    let is_last = slice_id == num_slices - 1;
    let len_ok = if is_last {
        buf.len() <= SLICE_LEN // 마지막 슬라이스
    } else {
        buf.len() == SLICE_LEN
    };
    if !len_ok {
        return Err(Error::Malformed("bad slice length"));
    }
    // num_slices가 MAX_SLICES여도 마지막 슬라이스를 꽉 채우면 MAX_LARGE_LEN을 넘는다.
    // 메시지 전체 길이는 마지막 슬라이스에서만 정해진다.
    if is_last && (num_slices as usize - 1) * SLICE_LEN + buf.len() > MAX_LARGE_LEN {
        return Err(Error::Malformed("large message too long"));
    }
    Ok(Packet::Slice(Slice {
        token,
        chunk_id,
        slice_id,
        num_slices,
        data: buf,
    }))
}

/// 받는 쪽은 count로 버퍼를 잡고 index로 쓸 위치를 정한다. decode_slice와 같은 이유로 여기서 막는다.
fn decode_fragment(mut buf: Bytes) -> Result<Packet> {
    if buf.len() < FRAGMENT_HEADER_LEN - 1 {
        return Err(Error::Malformed("packet too short"));
    }
    let token = buf.get_u64();
    let group = buf.get_u16();
    let index = buf.get_u8();
    let count = buf.get_u8();
    if count == 0 || count as usize > MAX_FRAGMENTS {
        return Err(Error::Malformed("bad fragment count"));
    }
    if index >= count {
        return Err(Error::Malformed("fragment index out of range"));
    }
    // 마지막 조각만 짧을 수 있다. 그래야 index * FRAGMENT_LEN이 메시지 안의 위치가 된다.
    let is_last = index == count - 1;
    let len_ok = if is_last {
        buf.len() <= FRAGMENT_LEN
    } else {
        buf.len() == FRAGMENT_LEN
    };
    if !len_ok {
        return Err(Error::Malformed("bad fragment length"));
    }
    // count가 MAX_FRAGMENTS여도 마지막 조각을 꽉 채우면 MAX_FRAGMENT_LEN을 넘는다.
    if is_last && (count as usize - 1) * FRAGMENT_LEN + buf.len() > MAX_FRAGMENT_LEN {
        return Err(Error::Malformed("fragment message too long"));
    }
    Ok(Packet::Fragment(Fragment {
        token,
        group,
        index,
        count,
        data: buf,
    }))
}

fn crc(body: &[u8]) -> u32 {
    let mut hasher = crc32fast::Hasher::new();
    hasher.update(&PROTOCOL_ID.to_be_bytes());
    hasher.update(body);
    hasher.finalize()
}

/// 맨 앞 CRC_LEN 바이트를 비워 두고 쓴 패킷에 crc32를 채운다.
pub(super) fn write_crc(packet: &mut [u8]) {
    let crc = crc(&packet[CRC_LEN..]);
    packet[..CRC_LEN].copy_from_slice(&crc.to_be_bytes());
}

/// crc32가 맞는지 본다. 우리 패킷인지 다른 무엇보다 먼저 본다.
fn check_crc(datagram: &[u8]) -> Result<()> {
    if datagram.len() < CRC_LEN {
        return Err(Error::Malformed("packet too short"));
    }
    let (mut head, body) = datagram.split_at(CRC_LEN);
    if head.get_u32() != crc(body) {
        return Err(Error::Malformed("bad crc"));
    }
    Ok(())
}

/// 제어 패킷은 type 뒤의 본문 길이가 종류마다 정해져 있다. get_u64는 모자라면 panic하므로 먼저 본다.
fn control_len(body: &[u8], len: usize) -> Result<()> {
    if body.len() != len {
        return Err(Error::Malformed("bad control packet length"));
    }
    Ok(())
}

/// Data 패킷에 실리는 메시지의 채널. 앱이 고르는 net::Channel 중 Data 파이프라인으로 가는 것들이다.
/// 선언 순서가 Peer의 채널 배열 위치다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MsgChannel {
    Ordered,
    Unordered,
    Unreliable,
}

fn encode_channel(channel: MsgChannel) -> u8 {
    match channel {
        MsgChannel::Ordered => 0,
        MsgChannel::Unordered => 1,
        MsgChannel::Unreliable => 2,
    }
}

fn decode_channel(byte: u8) -> Result<MsgChannel> {
    match byte {
        0 => Ok(MsgChannel::Ordered),
        1 => Ok(MsgChannel::Unordered),
        2 => Ok(MsgChannel::Unreliable),
        _ => Err(Error::Malformed("unknown channel")),
    }
}

/// msg_id를 싣는 채널인지. encode와 decode가 같이 본다.
fn has_msg_id(channel: MsgChannel) -> bool {
    match channel {
        MsgChannel::Ordered | MsgChannel::Unordered => true,
        MsgChannel::Unreliable => false,
    }
}

// msg_id는 채널마다 따로 센다. msg_id를 싣지 않는 채널(Unreliable)은 decode에서 0이 된다.
// head는 보낼 때 payload 앞에 이어 쓰는 엔벨로프 머리다. 받은 메시지는 둘을 가르지 않아 head가 비어 있다.
#[derive(Debug, PartialEq, Eq)]
pub struct Msg {
    pub channel: MsgChannel,
    pub msg_id: u16,
    pub head: Bytes,
    pub payload: Bytes,
}

impl Msg {
    /// 패킷 안에서 차지하는 바이트
    pub fn wire_len(&self) -> usize {
        let msg_id_len = if has_msg_id(self.channel) {
            MSG_ID_LEN
        } else {
            0
        };
        MSG_HEADER_LEN + msg_id_len + self.head.len() + self.payload.len()
    }

    pub fn encode_packet(header: &PacketHeader, msgs: &[Msg], dst: &mut BytesMut) -> Result<()> {
        let total_len = CRC_LEN + PACKET_HEADER_LEN + msgs.iter().map(Msg::wire_len).sum::<usize>();

        if total_len > MAX_PACKET_SIZE {
            return Err(Error::TooLarge);
        }

        dst.reserve(total_len);

        // assemble packet header
        let start = dst.len();
        dst.put_u32(0); // crc32 자리
        dst.put_u8(DATA);
        dst.put_u64(header.token);
        dst.put_u16(header.seq);
        dst.put_u16(header.ack);
        dst.put_u32(header.ack_bits);

        // assemble msgs
        for msg in msgs {
            dst.put_u8(encode_channel(msg.channel));
            dst.put_u16((msg.wire_len() - MSG_HEADER_LEN) as u16);
            if has_msg_id(msg.channel) {
                dst.put_u16(msg.msg_id);
            }
            dst.extend_from_slice(&msg.head);
            dst.extend_from_slice(&msg.payload);
        }

        write_crc(&mut dst[start..]);
        Ok(())
    }

    /// buf: 패킷 헤더를 제외한 나머지 메시지 전용 바이트. 읽은 메시지를 msgs 뒤에 붙인다.
    pub fn decode_message(mut buf: Bytes, msgs: &mut Vec<Msg>) -> Result<()> {
        while !buf.is_empty() {
            // 미완성 헤더
            if buf.len() < MSG_HEADER_LEN {
                return Err(Error::Malformed("incomplete header"));
            }
            let channel = decode_channel(buf.get_u8())?;
            let msg_len = buf.get_u16() as usize;

            if buf.len() < msg_len {
                return Err(Error::Malformed("incomplete payload"));
            }

            let mut payload = buf.split_to(msg_len);
            let msg_id = if has_msg_id(channel) {
                if payload.len() < MSG_ID_LEN {
                    return Err(Error::Malformed("missing msg_id"));
                }
                payload.get_u16()
            } else {
                0
            };
            msgs.push(Msg {
                channel,
                msg_id,
                head: Bytes::new(),
                payload,
            });
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::MAX_MESSAGE_LEN;
    use MsgChannel::{Ordered, Unordered, Unreliable};

    fn msg(channel: MsgChannel, msg_id: u16, payload: Bytes) -> Msg {
        Msg {
            channel,
            msg_id,
            head: Bytes::new(),
            payload,
        }
    }

    fn decode(pkt: &[u8]) -> Result<Packet> {
        Packet::decode(Bytes::copy_from_slice(pkt), &mut Vec::new())
    }

    fn decode_packet(pkt: &[u8]) -> (PacketHeader, Vec<Msg>) {
        let mut msgs = Vec::new();
        match Packet::decode(Bytes::copy_from_slice(pkt), &mut msgs).unwrap() {
            Packet::Data(header) => (header, msgs),
            other => panic!("expected data packet, got {other:?}"),
        }
    }

    fn decode_msgs(buf: Bytes) -> Result<Vec<Msg>> {
        let mut msgs = Vec::new();
        Msg::decode_message(buf, &mut msgs)?;
        Ok(msgs)
    }

    /// 본문 앞에 맞는 crc32를 붙인다. 형식 검사를 보는 테스트는 crc32가 맞아야 그 검사까지 간다.
    fn with_crc(body: &[u8]) -> Vec<u8> {
        let mut packet = vec![0; CRC_LEN];
        packet.extend_from_slice(body);
        write_crc(&mut packet);
        packet
    }

    #[test]
    fn data_packet_decode_rejects_short_header() {
        for short in [
            vec![0u8; CRC_LEN - 1],
            with_crc(&[]),
            with_crc(&[DATA]),
            with_crc(&[0u8; PACKET_HEADER_LEN - 1]),
        ] {
            let err = decode(&short).unwrap_err();
            assert!(matches!(err, Error::Malformed(_)));
        }
    }

    #[test]
    fn control_packet_round_trip_and_rejects_bad_length() {
        // salt 둘을 다른 값으로 두어 순서가 뒤바뀌면 드러나게 한다.
        for (control, len) in [
            (
                Control::Request {
                    client_salt: 0x0101,
                },
                PADDED_LEN - CRC_LEN,
            ),
            (
                Control::Challenge {
                    client_salt: 0x0101,
                    server_salt: 0x0202,
                },
                17,
            ),
            (
                Control::Response {
                    client_salt: 0x0101,
                    server_salt: 0x0202,
                },
                PADDED_LEN - CRC_LEN,
            ),
            (Control::Accept { token: 0x0303 }, 9),
            (Control::Disconnect { token: 0x0303 }, 9),
        ] {
            let buf = control.encode();
            assert_eq!(buf.len(), CRC_LEN + len);
            assert_eq!(decode(&buf).unwrap(), Packet::Control(control));

            let body = &buf[CRC_LEN..];
            let short = with_crc(&body[..len - 1]);
            let long = with_crc(&[body, &[0]].concat());
            for bad in [short, long] {
                assert!(matches!(decode(&bad), Err(Error::Malformed(_))));
            }
        }
    }

    #[test]
    fn request_and_response_are_padded_beyond_challenge() {
        let challenge = Control::Challenge {
            client_salt: 1,
            server_salt: 2,
        };
        let challenge_len = challenge.encode().len();
        for control in [
            Control::Request { client_salt: 1 },
            Control::Response {
                client_salt: 1,
                server_salt: 2,
            },
        ] {
            let len = control.encode().len();
            assert_eq!(len, PADDED_LEN);
            assert!(len > challenge_len);
        }
    }

    #[test]
    fn packet_decode_rejects_unknown_type() {
        // crc32가 맞아도 type을 모르면 버린다.
        let err = decode(&with_crc(b"raw text")).unwrap_err();
        assert!(matches!(err, Error::Malformed(_)));
    }

    #[test]
    fn packet_decode_rejects_flipped_bit() {
        let mut buf = BytesMut::new();
        let msgs = [msg(Ordered, 0, Bytes::from_static(b"hello"))];
        Msg::encode_packet(&PacketHeader::new(7, 0, 0, 0), &msgs, &mut buf).unwrap();

        // 전송 중 payload의 비트 하나가 바뀌었다.
        let last = buf.len() - 1;
        buf[last] ^= 0b1;
        assert!(matches!(decode(&buf), Err(Error::Malformed(_))));
    }

    #[test]
    fn packet_decode_accepts_only_own_protocol_id() {
        let mut buf = BytesMut::new();
        Msg::encode_packet(&PacketHeader::new(7, 0, 0, 0), &[], &mut buf).unwrap();
        let body = &buf[CRC_LEN..];

        // protocol_id를 앞에 넣고 계산한 crc32를 붙여, 그 id를 쓰는 쪽이 보낸 패킷을 만든다.
        let sent_by = |protocol_id: u64| {
            let mut hasher = crc32fast::Hasher::new();
            hasher.update(&protocol_id.to_be_bytes());
            hasher.update(body);
            [&hasher.finalize().to_be_bytes()[..], body].concat()
        };
        assert!(decode(&sent_by(PROTOCOL_ID)).is_ok());
        // 형식은 같지만 protocol_id가 다른 쪽(다른 프로그램, 이전 버전)이 보낸 패킷
        assert!(matches!(
            decode(&sent_by(PROTOCOL_ID + 1)),
            Err(Error::Malformed(_))
        ));
    }

    #[test]
    fn encode_and_decode_ack_only_packet() {
        let header = PacketHeader::new(7, 125, 125, 8);
        let mut buf = BytesMut::new();

        Msg::encode_packet(&header, &[], &mut buf).unwrap();
        assert_eq!(buf.len(), CRC_LEN + PACKET_HEADER_LEN);
        assert_eq!(decode_packet(&buf), (header, vec![]));
    }

    #[test]
    fn encode_and_decode_batched_messages_round_trip() {
        let header = PacketHeader::new(0x1112_1314_1516_1718, 0x0102, 0x0304, 0x0506_0708);
        let msgs = vec![
            msg(Ordered, 0x0001, Bytes::from_static(b"hello")),
            msg(Unordered, 0x0002, Bytes::new()), // 빈 payload 메시지
            msg(Unreliable, 0, Bytes::from_static(b"world!")),
        ];
        let mut buf = BytesMut::new();

        Msg::encode_packet(&header, &msgs, &mut buf).unwrap();

        #[rustfmt::skip]
        let expected_wire: &[u8] = &[
            // type=0, PacketHeader: token=0x1112131415161718, seq=0x0102, ack=0x0304, ack_bits=0x05060708
            0x00, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18,
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08,
            // msg 1: Ordered, len=7, id=0x0001, "hello"
            0x00, 0x00, 0x07, 0x00, 0x01, b'h', b'e', b'l', b'l', b'o',
            // msg 2: Unordered, len=2, id=0x0002, ""
            0x01, 0x00, 0x02, 0x00, 0x02,
            // msg 3: Unreliable, len=6, "world!" (msg_id를 싣지 않는다)
            0x02, 0x00, 0x06, b'w', b'o', b'r', b'l', b'd', b'!',
        ];
        assert_eq!(&buf[CRC_LEN..], expected_wire); // crc32 뒤의 바이트

        assert_eq!(decode_packet(&buf), (header, msgs));
    }

    #[test]
    fn encode_packet_size_boundary_and_overflow() {
        let header = PacketHeader::new(7, 1, 0, 0);

        // MAX_MESSAGE_LEN 메시지 하나가 패킷 한 개(1200B)를 꽉 채운다.
        let max_msg = vec![msg(Ordered, 10, Bytes::from(vec![0xaa; MAX_MESSAGE_LEN]))];
        let mut buf = BytesMut::new();
        Msg::encode_packet(&header, &max_msg, &mut buf).unwrap();
        assert_eq!(buf.len(), MAX_PACKET_SIZE);
        assert_eq!(
            decode_packet(&buf),
            (PacketHeader::new(7, 1, 0, 0), max_msg)
        );

        // 단일 메시지 최대 크기 + 1 -> InvalidInput, dst 미변경
        let over_single = vec![msg(
            Ordered,
            11,
            Bytes::from(vec![0xbb; MAX_MESSAGE_LEN + 1]),
        )];
        let mut untouched = BytesMut::new();
        let err = Msg::encode_packet(&header, &over_single, &mut untouched).unwrap_err();
        assert!(matches!(err, Error::TooLarge));
        assert!(untouched.is_empty());

        // 다중 메시지 합산이 정확히 MAX_PACKET_SIZE(4 + 17 + (3 + 2 + 584) + (3 + 2 + 585) = 1200)이면 성공
        let exact_batch = vec![
            msg(Ordered, 1, Bytes::from(vec![0x11; 584])),
            msg(Ordered, 2, Bytes::from(vec![0x22; 585])),
        ];
        let mut exact_buf = BytesMut::new();
        Msg::encode_packet(&header, &exact_batch, &mut exact_buf).unwrap();
        assert_eq!(exact_buf.len(), MAX_PACKET_SIZE);

        // 개별 메시지는 한도 이하이지만 합산이 MAX_PACKET_SIZE를 1바이트 초과하면 실패, dst 미변경
        let over_batch = vec![
            msg(Ordered, 1, Bytes::from(vec![0x11; 585])),
            msg(Ordered, 2, Bytes::from(vec![0x22; 585])),
        ];
        let mut untouched_batch = BytesMut::from(&b"keep"[..]);
        let err = Msg::encode_packet(&header, &over_batch, &mut untouched_batch).unwrap_err();
        assert!(matches!(err, Error::TooLarge));
        assert_eq!(&untouched_batch[..], b"keep");
    }

    #[test]
    fn decode_message_rejects_truncated_header() {
        // 남은 바이트가 1..MSG_HEADER_LEN인 경우
        for len in 1..MSG_HEADER_LEN {
            let buf = vec![0u8; len];
            let err = decode_msgs(Bytes::from(buf)).unwrap_err();
            assert!(matches!(err, Error::Malformed("incomplete header")));
        }

        // 정상 메시지 뒤에 잘린 헤더가 붙은 경우
        let trailing_truncated: &[u8] = &[
            0x00, 0x00, 0x04, 0x00, 0x01, b'o', b'k', // 정상 메시지 1개
            0x00, 0x00, // 2바이트만 남은 잘린 헤더
        ];
        let err = decode_msgs(Bytes::copy_from_slice(trailing_truncated)).unwrap_err();
        assert!(matches!(err, Error::Malformed("incomplete header")));
    }

    #[test]
    fn decode_message_rejects_truncated_payload() {
        // len = 7(msg_id 2 + payload 5)인데 채널 바이트가 0바이트 또는 5바이트만 남은 경우
        let missing_all: &[u8] = &[0x00, 0x00, 0x07];
        let err = decode_msgs(Bytes::copy_from_slice(missing_all)).unwrap_err();
        assert!(matches!(err, Error::Malformed("incomplete payload")));

        let partial_payload: &[u8] = &[0x00, 0x00, 0x07, 0x00, 0x01, b'h', b'e', b'l'];
        let err = decode_msgs(Bytes::copy_from_slice(partial_payload)).unwrap_err();
        assert!(matches!(err, Error::Malformed("incomplete payload")));

        // 첫 메시지는 정상이지만 두 번째 메시지의 payload가 잘린 경우
        let second_truncated: &[u8] = &[
            0x00, 0x00, 0x04, 0x00, 0x01, b'h', b'i', // 정상 메시지
            0x00, 0x00, 0x06, 0x00, 0x02, b'a', b'b', // 2바이트 부족
        ];
        let err = decode_msgs(Bytes::copy_from_slice(second_truncated)).unwrap_err();
        assert!(matches!(err, Error::Malformed("incomplete payload")));
    }

    #[test]
    fn decode_message_rejects_msg_id_shorter_than_two_bytes() {
        // msg_id를 싣는 채널인데 len이 2보다 작다. 검사가 없으면 get_u16이 panic한다.
        for short in [&[0x00, 0x00, 0x00][..], &[0x01, 0x00, 0x01, 0xff]] {
            let err = decode_msgs(Bytes::copy_from_slice(short)).unwrap_err();
            assert!(matches!(err, Error::Malformed("missing msg_id")));
        }

        // msg_id를 싣지 않는 Unreliable은 len 0이 빈 메시지다.
        let empty_unreliable = decode_msgs(Bytes::from_static(&[0x02, 0x00, 0x00])).unwrap();
        assert_eq!(empty_unreliable, vec![msg(Unreliable, 0, Bytes::new())]);
    }

    #[test]
    fn decode_message_rejects_unknown_channel() {
        let unknown: &[u8] = &[0x03, 0x00, 0x00];
        let err = decode_msgs(Bytes::copy_from_slice(unknown)).unwrap_err();
        assert!(matches!(err, Error::Malformed(_)));
    }

    #[test]
    fn slice_and_slice_ack_round_trip() {
        // 필드마다 다른 바이트를 두어 순서가 바뀌면 드러나게 한다.
        // slice_id = num_slices - 1이라 짧은 마지막 슬라이스다.
        let slice = with_crc(&[
            SLICE, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x01, 0x02, 0x03, 0x04, 0x03,
            0x05, 0xAA, 0xBB,
        ]);
        assert_eq!(
            decode(&slice).unwrap(),
            Packet::Slice(Slice {
                token: 0x1112_1314_1516_1718,
                chunk_id: 0x0102,
                slice_id: 0x0304,
                num_slices: 0x0305,
                data: Bytes::from_static(&[0xAA, 0xBB]),
            })
        );

        // 슬라이스 0, 2, 9를 받았다. 바이트 안에서 LSB가 앞 슬라이스다.
        let received = [
            true, false, true, false, false, false, false, false, false, true,
        ];
        let slice_ack = with_crc(&[
            SLICE_ACK, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x01, 0x02, 0x05, 0x02,
        ]);
        let Packet::SliceAck {
            token,
            chunk_id,
            received: bits,
        } = decode(&slice_ack).unwrap()
        else {
            panic!("expected slice_ack");
        };
        assert_eq!((token, chunk_id), (0x1112_1314_1516_1718, 0x0102));
        assert!(bits.fits(received.len()));
        assert!(!bits.fits(received.len() + 7));
        for (i, &bit) in received.iter().enumerate() {
            assert_eq!(bits.get(i), bit, "slice {i}");
        }

        // 같은 dst에 이어 쓴다. crc32는 각 패킷의 바이트로만 만든다.
        let mut buf = BytesMut::new();
        Packet::encode_slice(
            0x1112_1314_1516_1718,
            0x0102,
            0x0304,
            0x0305,
            &[0xAA, 0xBB],
            &mut buf,
        );
        assert_eq!(&buf.split()[..], &slice[..]);
        Packet::encode_slice(
            0x1112_1314_1516_1718,
            0x0102,
            0x0304,
            0x0305,
            &[0xAA, 0xBB],
            &mut buf,
        );
        Packet::encode_slice_ack(0x1112_1314_1516_1718, 0x0102, &received, &mut buf);
        assert_eq!(&buf[..], &[&slice[..], &slice_ack[..]].concat()[..]);
    }

    fn slice_packet(slice_id: u16, num_slices: u16, len: usize) -> Vec<u8> {
        let mut buf = BytesMut::new();
        Packet::encode_slice(7, 1, slice_id, num_slices, &vec![0xAB; len], &mut buf);
        buf.to_vec()
    }

    #[test]
    fn slice_decode_bounds() {
        let max = MAX_SLICES as u16;
        let last_len_at_max = MAX_LARGE_LEN - (MAX_SLICES - 1) * SLICE_LEN;
        assert_eq!((SLICE_LEN, MAX_SLICES, last_len_at_max), (1181, 888, 1029));

        for (slice_id, num_slices, len) in [
            (0, 1, 0),                       // 0B 메시지
            (0, 1, SLICE_LEN),               // 꽉 찬 슬라이스 하나
            (0, 2, SLICE_LEN),               // 마지막이 아닌 슬라이스
            (max - 1, max, last_len_at_max), // 1MiB의 마지막 슬라이스
            (max - 2, max, SLICE_LEN),       // 1MiB의 마지막이 아닌 슬라이스
        ] {
            let pkt = slice_packet(slice_id, num_slices, len);
            assert_eq!(pkt.len(), CRC_LEN + SLICE_HEADER_LEN + len);
            assert!(matches!(decode(&pkt), Ok(Packet::Slice(s)) if s.data.len() == len));
        }
        assert_eq!(slice_packet(0, 1, SLICE_LEN).len(), MAX_PACKET_SIZE);

        for (slice_id, num_slices, len, reason) in [
            (0, 0, 0, "bad num_slices"),
            (0, max + 1, SLICE_LEN, "bad num_slices"),
            (1, 1, 0, "slice_id out of range"),
            (0, 2, SLICE_LEN - 1, "bad slice length"),
            (0, 2, SLICE_LEN + 1, "bad slice length"),
            (0, 1, SLICE_LEN + 1, "bad slice length"),
            (max - 1, max, last_len_at_max + 1, "large message too long"),
        ] {
            let err = decode(&slice_packet(slice_id, num_slices, len)).unwrap_err();
            assert!(
                matches!(err, Error::Malformed(r) if r == reason),
                "{slice_id} {num_slices} {len}: {err:?}"
            );
        }

        // 고정 헤더가 1B 모자라면 필드를 읽기 전에 버린다.
        let slice = slice_packet(0, 1, 0);
        let slice_ack = {
            let mut buf = BytesMut::new();
            Packet::encode_slice_ack(7, 1, &[], &mut buf);
            buf.to_vec()
        };
        for pkt in [slice, slice_ack] {
            let short = with_crc(&pkt[CRC_LEN..pkt.len() - 1]);
            assert!(matches!(
                decode(&short),
                Err(Error::Malformed("packet too short"))
            ));
        }
    }

    fn fragment_packet(index: u8, count: u8, len: usize) -> Vec<u8> {
        let mut buf = BytesMut::new();
        Packet::encode_fragment(7, 1, index, count, &vec![0xAB; len], &mut buf);
        buf.to_vec()
    }

    #[test]
    fn fragment_round_trip() {
        // 필드마다 다른 바이트를 두어 순서가 바뀌면 드러나게 한다.
        let mut buf = BytesMut::new();
        Packet::encode_fragment(0x1112_1314_1516_1718, 0x0102, 2, 3, &[0xAA, 0xBB], &mut buf);
        assert_eq!(
            &buf[CRC_LEN..],
            &[
                FRAGMENT, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x01, 0x02, 0x02, 0x03,
                0xAA, 0xBB
            ]
        );
        assert_eq!(
            decode(&buf).unwrap(),
            Packet::Fragment(Fragment {
                token: 0x1112_1314_1516_1718,
                group: 0x0102,
                index: 2,
                count: 3,
                data: Bytes::from_static(&[0xAA, 0xBB]),
            })
        );
    }

    #[test]
    fn fragment_decode_bounds() {
        let max = MAX_FRAGMENTS as u8;
        let last_len_at_max = MAX_FRAGMENT_LEN - (MAX_FRAGMENTS - 1) * FRAGMENT_LEN;
        assert_eq!(
            (FRAGMENT_LEN, MAX_FRAGMENTS, last_len_at_max),
            (1183, 4, 547)
        );

        for (index, count, len) in [
            (0, 1, 0),                       // 0B 메시지
            (0, 1, FRAGMENT_LEN),            // 꽉 찬 조각 하나
            (0, 2, FRAGMENT_LEN),            // 마지막이 아닌 조각
            (max - 1, max, last_len_at_max), // 4KiB의 마지막 조각
        ] {
            let pkt = fragment_packet(index, count, len);
            assert_eq!(pkt.len(), CRC_LEN + FRAGMENT_HEADER_LEN + len);
            assert!(matches!(decode(&pkt), Ok(Packet::Fragment(f)) if f.data.len() == len));
        }
        assert_eq!(fragment_packet(0, 1, FRAGMENT_LEN).len(), MAX_PACKET_SIZE);

        for (index, count, len, reason) in [
            (0, 0, 0, "bad fragment count"),
            (0, max + 1, FRAGMENT_LEN, "bad fragment count"),
            (1, 1, 0, "fragment index out of range"),
            (0, 2, FRAGMENT_LEN - 1, "bad fragment length"),
            (0, 2, FRAGMENT_LEN + 1, "bad fragment length"),
            (0, 1, FRAGMENT_LEN + 1, "bad fragment length"),
            (
                max - 1,
                max,
                last_len_at_max + 1,
                "fragment message too long",
            ),
        ] {
            let err = decode(&fragment_packet(index, count, len)).unwrap_err();
            assert!(
                matches!(err, Error::Malformed(r) if r == reason),
                "{index} {count} {len}: {err:?}"
            );
        }

        // 고정 헤더가 1B 모자라면 필드를 읽기 전에 버린다.
        let pkt = fragment_packet(0, 1, 0);
        let short = with_crc(&pkt[CRC_LEN..pkt.len() - 1]);
        assert!(matches!(
            decode(&short),
            Err(Error::Malformed("packet too short"))
        ));
    }
}
