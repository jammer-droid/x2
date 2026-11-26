use bytes::{Buf, BufMut, BytesMut};
use std::io::{self, Error, ErrorKind};

pub const HEADER_LEN: usize = 4;
pub const MAX_FRAME_LEN: usize = 1024 * 1024;

/// buf 앞에서 frame 하나를 떼어 내 payload를 돌려준다.
/// 아직 모자라면 buf를 건드리지 않고 Ok(None), 길이가 MAX_FRAME_LEN을 넘으면 InvalidData.
pub fn decode(buf: &mut BytesMut) -> io::Result<Option<BytesMut>> {
    // 1. 헤더 4바이트 확인
    if buf.len() < HEADER_LEN {
        return Ok(None);
    }

    // 2. 페이로드 크기 확인
    let payload_len = (&buf[..HEADER_LEN]).get_u32() as usize;
    if payload_len > MAX_FRAME_LEN {
        return Err(Error::new(ErrorKind::InvalidData, "frame too large"));
    }
    if buf.len() < HEADER_LEN + payload_len {
        return Ok(None);
    }

    // 3. 읽기
    buf.advance(HEADER_LEN);
    Ok(Some(buf.split_to(payload_len)))
}

/// payload를 [u32 길이, big-endian][payload]로 dst 뒤에 붙인다.
/// payload가 MAX_FRAME_LEN을 넘으면 dst를 건드리지 않고 InvalidInput.
pub fn encode(payload: &[u8], dst: &mut BytesMut) -> io::Result<()> {
    // 1. payload 길이 검사
    if payload.len() > MAX_FRAME_LEN {
        return Err(Error::new(ErrorKind::InvalidInput, "frame too large"));
    }
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| Error::new(ErrorKind::InvalidInput, "frame too large"))?;

    // 2. 쓰기
    dst.reserve(HEADER_LEN + payload.len());
    dst.put_u32(payload_len); // header
    dst.extend_from_slice(payload); // payload

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_frames_in_one_buffer() {
        let mut buf = BytesMut::new();

        for i in 1..=100 {
            encode(format!("msg-{i}").as_bytes(), &mut buf).unwrap();
        }

        for i in 1..=100 {
            let payload = decode(&mut buf).unwrap().unwrap();
            assert_eq!(payload, format!("msg-{i}").as_bytes());
        }

        assert!(decode(&mut buf).unwrap().is_none());
        assert!(buf.is_empty());
    }

    #[test]
    fn split_frame_waits_without_consuming() {
        let mut buf = BytesMut::new();

        // partial header bytes
        buf.extend_from_slice(&[0, 0]);
        let mut buf_len = buf.len();

        assert!(decode(&mut buf).unwrap().is_none());
        assert_eq!(buf.len(), buf_len);

        // header complete, partial payload
        buf.extend_from_slice(&[0, 5]);
        buf.extend_from_slice(b"Hel");
        buf_len = buf.len();

        assert!(decode(&mut buf).unwrap().is_none());
        assert_eq!(buf.len(), buf_len);

        buf.extend_from_slice(b"lo");

        assert_eq!(&decode(&mut buf).unwrap().unwrap()[..], b"Hello");
        assert!(buf.is_empty());
    }

    #[test]
    fn coalesced_frames() {
        let mut buf = BytesMut::new();

        // [5][Hello]
        buf.put_u32(5);
        buf.extend_from_slice(b"Hello");

        // [5][World]
        buf.put_u32(5);
        buf.extend_from_slice(b"World");

        assert_eq!(&decode(&mut buf).unwrap().unwrap()[..], b"Hello");
        assert_eq!(&decode(&mut buf).unwrap().unwrap()[..], b"World");
        assert!(decode(&mut buf).unwrap().is_none());
        assert!(buf.is_empty());
    }

    #[test]
    fn partial_send_in_payload() {
        let mut buf = BytesMut::new();

        buf.put_u32(10);
        buf.extend_from_slice(b"Hello");
        let buf_len = buf.len();

        assert!(decode(&mut buf).unwrap().is_none());
        assert_eq!(buf.len(), buf_len);
    }

    #[test]
    fn partial_send_in_header() {
        let mut buf = BytesMut::new();

        buf.extend_from_slice(&[0, 0]);
        let buf_len = buf.len();

        assert!(decode(&mut buf).unwrap().is_none());
        assert_eq!(buf.len(), buf_len);
    }

    #[test]
    fn over_max_frame_len() {
        let mut buf = BytesMut::new();

        buf.put_u32(u32::MAX);

        let err = decode(&mut buf).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn decode_len_at_max_waits() {
        let mut buf = BytesMut::new();

        buf.put_u32(MAX_FRAME_LEN as u32);

        assert!(decode(&mut buf).unwrap().is_none());
        assert_eq!(buf.len(), HEADER_LEN);
    }

    #[test]
    fn decode_len_over_max_is_error() {
        let mut buf = BytesMut::new();

        buf.put_u32(MAX_FRAME_LEN as u32 + 1);

        let err = decode(&mut buf).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
    }

    #[test]
    fn encode_rejects_oversized_payload_without_writing() {
        let mut dst = BytesMut::new();
        let payload = vec![0u8; MAX_FRAME_LEN + 1];

        let err = encode(&payload, &mut dst).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(dst.is_empty());
    }

    #[test]
    fn encode_accepts_max_payload() {
        let mut buf = BytesMut::new();
        let payload = vec![0u8; MAX_FRAME_LEN];

        encode(&payload, &mut buf).unwrap();

        let decoded = decode(&mut buf).unwrap().unwrap();
        assert_eq!(decoded.len(), MAX_FRAME_LEN);
        assert!(buf.is_empty());
    }

    #[test]
    fn empty_payload_round_trips() {
        let mut buf = BytesMut::new();

        encode(b"", &mut buf).unwrap();

        let decoded = decode(&mut buf).unwrap().unwrap();
        assert!(decoded.is_empty());
        assert!(buf.is_empty());
    }
}
