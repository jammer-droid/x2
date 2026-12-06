use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};
use metrics::Counter;

use super::ack::RttEstimator;
use super::packet::{Packet, SLICE_LEN, Slice, SliceBits};
use crate::net::Channel;

/// Large만 도는 tick 간격. Data tick과 따로 돈다. 송신 속도는 SLICE_BUDGET × SLICE_LEN / LARGE_TICK이다.
pub const LARGE_TICK: Duration = Duration::from_millis(10);
/// 보내는 중에 tick 한 번이 쓰는 송신 예산. 송신 커서가 전진하는 칸 수이자 보내는 SLICE 수의 상한이다.
const SLICE_BUDGET: usize = 32;
/// 보낼 chunk가 없는 tick마다 SLICE_BUDGET씩 쌓는 credit의 상한. 쉬다가 시작한 chunk의 첫 tick은
/// 쌓인 만큼(최대 BURST_CAP개) 한 번에 보낸다.
const BURST_CAP: usize = 128;
/// poll 한 번에 ack 커서가 전진하는 칸 수. 한 바퀴(n / ACK_BUDGET tick)가 rto보다 길면
/// 이미 받은 슬라이스를 다시 보낸다.
const ACK_BUDGET: usize = 256;
// Data와 같은 값에서 시작한다. 샘플에는 tick 지연(수신 측 ack 대기, ack 커서 반영)이 들어간다.
const INITIAL_RTO: Duration = Duration::from_millis(150);
const MIN_RTO: Duration = Duration::from_millis(50);
const MAX_RTO: Duration = Duration::from_secs(1);

/// Large 메시지 파이프라인. 메시지 하나(chunk)를 SLICE_LEN씩 나눠 SLICE로 보내고,
/// 받는 쪽은 tick마다 지금까지 받은 슬라이스 전체를 SLICE_ACK 하나로 답한다.
/// 슬라이스 송신, SLICE_ACK 송신과 반영은 모두 poll(tick)에서만 한다.
/// Data 파이프라인의 seq와 ack를 쓰지 않는다. 연결(token, timeout)은 Peer가 같이 쓴다.
/// 재시도 상한이 없다. 상대가 살아 있는데 ack만 오지 않으면 계속 보내고, 죽은 상대는 peer timeout이 끊는다.
/// 한 번에 chunk 하나만 보내서, 큰 메시지 여러 개는 chunk 사이에 최소 1 RTT를 쉬고 하나씩 나간다.
pub struct LargeLink {
    send: ChunkSender,
    recv: ChunkReceiver,
}

impl LargeLink {
    pub fn new(retransmits: Counter) -> Self {
        Self {
            send: ChunkSender {
                queue: VecDeque::new(),
                current: None,
                next_chunk_id: 0,
                rtt: RttEstimator::new(INITIAL_RTO, MIN_RTO, MAX_RTO),
                credit: 0,
                retransmits,
            },
            recv: ChunkReceiver {
                chunk_id: 0,
                buf: BytesMut::new(),
                received: Vec::new(),
                num_received: 0,
                ack_pending: false,
            },
        }
    }

    pub fn enqueue(&mut self, payload: Bytes) {
        self.send.queue.push_back(payload);
    }

    /// tick마다 부른다.
    /// 받는 쪽: 지난 poll 뒤로 슬라이스를 받았으면 SLICE_ACK 하나를 buf에 쓰고 out에 넣는다.
    /// 보내는 쪽: ack 커서가 ACK_BUDGET칸 전진하며 마지막 SLICE_ACK을 반영하고, 모두 ack되면 chunk를 끝낸다.
    /// 송신 커서가 SLICE_BUDGET칸 전진하며 ack되지 않았고 보낸 적이 없거나 마지막 전송에서 rto가 지난
    /// 슬라이스를 SLICE로 쓴다. 두 커서 모두 끝에 닿으면 처음으로 돈다.
    /// rto는 이 링크가 SLICE_ACK으로 잰 RTT에서 나온다. tick에서 한 번만 보낸 슬라이스가 ack되면
    /// 그중 가장 오래 기다린 값 하나를 샘플로 넣는다.
    /// 보내던 chunk가 없으면 큐에서 다음 메시지를 꺼낸다.
    /// 이번 poll에서 보내던 chunk가 모두 ack되었으면 true다.
    pub fn poll(
        &mut self,
        now: Instant,
        token: u64,
        buf: &mut BytesMut,
        out: &mut Vec<Bytes>,
    ) -> bool {
        let r = &mut self.recv;

        // SLICE_ACK를 보내야 하는 상황
        if r.ack_pending {
            r.ack_pending = false;
            // num_received가 0이면 가장 최근 chunk 수신을 완료한 상황
            let chunk_id = if r.num_received == 0 {
                r.chunk_id.wrapping_sub(1)
            } else {
                r.chunk_id
            };
            // received는 다음 chunk를 시작할 때 false로 초기화 됨
            Packet::encode_slice_ack(token, chunk_id, &r.received, buf);
            out.push(buf.split().freeze());
        }

        // ChunkSender
        let send = &mut self.send;
        // 보낼 chunk가 없던 tick에만 credit을 쌓는다. 보내는 중에는 tick마다 SLICE_BUDGET이고 남은 몫은 버린다.
        send.credit = if send.current.is_none() {
            (send.credit + SLICE_BUDGET).min(BURST_CAP)
        } else {
            SLICE_BUDGET
        };
        let mut acked = false;
        if let Some(s) = &mut send.current
            && let Some(bits) = &s.latest
        {
            // SliceBits를 false → true 한 방향으로만 바꾼다. (늦게 온 예전 ack는 결과에 영향을 주지 않는다.)
            let num_slices = s.acked.len();
            // 이번 tick에 처음 ack된, 한 번만 보낸 슬라이스 중 가장 큰 RTT. 재전송한 슬라이스는 어느 전송의 ack인지 몰라 뺀다.
            let mut sample: Option<Duration> = None;
            for _ in 0..ACK_BUDGET.min(num_slices) {
                let i = s.ack_cursor;
                s.ack_cursor = (i + 1) % num_slices;
                if !s.acked[i] && bits.get(i) {
                    s.acked[i] = true;
                    s.num_acked += 1;
                    if !s.resent[i]
                        && let Some(at) = s.last_sent[i]
                    {
                        let rtt = now.duration_since(at);
                        sample = Some(sample.map_or(rtt, |max| max.max(rtt)));
                    }
                }
            }
            if let Some(rtt) = sample {
                send.rtt.update(rtt);
            }
            // 현재 chunk 수신 완료 확인
            if s.num_acked == num_slices {
                send.current = None;
                acked = true;
            }
        }

        // Sending이 없으면 만든다.
        if send.current.is_none() {
            let Some(payload) = send.queue.pop_front() else {
                return acked;
            };
            // 0B 메시지도 빈 슬라이스 하나로 보낸다.
            let num_slices = payload.len().div_ceil(SLICE_LEN).max(1);
            send.current = Some(Sending {
                chunk_id: send.next_chunk_id,
                payload,
                acked: vec![false; num_slices],
                num_acked: 0,
                last_sent: vec![None; num_slices],
                resent: vec![false; num_slices],
                cursor: 0,
                ack_cursor: 0,
                latest: None,
            });
            send.next_chunk_id = send.next_chunk_id.wrapping_add(1);
        }
        let rto = send.rtt.rto();
        let Some(s) = &mut send.current else {
            return acked;
        };
        let num_slices = s.acked.len();
        // slice ack를 확인해 재전송이 필요한 슬라이스를 재전송. 커서는 credit만큼 전진하고, 보낸 만큼 credit을 쓴다.
        for _ in 0..send.credit.min(num_slices) {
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
            if s.last_sent[i].is_some() {
                s.resent[i] = true;
                send.retransmits.increment(1);
            }
            s.last_sent[i] = Some(now);
            send.credit -= 1;
        }
        acked
    }

    /// 보내는 chunk의 ack만 남긴다. 지난 chunk의 ack와 길이가 맞지 않는 ack는 버린다.
    /// SLICE_ACK은 받은 슬라이스 전체를 싣고 오므로 마지막 것 하나만 두고 poll이 반영한다.
    pub fn on_slice_ack(&mut self, chunk_id: u16, received: SliceBits) {
        let Some(s) = self
            .send
            .current
            .as_mut()
            .filter(|s| s.chunk_id == chunk_id)
        else {
            return;
        };
        if !received.fits(s.acked.len()) {
            return;
        }
        s.latest = Some(received);
    }

    /// 슬라이스를 받아 버퍼에 쓰고, 다음 poll이 SLICE_ACK을 보내도록 표시한다. 다 모인 메시지는 payloads에 넣는다.
    pub fn receive_slice(&mut self, slice: &Slice, payloads: &mut Vec<(Channel, Bytes)>) {
        let r = &mut self.recv;
        let num_slices = slice.num_slices as usize;

        // 현재 chunk 이전의 chunk slice가 들어온 경우(curr = N, slice.chunk_id = N-1)
        if slice.chunk_id == r.chunk_id.wrapping_sub(1) {
            // 수신측은 chunk N을 받아야 하는데, 아직 어떤 슬라이스도 못 받은 상태
            if r.num_received == 0 && r.received.len() == num_slices {
                r.ack_pending = true; // chunk N-1 완료에 대한 SLICE_ACK를 전송.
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
        // 중복이어도 답한다. 보내는 쪽이 앞 ack를 잃었을 수 있다.
        r.ack_pending = true;
        if r.num_received == num_slices {
            payloads.push((Channel::Large, std::mem::take(&mut r.buf).freeze()));
            r.chunk_id = r.chunk_id.wrapping_add(1);
            r.num_received = 0;
        }
    }
}

struct ChunkSender {
    queue: VecDeque<Bytes>,   // 기다리는 큰 메시지
    current: Option<Sending>, // in-flight 1개
    next_chunk_id: u16,
    rtt: RttEstimator, // chunk를 넘어 유지한다
    credit: usize,     // 이번 tick에 보낼 수 있는 SLICE 수
    retransmits: Counter,
}

struct Sending {
    chunk_id: u16,
    payload: Bytes,
    acked: Vec<bool>,
    num_acked: usize,
    last_sent: Vec<Option<Instant>>,
    resent: Vec<bool>,         // 두 번 이상 보낸 슬라이스. RTT 샘플에서 뺀다
    cursor: usize,             // 송신 커서: poll이 다음에 볼 슬라이스
    ack_cursor: usize,         // ack 커서: poll이 다음에 latest에서 반영할 슬라이스
    latest: Option<SliceBits>, // 수신 측의 최신 ack 상태
}

struct ChunkReceiver {
    chunk_id: u16,       // 지금 기다리는 chunk
    buf: BytesMut,       // slice_id * SLICE_LEN 위치에 쓴다
    received: Vec<bool>, // chunk를 끝낸 뒤에는 다음 chunk가 시작될 때까지 모두 true로 남는다
    num_received: usize,
    ack_pending: bool, // 지난 tick 이후 슬라이스를 받으니, 이번 tick에 SLICE_ACK를 보내는지 여부
}
