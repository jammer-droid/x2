//! 구역 배치와 구역별 소유 node, 그리고 소유 node를 바꾸는 절차(join, 이양, docs/adr/0010).
//! 소켓과 시계를 쓰지 않는다. hub의 run이 이벤트와 시각을 넣고, 돌려받은 것을 보낸다.

use serde::Deserialize;
use x2::SIM_TICK;
use x2::error::{Error, Result};
use x2::net::PeerId;
use x2::world::{WORLD_MAX, within};

// sim tick 하나의 길이(µs). 시각(µs)과 tick을 오갈 때 쓴다.
const TICK_US: u64 = SIM_TICK.as_micros() as u64;
// 소유를 바꾸는 tick의 여유는 잰 RTT의 이만큼이다. ZoneOwner(Ordered)의 편도 0.5 RTT에 재전송 한 번의 대기(RTO = 2 × RTT)를 더했다.
const RTT_FACTOR: u64 = 3;
// 잰 RTT가 이보다 짧아도 이 값으로 본다(µs). localhost의 RTT(수 ms)는 tick보다 훨씬 짧지만, node는 ZoneOwner를 tick 시작에만 반영하고
// tick 위상도 hub와 조금 어긋나 여유가 tick 한두 개로 줄어든다.
const MIN_RTT: u64 = TICK_US;

/// 구역 하나. x와 y 범위를 가진 직사각형이다(docs/adr/0016).
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Zone {
    pub x: [f32; 2], // a 이상 b 미만. b가 WORLD_MAX면 그것도 포함한다.
    pub y: [f32; 2], // x와 같다.
}

/// 구역 하나의 소유. tick < from_tick이면 prev, tick ≥ from_tick이면 node가 권한 node다.
#[derive(Default)]
struct Owner {
    prev: Option<PeerId>,
    node: Option<PeerId>,
    from_tick: u64,
}

/// 진행 중인 join. node가 Welcome을 모두 받으면 waiting에 Probe 회신을 기다릴 node를 채운다.
struct Joining {
    node: PeerId,         // join을 하려고 하는 대상 node
    waiting: Vec<PeerId>, // Probe를 하기 위한 node 목록
    max_rtt: u64,         // 지금까지 돌아온 회신의 가장 큰 RTT(µs)
}

/// 정해진 소유 변경. hub는 ZoneOwner로 모든 node에 알린다.
pub struct Handoff {
    pub zone: u32,
    pub from: Option<PeerId>, // 옛 소유 node. 처음 맡는 구역이면 None
    pub to: PeerId,
    pub from_tick: u64,
    pub rtt: u64, // T를 정한 RTT(µs)
}

pub struct Zones {
    zones: Vec<Zone>,              // 구역 번후 → 구역 정보
    owners: Vec<Owner>,            // 구역 번호 → 소유
    joining: Vec<Option<Joining>>, // 구역 번호 → 진행 중인 join
}

/// join을 거절한 이유
#[derive(Debug, PartialEq)]
pub enum Rejected {
    NoSuchZone,
    /// 다른 node의 join이 진행 중이다.
    Joining,
    /// 정해진 소유 변경의 from_tick 전이다.
    HandingOff {
        from_tick: u64,
    },
}

impl Zones {
    /// 구역 배치가 월드(x와 y 모두 0부터 WORLD_MAX)를 빈틈과 겹침 없이 덮어야 한다.
    /// 구역이 모두 월드 안에 있고 서로 겹치지 않으면, 넓이의 합이 월드의 넓이와 같을 때 빈틈이 없다.
    pub fn new(zones: Vec<Zone>) -> Result<Self> {
        let overlaps = |p: [f32; 2], q: [f32; 2]| p[0] < q[1] && q[0] < p[1];
        let mut area = 0.0;
        for (i, zone) in zones.iter().enumerate() {
            for (axis, [a, b]) in [("x", zone.x), ("y", zone.y)] {
                if !(0.0 <= a && a < b && b <= WORLD_MAX) {
                    return Err(Error::Config(format!(
                        "zones[{i}].{axis} = [{a}, {b}]: must start at 0 or later, end after it, and end by WORLD_MAX {WORLD_MAX}"
                    )));
                }
            }
            if let Some(j) = zones[..i]
                .iter()
                .position(|other| overlaps(other.x, zone.x) && overlaps(other.y, zone.y))
            {
                return Err(Error::Config(format!("zones[{j}] and zones[{i}] overlap")));
            }
            area += f64::from(zone.x[1] - zone.x[0]) * f64::from(zone.y[1] - zone.y[0]);
        }
        let world = f64::from(WORLD_MAX) * f64::from(WORLD_MAX);
        if area != world {
            return Err(Error::Config(format!(
                "zones cover {area} of the world's {world}"
            )));
        }
        Ok(Self {
            owners: zones.iter().map(|_| Owner::default()).collect(),
            joining: zones.iter().map(|_| None).collect(),
            zones,
        })
    }

    /// (x, y)를 담은 구역 번호. 월드 밖의 점은 마지막 구역으로 본다.
    pub fn zone_of(&self, x: f32, y: f32) -> usize {
        self.zones
            .iter()
            .position(|z| within(z.x, x) && within(z.y, y))
            .unwrap_or(self.zones.len() - 1)
    }

    /// tick에 구역 zone의 entity를 움직이는 node
    pub fn authority(&self, zone: usize, tick: u64) -> Option<PeerId> {
        let owner = &self.owners[zone];
        if tick >= owner.from_tick {
            owner.node
        } else {
            owner.prev
        }
    }

    /// 구역 zone에 가장 최근에 정해진 소유 node. from_tick 전이어도 돌려준다.
    pub fn owner(&self, zone: usize) -> Option<PeerId> {
        self.owners[zone].node
    }

    /// node가 now(µs)에 구역 zone으로 join했다. Welcome에 실을 범위를 돌려준다.
    pub fn join(&mut self, node: PeerId, zone: u32, now: u64) -> Result<Zone, Rejected> {
        let range = *self.zones.get(zone as usize).ok_or(Rejected::NoSuchZone)?;
        // 소유 변경은 구역마다 한 번에 하나다. 진행 중인 join을 덮어쓰면 그 join이 끝나지 않고,
        // from_tick 전에 다음 소유 변경을 정하면 약속한 from_tick보다 먼저 권한 node가 바뀐다.
        let slot = &mut self.joining[zone as usize];
        if slot.is_some() {
            return Err(Rejected::Joining);
        }
        let from_tick = self.owners[zone as usize].from_tick;
        if now / TICK_US < from_tick {
            return Err(Rejected::HandingOff { from_tick });
        }
        *slot = Some(Joining {
            node,
            waiting: Vec::new(),
            max_rtt: 0,
        });
        Ok(range)
    }

    /// node가 Welcome을 모두 받았을 때 호출한다.
    /// 권한 이양을 위한 Probe를 보낼 node 목록을 찾아 반환한다.(join을 하는 node도 waiting에 포함)
    pub fn large_acked(&mut self, node: PeerId) -> &[PeerId] {
        let found = self
            .joining
            .iter_mut()
            .zip(&self.owners) // (Option<Joining>, Owner)
            .find_map(|(j, owner)| {
                Some((
                    j.as_mut()
                        // 1. 해당 구역의 첫 owner가 되는 경우, 2. join을 통해 새로운 owner가 되는 경우
                        // 모두 waiting은 비어 있어야 한다.
                        .filter(|j| j.node == node && j.waiting.is_empty())?,
                    owner,
                ))
            });
        let Some((j, owner)) = found else {
            return &[];
        };
        j.waiting.extend(std::iter::once(node).chain(owner.node));
        &j.waiting
    }

    /// node가 hub_time(µs)에 보낸 Probe를 now(µs)에 돌려받았다. 그 join이 기다리던 회신이 다 모이면 소유를 바꾸고 Handoff를 돌려준다.
    pub fn probe_returned(&mut self, node: PeerId, hub_time: u64, now: u64) -> Option<Handoff> {
        // 회신한 node가 속한 join을 찾는다.
        // None이면 기다리지 않는 회신 or 이미 끝난 join의 늦은 회신
        let (zone, j) = self
            .joining
            .iter_mut()
            .enumerate()
            .find_map(|(z, j)| Some((z, j.as_mut().filter(|j| j.waiting.contains(&node))?)))?;

        // 회신을 받았으니 waiting에서 node를 제거
        j.waiting.retain(|p| *p != node);

        // 최대 RTT를 사용해 네트워크 지연이 발생해도 from_tick 안에 ZoneOwner를 전달할 수 있게 한다.
        j.max_rtt = j.max_rtt.max(now - hub_time);

        // waiting이 아직 남아 있으면 probe를 더 진행해야 한다.
        if !j.waiting.is_empty() {
            return None;
        }

        // probe 회신이 모두 모였으면 T를 계산해 handoff 반환
        let (to, rtt) = (j.node, j.max_rtt);
        self.joining[zone] = None; // probe 완료 이후 joining을 None으로
        Some(self.hand_off(zone, to, rtt, now))
    }

    /// node가 끊겼다. 맡던 구역의 entity는 새 소유 node가 생길 때까지 멈춘다.
    /// Probe 회신을 기다리던 node면 그 회신은 오지 않으므로 기다리지 않고, 남은 회신이 없으면 now(µs)에 소유를 바꾸고 Handoff를 돌려준다.
    pub fn left(&mut self, node: PeerId, now: u64) -> Option<Handoff> {
        for owner in &mut self.owners {
            if owner.node == Some(node) {
                owner.node = None;
            }
            if owner.prev == Some(node) {
                owner.prev = None;
            }
        }
        let mut ended = None;
        for (zone, slot) in self.joining.iter_mut().enumerate() {
            let Some(j) = slot else { continue };
            if j.node == node {
                *slot = None;
            } else if j.waiting.contains(&node) {
                j.waiting.retain(|p| *p != node);
                // 비워진 채 남기면 large_acked가 아직 Probe를 보내지 않은 join으로 본다. 그 자리에서 끝낸다.
                if j.waiting.is_empty() {
                    ended = Some((zone, j.node, j.max_rtt));
                    *slot = None;
                }
            }
        }
        let (zone, to, rtt) = ended?;
        Some(self.hand_off(zone, to, rtt, now))
    }

    /// 구역 zone의 소유를 to로 바꾼다. from_tick은 now(µs)와 rtt(µs)로 정한다(docs/adr/0010).
    fn hand_off(&mut self, zone: usize, to: PeerId, rtt: u64, now: u64) -> Handoff {
        let from_tick = now / TICK_US + 1 + (RTT_FACTOR * rtt.max(MIN_RTT)).div_ceil(TICK_US);
        let owner = &mut self.owners[zone];
        *owner = Owner {
            prev: owner.node,
            node: Some(to),
            from_tick,
        };
        Handoff {
            zone: zone as u32,
            from: owner.prev,
            to,
            from_tick,
            rtt,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    fn peer(port: u16) -> PeerId {
        PeerId::Udp(SocketAddr::from(([127, 0, 0, 1], port)))
    }

    fn one_zone() -> Zones {
        Zones::new(vec![Zone {
            x: [0.0, WORLD_MAX],
            y: [0.0, WORLD_MAX],
        }])
        .unwrap()
    }

    /// 월드를 x와 y의 가운데에서 나눈 2×2. 구역 번호는 아래 왼쪽, 아래 오른쪽, 위 왼쪽, 위 오른쪽 순이다.
    fn grid() -> Vec<Zone> {
        let (low, high) = ([0.0, 500.0], [500.0, WORLD_MAX]);
        vec![
            Zone { x: low, y: low },
            Zone { x: high, y: low },
            Zone { x: low, y: high },
            Zone { x: high, y: high },
        ]
    }

    #[test]
    fn zone_of_reads_both_axes_and_includes_the_far_edges_of_the_world() {
        let zones = Zones::new(grid()).unwrap();

        assert_eq!(zones.zone_of(499.9, 499.9), 0);
        assert_eq!(zones.zone_of(500.0, 499.9), 1);
        assert_eq!(zones.zone_of(499.9, 500.0), 2);
        assert_eq!(zones.zone_of(500.0, 500.0), 3);
        assert_eq!(zones.zone_of(WORLD_MAX, 0.0), 1);
        assert_eq!(zones.zone_of(0.0, WORLD_MAX), 2);
        assert_eq!(zones.zone_of(WORLD_MAX, WORLD_MAX), 3);
    }

    #[test]
    fn layout_with_a_gap_or_an_overlap_is_rejected() {
        let mut gap = grid();
        gap.pop();
        assert!(Zones::new(gap).is_err());

        let mut overlap = grid();
        overlap[3].x = [400.0, WORLD_MAX];
        assert!(Zones::new(overlap).is_err());
    }

    /// node가 구역 0으로 join하고, `all_replied`로 정해진 소유 변경을 돌려준다.
    fn handoff(zones: &mut Zones, node: PeerId, now: u64) -> Handoff {
        zones.join(node, 0, now).unwrap();
        all_replied(zones, node, now)
    }

    /// join한 node가 Welcome을 모두 받고, Probe를 받은 node가 모두 now(µs)에 회신한다. 그렇게 정해진 소유 변경을 돌려준다.
    fn all_replied(zones: &mut Zones, node: PeerId, now: u64) -> Handoff {
        let waiting = zones.large_acked(node).to_vec();
        waiting
            .into_iter()
            .filter_map(|p| zones.probe_returned(p, now, now))
            .last()
            .unwrap()
    }

    #[test]
    fn owner_is_the_new_node_before_from_tick() {
        let mut zones = one_zone();
        let (a, b) = (peer(1), peer(2));
        let first = handoff(&mut zones, a, 0);
        let h = handoff(&mut zones, b, first.from_tick * TICK_US);

        // 이양이 정해졌고 from_tick 전이다. 움직이는 것은 옛 소유 node, spawn을 받는 것은 새 소유 node다.
        assert_eq!(zones.authority(0, h.from_tick - 1), Some(a));
        assert_eq!(zones.authority(0, h.from_tick), Some(b));
        assert_eq!(zones.owner(0), Some(b));
    }

    #[test]
    fn handoff_ends_on_the_new_node_reply_after_the_old_owner_left() {
        let mut zones = one_zone();
        let (a, b) = (peer(1), peer(2));
        let first = handoff(&mut zones, a, 0);
        let now = first.from_tick * TICK_US;
        zones.join(b, 0, now).unwrap();
        zones.large_acked(b);

        assert!(zones.left(a, now).is_none());
        let h = zones.probe_returned(b, now, now).unwrap();

        assert_eq!(h.to, b);
        assert_eq!(zones.authority(0, h.from_tick), Some(b));
    }

    #[test]
    fn handoff_ends_when_the_old_owner_leaves_after_the_new_node_replied() {
        let mut zones = one_zone();
        let (a, b) = (peer(1), peer(2));
        let first = handoff(&mut zones, a, 0);
        let now = first.from_tick * TICK_US;
        zones.join(b, 0, now).unwrap();
        zones.large_acked(b);
        assert!(zones.probe_returned(b, now, now).is_none());

        let h = zones.left(a, now).unwrap();

        assert_eq!(h.to, b);
        assert_eq!(zones.authority(0, h.from_tick), Some(b));
    }

    #[test]
    fn old_owner_keeps_the_zone_when_the_joining_node_leaves() {
        let mut zones = one_zone();
        let (a, b) = (peer(1), peer(2));
        let first = handoff(&mut zones, a, 0);
        let now = first.from_tick * TICK_US;
        zones.join(b, 0, now).unwrap();
        zones.large_acked(b);
        assert!(zones.probe_returned(a, now, now).is_none());

        assert!(zones.left(b, now).is_none());
        assert!(zones.probe_returned(b, now, now).is_none());

        assert_eq!(zones.authority(0, first.from_tick + 1000), Some(a));
        assert_eq!(zones.owner(0), Some(a));
    }

    #[test]
    fn join_to_a_zone_with_a_join_in_progress_is_rejected() {
        let mut zones = one_zone();
        let (a, b, c) = (peer(1), peer(2), peer(3));
        let first = handoff(&mut zones, a, 0);
        let now = first.from_tick * TICK_US;
        zones.join(b, 0, now).unwrap();

        assert_eq!(zones.join(c, 0, now), Err(Rejected::Joining));

        // 앞 join은 덮어쓰이지 않고 그대로 끝난다.
        assert!(zones.large_acked(c).is_empty());
        let h = all_replied(&mut zones, b, now);
        assert_eq!((h.from, h.to), (Some(a), b));
        assert_eq!(zones.authority(0, h.from_tick), Some(b));
    }

    #[test]
    fn join_after_a_decided_handoff_is_rejected_until_its_from_tick() {
        let mut zones = one_zone();
        let (a, b, c) = (peer(1), peer(2), peer(3));
        let first = handoff(&mut zones, a, 0);
        let h = handoff(&mut zones, b, first.from_tick * TICK_US);

        assert_eq!(
            zones.join(c, 0, h.from_tick * TICK_US - 1),
            Err(Rejected::HandingOff {
                from_tick: h.from_tick
            })
        );
        assert!(zones.join(c, 0, h.from_tick * TICK_US).is_ok());
    }
}
