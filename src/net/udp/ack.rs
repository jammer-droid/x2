use std::time::Duration;

use crate::util::seq_gt;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
