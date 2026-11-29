use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};

use super::packet::{Packet, SLICE_LEN, Slice, SliceBits};

/// poll 한 번에 커서가 전진하는 칸 수. 한 번에 보내는 SLICE 수의 상한이다.
const SLICE_BUDGET: usize = 64;

/// Large 메시지 파이프라인. 메시지 하나(chunk)를 SLICE_LEN씩 나눠 SLICE로 보내고,
/// 받는 쪽은 SLICE마다 지금까지 받은 슬라이스 전체를 SLICE_ACK으로 답한다.
/// Data 파이프라인의 seq와 ack를 쓰지 않는다. 연결(token, timeout)은 Peer가 같이 쓴다.
pub struct LargeLink {
    send: ChunkSender,
    recv: ChunkReceiver,
}

impl LargeLink {
    pub fn new() -> Self {
        Self {
            send: ChunkSender {
                queue: VecDeque::new(),
                current: None,
                next_chunk_id: 0,
            },
            recv: ChunkReceiver {
                chunk_id: 0,
                buf: BytesMut::new(),
                received: Vec::new(),
                num_received: 0,
            },
        }
    }

    pub fn enqueue(&mut self, payload: Bytes) {
        self.send.queue.push_back(payload);
    }

    /// 커서가 SLICE_BUDGET칸 전진하며 그 칸만 본다. ack되지 않았고, 보낸 적이 없거나
    /// 마지막 전송에서 rto가 지난 슬라이스를 buf에 SLICE로 쓰고 out에 넣는다. 끝에 닿으면 처음으로 돈다.
    /// 보내던 chunk가 없으면 큐에서 다음 메시지를 꺼낸다.
    pub fn poll(
        &mut self,
        now: Instant,
        rto: Duration,
        token: u64,
        buf: &mut BytesMut,
        out: &mut Vec<Bytes>,
    ) {
        let send = &mut self.send;
        if send.current.is_none() {
            let Some(payload) = send.queue.pop_front() else {
                return;
            };
            // 0B 메시지도 빈 슬라이스 하나로 보낸다.
            let num_slices = payload.len().div_ceil(SLICE_LEN).max(1);
            send.current = Some(Sending {
                chunk_id: send.next_chunk_id,
                payload,
                acked: vec![false; num_slices],
                num_acked: 0,
                last_sent: vec![None; num_slices],
                cursor: 0,
                ack_cursor: 0,
            });
            send.next_chunk_id = send.next_chunk_id.wrapping_add(1);
        }
        let Some(s) = &mut send.current else {
            return;
        };
        let num_slices = s.acked.len();
        // TODO: 전송해야 하는 데이터가 많은 경우에는 초기 burst로 보상
        for _ in 0..SLICE_BUDGET.min(num_slices) {
            let i = s.cursor;
            s.cursor = (i + 1) % num_slices;
            if s.acked[i] || s.last_sent[i].is_some_and(|at| now.duration_since(at) < rto) {
                continue;
            }
            let start = i * SLICE_LEN;
            let end = (start + SLICE_LEN).min(s.payload.len());
            Packet::encode_slice(
                token,
                s.chunk_id,
                i as u16,
                num_slices as u16,
                &s.payload[start..end],
                buf,
            );
            out.push(buf.split().freeze());
            s.last_sent[i] = Some(now);
        }
    }

    /// 보내는 chunk의 ack만 받는다. 지난 chunk의 ack와 길이가 맞지 않는 ack는 버린다.
    /// ack_cursor가 SLICE_BUDGET칸 전진하며 그 칸만 반영한다. SLICE_ACK은 받은 슬라이스 전체를 싣고 오므로
    /// 지나친 칸은 커서가 한 바퀴 돌아 다음 ack에서 반영된다.
    /// 모든 슬라이스가 ack되면 chunk를 끝내고 true를 돌려준다. 다음 메시지는 다음 poll이 꺼낸다.
    pub fn on_slice_ack(&mut self, chunk_id: u16, received: &SliceBits) -> bool {
        let send = &mut self.send;
        let Some(s) = send.current.as_mut().filter(|s| s.chunk_id == chunk_id) else {
            return false;
        };
        if !received.fits(s.acked.len()) {
            return false;
        }
        // false → true 한 방향으로만 바꾼다. 늦게 온 옛 ack가 받은 슬라이스를 지우지 않는다.
        let num_slices = s.acked.len();
        for _ in 0..SLICE_BUDGET.min(num_slices) {
            let i = s.ack_cursor;
            s.ack_cursor = (i + 1) % num_slices;
            if !s.acked[i] && received.get(i) {
                s.acked[i] = true;
                s.num_acked += 1;
            }
        }
        if s.num_acked < num_slices {
            return false;
        }
        send.current = None;
        true
    }

    /// 슬라이스를 받아 SLICE_ACK을 buf에 쓰고 out에 넣는다. 다 모인 메시지는 payloads에 넣는다.
    pub fn receive_slice(
        &mut self,
        slice: &Slice,
        buf: &mut BytesMut,
        out: &mut Vec<Bytes>,
        payloads: &mut Vec<Bytes>,
    ) {
        let r = &mut self.recv;
        let num_slices = slice.num_slices as usize;

        // 현재 chunk 이전의 chunk slice가 들어온 경우(curr = N, slice.chunk_id = N-1)
        if slice.chunk_id == r.chunk_id.wrapping_sub(1) {
            // 수신측은 chunk N을 받아야 하는데, 아직 어떤 슬라이스도 못 받은 상태
            // chunk N-1을 모두 받은 상태라서 num_slices와 같으면 N-1 완료 패킷을 보낸다.
            if r.num_received == 0 && r.received.len() == num_slices {
                Packet::encode_slice_ack(slice.token, slice.chunk_id, &r.received, buf);
                out.push(buf.split().freeze());
            }
            // 다음 chunk가 시작됐으면 보내는 쪽은 이미 앞 chunk를 끝낸 것이라 답하지 않는다.
            return;
        }
        if slice.chunk_id != r.chunk_id {
            return;
        }
        if r.num_received == 0 {
            // 기다리던 chunk의 첫 슬라이스. 마지막 슬라이스가 오면 그 길이에 맞춰 줄인다.
            r.received.clear();
            r.received.resize(num_slices, false);
            r.buf.clear();
            r.buf.resize(num_slices * SLICE_LEN, 0);
        } else if r.received.len() != num_slices {
            // 같은 chunk인데 num_slices가 다르다. 버퍼 밖에 쓰지 않도록 버린다.
            return;
        }
        let i = slice.slice_id as usize;
        if !r.received[i] {
            let start = i * SLICE_LEN;
            r.buf[start..start + slice.data.len()].copy_from_slice(&slice.data);
            if i == num_slices - 1 {
                r.buf.truncate(start + slice.data.len());
            }
            r.received[i] = true;
            r.num_received += 1;
        }
        Packet::encode_slice_ack(slice.token, r.chunk_id, &r.received, buf);
        out.push(buf.split().freeze());
        if r.num_received == num_slices {
            payloads.push(std::mem::take(&mut r.buf).freeze());
            r.chunk_id = r.chunk_id.wrapping_add(1);
            r.num_received = 0;
        }
    }
}

struct ChunkSender {
    queue: VecDeque<Bytes>,   // 기다리는 큰 메시지
    current: Option<Sending>, // in-flight 1개
    next_chunk_id: u16,
}

struct Sending {
    chunk_id: u16,
    payload: Bytes,
    acked: Vec<bool>,
    num_acked: usize,
    last_sent: Vec<Option<Instant>>,
    cursor: usize, // poll이 다음에 볼 슬라이스
    ack_cursor: usize, // on_slice_ack이 다음에 볼 슬라이스
}

struct ChunkReceiver {
    chunk_id: u16,       // 지금 기다리는 chunk
    buf: BytesMut,       // slice_id * SLICE_LEN 위치에 쓴다
    received: Vec<bool>, // chunk를 끝낸 뒤에는 다음 chunk가 시작될 때까지 모두 true로 남는다
    num_received: usize,
}
