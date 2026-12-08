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
