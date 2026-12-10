use std::{collections::HashMap, time::Duration};
use x2::proto::{ZoneInfo, ZoneLayout};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Request {
    Split(u32),
    Merge(u32, u32),
}

fn adjacent(a: &ZoneInfo, b: &ZoneInfo) -> bool {
    x2::world::adjacent(
        [a.x_min, a.x_max],
        [a.y_min, a.y_max],
        [b.x_min, b.x_max],
        [b.y_min, b.y_max],
    )
}

fn available(z: &ZoneInfo, layout: &ZoneLayout) -> bool {
    let overlaps = |p: &ZoneInfo| {
        p.x_min < z.x_max && z.x_min < p.x_max && p.y_min < z.y_max && z.y_min < p.y_max
    };
    z.node.is_some()
        && z.until_tick.is_none()
        && !layout.pending.iter().any(overlaps)
        && !layout
            .zones
            .iter()
            .any(|old| old.until_tick == Some(z.from_tick) && overlaps(old))
}

pub(super) type History = HashMap<u32, Vec<(Duration, u32)>>;
// Prometheus는 1초마다 긁는다. 끊긴 표본을 유지 시간으로 세지 않는다.
pub(super) const FRESH: Duration = Duration::from_secs(2);

fn sustained(
    mut a: &[(Duration, u32)],
    mut b: &[(Duration, u32)],
    mut end: Duration,
    start: Duration,
    meets: impl Fn(u32, u32) -> bool,
) -> bool {
    // 두 node의 scrape 시각이 달라도 어느 한쪽이 바뀔 때마다 그때의 합을 본다.
    while let (Some(&(ta, n)), Some(&(tb, m))) = (a.last(), b.last()) {
        if end - ta > FRESH || end - tb > FRESH || !meets(n, m) {
            return false;
        }
        end = ta.max(tb);
        if end <= start {
            return true;
        }
        if ta == end {
            a = &a[..a.len() - 1];
        }
        if tb == end {
            b = &b[..b.len() - 1];
        }
    }
    false
}

struct Attempt {
    sent: Duration,
    rejected: Option<Duration>,
}

pub(super) struct Policy {
    split: u32,
    merge: u32,
    hold: Duration,
    attempted: HashMap<Request, Attempt>,
    inflight: Option<Request>,
}

impl Policy {
    pub(super) fn new(split: u32, merge: u32, hold: Duration) -> Self {
        Self {
            split,
            merge,
            hold,
            attempted: HashMap::new(),
            inflight: None,
        }
    }

    pub(super) fn request_finished(&mut self) {
        self.inflight = None;
    }

    pub(super) fn request_rejected(&mut self, now: Duration) {
        if let Some(request) = self.inflight.take() {
            self.attempted.get_mut(&request).unwrap().rejected = Some(now);
        }
    }

    pub(super) fn layout_changed(&mut self, layout: &ZoneLayout) -> bool {
        let free = |id| {
            layout
                .zones
                .iter()
                .any(|z| z.zone == id && available(z, layout))
        };
        let eligible = |r: &Request| match *r {
            Request::Split(a) => free(a),
            Request::Merge(a, b) => free(a) && free(b),
        };
        self.attempted.retain(|r, _| eligible(r));
        self.inflight.is_some_and(|r| !eligible(&r))
    }

    pub(super) fn decide(
        &mut self,
        now: Duration,
        layout: &ZoneLayout,
        loads: &History,
    ) -> Option<Request> {
        if self.inflight.is_some() {
            return None;
        }
        let start = now.checked_sub(self.hold)?;
        let mut next = None;
        let mut consider = |request| {
            let attempt = self.attempted.get(&request);
            if attempt.and_then(|a| a.rejected).is_some_and(|t| t > start) {
                return;
            }
            let attempted = attempt.map(|a| a.sent);
            if next.is_none_or(|(previous, _)| attempted < previous) {
                next = Some((attempted, request));
            }
        };
        for (i, z) in layout.zones.iter().enumerate() {
            if !available(z, layout) {
                continue;
            }
            let Some(a) = loads.get(&z.zone) else {
                continue;
            };
            if layout.standby_nodes >= 2 && sustained(a, a, now, start, |n, _| n > self.split) {
                consider(Request::Split(z.zone));
            } else if layout.standby_nodes >= 1 && a.last().is_some_and(|&(_, n)| n < self.merge) {
                for other in &layout.zones[i + 1..] {
                    if adjacent(z, other)
                        && available(other, layout)
                        && loads.get(&other.zone).is_some_and(|b| {
                            sustained(a, b, now, start, |n, m| {
                                u64::from(n) + u64::from(m) < u64::from(self.merge)
                            })
                        })
                    {
                        consider(Request::Merge(
                            z.zone.min(other.zone),
                            z.zone.max(other.zone),
                        ));
                    }
                }
            }
        }
        // 거절 답에는 구역 번호가 없어 직전 요청 하나와 짝짓는다.
        let (_, request) = next?;
        self.attempted.insert(
            request,
            Attempt {
                sent: now,
                rejected: None,
            },
        );
        self.inflight = Some(request);
        Some(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(id: u32, x: [f32; 2], y: [f32; 2]) -> ZoneInfo {
        ZoneInfo {
            zone: id,
            node: Some(id),
            x_min: x[0],
            x_max: x[1],
            y_min: y[0],
            y_max: y[1],
            ..Default::default()
        }
    }

    fn series(start: u64, values: &[u32]) -> Vec<(Duration, u32)> {
        values
            .iter()
            .enumerate()
            .map(|(i, &n)| (Duration::from_secs(start + i as u64), n))
            .collect()
    }

    fn rejected_request_waits_for_hold(counts: &[u32], expected: Request) {
        let layout = ZoneLayout {
            zones: counts
                .iter()
                .enumerate()
                .map(|(i, _)| zone(i as u32, [i as f32, (i + 1) as f32], [0., 1.]))
                .collect(),
            standby_nodes: 2,
            ..Default::default()
        };
        let decide = |policy: &mut Policy, t| {
            let loads = counts
                .iter()
                .enumerate()
                .map(|(i, &n)| (i as u32, series(t - 5, &[n; 6])))
                .collect();
            policy.decide(Duration::from_secs(t), &layout, &loads)
        };
        let mut policy = Policy::new(100, 40, Duration::from_secs(5));
        assert_eq!(decide(&mut policy, 5), Some(expected));
        policy.request_rejected(Duration::from_secs(8));
        assert_eq!(decide(&mut policy, 12), None);
        assert_eq!(decide(&mut policy, 13), Some(expected));
    }

    #[test]
    fn rejected_split_waits_for_another_hold() {
        rejected_request_waits_for_hold(&[101], Request::Split(0));
    }

    #[test]
    fn rejected_merge_waits_for_another_hold() {
        rejected_request_waits_for_hold(&[19, 20], Request::Merge(0, 1));
    }

    #[test]
    fn a_rejected_split_does_not_delay_another_zone() {
        let layout = ZoneLayout {
            zones: vec![
                zone(1, [0., 50.], [0., 100.]),
                zone(2, [50., 100.], [0., 100.]),
            ],
            standby_nodes: 2,
            ..Default::default()
        };
        let mut policy = Policy::new(100, 40, Duration::from_secs(5));
        let loads = History::from([(1, series(0, &[101; 6])), (2, series(0, &[101; 6]))]);
        assert_eq!(
            policy.decide(Duration::from_secs(5), &layout, &loads),
            Some(Request::Split(1))
        );
        policy.request_rejected(Duration::from_secs(5));
        assert_eq!(
            policy.decide(Duration::from_secs(6), &layout, &loads),
            Some(Request::Split(2))
        );
    }

    #[test]
    fn layout_is_not_a_reply_on_the_request_connection() {
        let mut policy = Policy::new(256, 115, Duration::ZERO);
        let mut layout = ZoneLayout {
            zones: vec![
                zone(1, [0., 50.], [0., 100.]),
                zone(2, [50., 100.], [0., 100.]),
            ],
            standby_nodes: 2,
            ..Default::default()
        };
        let loads = HashMap::from([(1, series(0, &[270])), (2, series(0, &[270]))]);
        assert_eq!(
            policy.decide(Duration::ZERO, &layout, &loads),
            Some(Request::Split(1))
        );
        // 수동 분할이 먼저 이겼다. 같은 연결에는 아직 Split(1)의 거절이 올 수 있다.
        layout.pending.push(zone(3, [0., 25.], [0., 100.]));
        assert!(policy.layout_changed(&layout));
        assert_eq!(policy.decide(Duration::ZERO, &layout, &loads), None);
        policy.request_finished(); // 새 운영자 연결
        assert_eq!(
            policy.decide(Duration::ZERO, &layout, &loads),
            Some(Request::Split(2))
        );
        assert_eq!(policy.decide(Duration::ZERO, &layout, &loads), None);
    }

    #[test]
    fn a_new_owner_waits_until_the_predecessor_leaves_the_layout() {
        let mut old = zone(1, [0., 100.], [0., 100.]);
        old.until_tick = Some(80);
        let mut new = zone(2, [0., 50.], [0., 100.]);
        new.from_tick = 80;
        let mut layout = ZoneLayout {
            zones: vec![old, new],
            standby_nodes: 2,
            ..Default::default()
        };
        let loads = HashMap::from([(2, series(0, &[270]))]);
        let mut policy = Policy::new(256, 115, Duration::ZERO);
        assert_eq!(policy.decide(Duration::ZERO, &layout, &loads), None);
        layout.zones.remove(0);
        assert_eq!(
            policy.decide(Duration::ZERO, &layout, &loads),
            Some(Request::Split(2))
        );
    }

    #[test]
    fn a_dip_between_decisions_restarts_the_hold() {
        let layout = ZoneLayout {
            zones: vec![zone(7, [0., 100.], [0., 100.])],
            standby_nodes: 2,
            ..Default::default()
        };
        let mut policy = Policy::new(256, 115, Duration::from_secs(5));
        let first = HashMap::from([(7, series(0, &[270]))]);
        assert_eq!(policy.decide(Duration::ZERO, &layout, &first), None);
        let mixed = HashMap::from([(7, series(0, &[270, 270, 240, 270, 270, 270]))]);
        assert_eq!(policy.decide(Duration::from_secs(5), &layout, &mixed), None);
        let high = HashMap::from([(7, series(4, &[270; 7]))]);
        assert_eq!(
            policy.decide(Duration::from_secs(10), &layout, &high),
            Some(Request::Split(7))
        );
    }

    #[test]
    fn split_requires_continuous_overload_and_two_standbys() {
        let mut policy = Policy::new(100, 40, Duration::from_secs(5));
        let mut layout = ZoneLayout {
            zones: vec![zone(7, [0., 100.], [0., 100.])],
            standby_nodes: 2,
            ..Default::default()
        };
        let loads = HashMap::from([(7, series(7, &[101; 7]))]);
        layout.standby_nodes = 1;
        assert_eq!(
            policy.decide(Duration::from_secs(13), &layout, &loads),
            None
        );
        layout.standby_nodes = 2;
        assert_eq!(
            policy.decide(Duration::from_secs(13), &layout, &loads),
            Some(Request::Split(7))
        );
        assert_eq!(
            policy.decide(Duration::from_secs(13), &layout, &loads),
            None
        );
    }

    #[test]
    fn merge_needs_a_complete_shared_edge_and_both_samples_for_the_whole_window() {
        let mut policy = Policy::new(100, 40, Duration::from_secs(5));
        let mut layout = ZoneLayout {
            standby_nodes: 0,
            zones: vec![
                zone(9, [0., 50.], [0., 100.]),
                zone(4, [50., 100.], [0., 100.]),
                zone(2, [100., 110.], [0., 30.]),
            ],
            ..Default::default()
        };
        let now = Duration::from_secs(12);
        let mut loads = HashMap::from([
            (9, series(7, &[20; 6])),
            (4, series(7, &[19; 6])),
            (2, series(7, &[0; 6])),
        ]);
        assert_eq!(policy.decide(now, &layout, &loads), None);
        layout.standby_nodes = 1;
        loads.remove(&4);
        assert_eq!(policy.decide(now, &layout, &loads), None);
        loads.insert(4, series(9, &[19; 4]));
        assert_eq!(policy.decide(now, &layout, &loads), None);
        loads.insert(4, series(7, &[19, 19, 20, 19, 19, 19]));
        assert_eq!(policy.decide(now, &layout, &loads), None);
        loads.insert(4, series(7, &[19; 6]));
        assert_eq!(
            policy.decide(Duration::from_secs(12), &layout, &loads),
            Some(Request::Merge(4, 9))
        );
    }

    #[test]
    fn only_the_affected_zones_wait_for_a_procedure() {
        let mut policy = Policy::new(100, 40, Duration::ZERO);
        let mut layout = ZoneLayout {
            standby_nodes: 2,
            zones: vec![
                zone(1, [0., 50.], [0., 100.]),
                zone(2, [50., 100.], [0., 100.]),
            ],
            ..Default::default()
        };
        let loads = HashMap::from([(1, series(0, &[101])), (2, series(0, &[101]))]);
        assert_eq!(
            policy.decide(Duration::ZERO, &layout, &loads),
            Some(Request::Split(1))
        );
        policy.request_rejected(Duration::ZERO);
        assert_eq!(
            policy.decide(Duration::from_secs(1), &layout, &loads),
            Some(Request::Split(2))
        );
        policy.request_finished();
        layout.pending.push(zone(3, [0., 20.], [0., 100.]));
        policy.layout_changed(&layout);
        assert_eq!(
            policy.decide(Duration::from_secs(2), &layout, &loads),
            Some(Request::Split(2))
        );
        policy.request_finished();
        assert_eq!(
            policy.decide(Duration::from_secs(2), &layout, &loads),
            Some(Request::Split(2))
        );
    }
}
