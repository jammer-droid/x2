use std::{collections::HashMap, time::Duration};
use x2::proto::{ZoneInfo, ZoneLayout};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Request {
    Split(u32),
    Merge(u32, u32),
}

fn adjacent(a: &ZoneInfo, b: &ZoneInfo) -> bool {
    (a.x_min == b.x_min && a.x_max == b.x_max && (a.y_min == b.y_max || b.y_min == a.y_max))
        || (a.y_min == b.y_min && a.y_max == b.y_max && (a.x_min == b.x_max || b.x_min == a.x_max))
}

fn available(z: &ZoneInfo, layout: &ZoneLayout) -> bool {
    z.node.is_some()
        && z.until_tick.is_none()
        && !layout.pending.iter().any(|p| {
            p.x_min < z.x_max && z.x_min < p.x_max && p.y_min < z.y_max && z.y_min < p.y_max
        })
}

struct Window {
    since: Duration,
    attempted: Option<Duration>,
    observed: bool,
}

pub(super) struct Policy {
    split: u32,
    merge: u32,
    hold: Duration,
    windows: HashMap<Request, Window>,
    inflight: Option<Request>,
}

impl Policy {
    pub(super) fn new(split: u32, merge: u32, hold: Duration) -> Self {
        Self {
            split,
            merge,
            hold,
            windows: HashMap::new(),
            inflight: None,
        }
    }

    pub(super) fn rejected(&mut self) {
        self.inflight = None;
    }

    pub(super) fn layout_changed(&mut self, layout: &ZoneLayout) {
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
        self.windows.retain(|r, _| eligible(r));
        self.inflight = self.inflight.filter(eligible);
    }

    pub(super) fn decide(
        &mut self,
        now: Duration,
        layout: &ZoneLayout,
        loads: &HashMap<u32, u32>,
    ) -> Option<Request> {
        let mut next = None;
        let mut observe = |request, needed| {
            let window = self.windows.entry(request).or_insert(Window {
                since: now,
                attempted: None,
                observed: false,
            });
            window.observed = true;
            if now - window.since >= self.hold
                && layout.standby_nodes >= needed
                && next.is_none_or(|(attempted, _)| window.attempted < attempted)
            {
                next = Some((window.attempted, request));
            }
        };
        for (i, z) in layout.zones.iter().enumerate() {
            if !available(z, layout) {
                continue;
            }
            let Some(&n) = loads.get(&z.zone) else {
                continue;
            };
            if n > self.split {
                observe(Request::Split(z.zone), 2);
            } else if n < self.merge {
                for other in &layout.zones[i + 1..] {
                    if adjacent(z, other)
                        && available(other, layout)
                        && loads.get(&other.zone).is_some_and(|m| *m < self.merge - n)
                    {
                        observe(
                            Request::Merge(z.zone.min(other.zone), z.zone.max(other.zone)),
                            1,
                        );
                    }
                }
            }
        }
        self.windows.retain(|_, w| std::mem::take(&mut w.observed));
        if self.inflight.is_some() {
            return None;
        }
        // 거절 답에는 구역 번호가 없어 직전 요청 하나와 짝짓는다.
        let (_, request) = next?;
        self.windows.get_mut(&request).unwrap().attempted = Some(now);
        self.inflight = Some(request);
        Some(request)
    }
}
