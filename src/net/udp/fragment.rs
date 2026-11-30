use std::collections::VecDeque;

use bytes::{Bytes, BytesMut};

use super::packet::{FRAGMENT_LEN, Fragment, Packet};
use crate::net::Channel;

/// Fragment 메시지 파이프라인. 메시지 하나(group)를 FRAGMENT_LEN씩 나눠 FRAGMENT로 보낸다.
/// ack와 재전송이 없다. 조각 하나만 잃어도 그 메시지는 오지 않는다.
/// 받는 쪽은 group 하나만 모으고, 더 새 group의 조각이 오면 하던 것을 버린다.
pub struct FragmentLink {
    queue: VecDeque<Bytes>,
    next_group: u16,
    recv: Option<Assembling>,
}

impl FragmentLink {
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            next_group: 0,
            recv: None,
        }
    }

    pub fn enqueue(&mut self, payload: Bytes) {
        self.queue.push_back(payload);
    }

    /// Data tick과 앱의 flush에서 부른다. 기다리던 메시지를 모두 조각으로 나눠 buf에 쓰고 out에 넣는다.
    pub fn poll(&mut self, token: u64, buf: &mut BytesMut, out: &mut Vec<Bytes>) {
        for payload in self.queue.drain(..) {
            // 0B 메시지도 빈 조각 하나로 보낸다.
            let count = payload.len().div_ceil(FRAGMENT_LEN).max(1);
            for index in 0..count {
                let start = index * FRAGMENT_LEN;
                let end = (start + FRAGMENT_LEN).min(payload.len());
                Packet::encode_fragment(
                    token,
                    self.next_group,
                    index as u8,
                    count as u8,
                    &payload[start..end],
                    buf,
                );
                out.push(buf.split().freeze());
            }
            self.next_group = self.next_group.wrapping_add(1);
        }
    }

    /// 조각을 모으고, group의 조각이 다 모이면 메시지를 out에 넣는다.
    pub fn receive(&mut self, frag: &Fragment, out: &mut Vec<(Channel, Bytes)>) {
        let r = match self.recv.take() {
            // 최신 group 일치
            Some(r) if r.group == frag.group => r,
            // 과거 group은 무시
            Some(r) if (frag.group.wrapping_sub(r.group) as i16) < 0 => {
                // take한 recv 복구
                self.recv = Some(r);
                return;
            }
            // fragment 신규
            _ => Assembling {
                group: frag.group,
                buf: BytesMut::zeroed(frag.count as usize * FRAGMENT_LEN),
                received: vec![false; frag.count as usize],
                num_received: 0,
            },
        };
        let r = self.recv.insert(r); // Assembling 갱신

        let count = r.received.len();
        let i = frag.index as usize;
        // 같은 group인데 count가 다르면 버린다. 이미 받은 조각(복제된 datagram)도 버린다.
        if frag.count as usize != count || r.received[i] {
            return;
        }
        r.received[i] = true;
        r.num_received += 1;
        let start = i * FRAGMENT_LEN;
        r.buf[start..start + frag.data.len()].copy_from_slice(&frag.data);
        if i == count - 1 {
            // 마지막 조각이면 남는 공간 정리
            r.buf.truncate(start + frag.data.len());
        }
        // 끝낸 뒤에도 received는 두어, 늦게 온 같은 group의 조각을 이미 받은 것으로 버린다.
        if r.num_received == count {
            out.push((Channel::Fragment, std::mem::take(&mut r.buf).freeze()));
        }
    }
}

struct Assembling {
    group: u16,
    buf: BytesMut, // index * FRAGMENT_LEN 위치에 쓴다
    received: Vec<bool>,
    num_received: usize,
}
