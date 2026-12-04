/// 방향: b에서 a로
/// true(a > b) -> a가 b보다 양의 방향으로 더 앞으로 가있다
/// false(a < b) -> b가 a보다 양의 방향으로 더 앞으로 가있다.
pub fn seq_gt(a: u16, b: u16) -> bool {
    (a.wrapping_sub(b) as i16) > 0
}

#[cfg(test)]
mod tests {
    use super::seq_gt;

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
}
