//! 구역 배치와 구역별 소유 node, 그리고 구역 배치와 소유 node를 tick 번호 하나에서 바꾸는 절차(분할, 병합, node 교체, docs/adr/0010).
//! 소켓과 시계를 쓰지 않는다. hub의 run이 이벤트와 시각을 넣고, 돌려받은 것을 보낸다.

use std::collections::VecDeque;
use std::ops::RangeInclusive;

use serde::Deserialize;
use x2::SIM_TICK;
use x2::error::{Error, Result};
use x2::net::PeerId;
use x2::world::{self, WORLD_MAX, within};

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

impl Zone {
    /// (x, y)가 이 구역 안인가
    pub fn contains(&self, x: f32, y: f32) -> bool {
        within(self.x, x) && within(self.y, y)
    }

    /// (x, y)가 이 구역+halo 안인가
    pub fn reaches(&self, x: f32, y: f32, halo: f32) -> bool {
        world::reaches(self.x, self.y, halo, x, y)
    }
}

/// 구역 하나의 소유. tick < from_tick이면 prev, tick ≥ from_tick이면 node가 권한 node다.
#[derive(Default)]
struct Owner {
    prev: Option<PeerId>,
    node: Option<PeerId>,
    from_tick: u64,
}

/// 구역 번호 하나의 구역. born ≤ tick < dies인 tick의 구역 배치에 든다.
struct Slot {
    zone: Zone,
    born: Option<u64>, // 구역 배치에 드는 첫 tick. 생길 구역이면 None이다.
    dies: Option<u64>, // 구역 배치에서 빠지는 첫 tick
    owner: Owner,
}

impl Slot {
    /// ticks 중 어느 tick의 구역 배치에 드는가
    fn in_layout(&self, ticks: RangeInclusive<u64>) -> bool {
        self.born.is_some_and(|b| b <= *ticks.end()) && self.dies.is_none_or(|d| *ticks.start() < d)
    }
}

/// 가장 최근에 정해진 구역 배치를 가리키는 tick. 정해진 구역은 모두 이 tick 전에 생기고, 없어지기로 정해진 구역은 이 tick 전에 없어진다.
const LATEST: u64 = u64::MAX;

/// 절차의 새 구역 하나와 배정된 node
struct Incoming {
    zone: usize,
    node: Option<PeerId>,
    welcomed: bool, // node가 Welcome을 모두 받았다.
}

/// 옛 구역들을 새 구역들로 바꾸는 절차. node 교체는 옛 구역과 새 구역이 같은 구역 하나다.
/// 새 node가 모두 Welcome을 받으면 waiting에 Probe 회신을 기다릴 node를 채운다.
struct Procedure {
    old: Vec<usize>,
    new: Vec<Incoming>,
    waiting: Vec<PeerId>,
    max_rtt: u64, // 지금까지 돌아온 회신의 가장 큰 RTT(µs)
}

impl Procedure {
    fn new(old: Vec<usize>, new: impl IntoIterator<Item = usize>) -> Self {
        Self {
            old,
            new: new
                .into_iter()
                .map(|zone| Incoming {
                    zone,
                    node: None,
                    welcomed: false,
                })
                .collect(),
            waiting: Vec::new(),
            max_rtt: 0,
        }
    }

    fn holds(&self, zone: usize) -> bool {
        self.old.contains(&zone) || self.new.iter().any(|n| n.zone == zone)
    }
}

/// 정해진 소유 변경. 옛 구역은 from_tick부터 새 구역으로 바뀐다. node 교체는 옛 구역과 새 구역이 같다.
/// hub는 ZoneOwner로 모든 node에 알린다.
pub struct Handoff {
    pub old: Vec<(u32, Option<PeerId>)>, // 옛 구역과 그 소유 node
    pub new: Vec<(u32, PeerId)>,         // 새 구역과 소유 node
    pub gone: Vec<u32>,                  // from_tick부터 없어지는 옛 구역. node 교체에서는 비었다.
    pub from_tick: u64,
    pub rtt: u64, // T를 정한 RTT(µs)
}

/// node가 끊긴 결과
pub enum Left {
    /// 기다리던 Probe 회신이 다 모여 소유 변경이 정해졌다.
    Handoff(Handoff),
    /// 대기 node가 줄었거나 가장 최근 구역 배치의 소유 node가 끊겼다.
    /// 없어지기로 정해진 구역만 맡던 node는 여기에 들지 않는다. 그 node가 끝나며 끊긴 것을 hub가 시계 오차로 T 전에 받을 수 있고, 그 구역은 T에 어차피 없어진다.
    LayoutChanged,
    /// 클라이언트에 알릴 것이 없다.
    Unchanged,
}

/// 구역 배치에 든 구역 하나
pub struct LayoutZone {
    pub zone: u32,
    pub range: Zone,
    pub node: Option<PeerId>,
    pub from_tick: u64, // 이 tick부터 range와 node가 맞다. 가장 최근에 정해진 소유 변경의 tick이다.
    pub until_tick: Option<u64>, // 이 tick부터 구역 배치에서 빠진다.
}

/// 분할 선의 축. x면 세로선, y면 가로선이다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Axis {
    X,
    Y,
}

/// 받은 분할 요청. 생길 구역 둘은 좌표가 작은 쪽부터다.
pub struct Cut {
    pub axis: Axis,
    pub at: f32,            // 선의 좌표
    pub counts: [usize; 2], // 조각마다 요청한 순간의 entity 수
    pub zones: [(u32, Zone); 2],
}

pub struct Zones {
    slots: Vec<Slot>, // 구역 번호 → 구역. 없어진 구역도 남겨 번호를 다시 쓰지 않는다.
    standby: VecDeque<PeerId>,
    procedures: Vec<Procedure>,
    halo: f32, // halo의 폭
}

/// 요청을 받지 않은 이유
#[derive(Debug, PartialEq)]
pub enum Rejected {
    NoSuchZone,
    NotEnoughStandby,
    /// 그 구역이 든 소유 변경 절차가 진행 중이다.
    InProcedure,
    /// 정해진 소유 변경의 from_tick 전이다.
    HandingOff {
        from_tick: u64,
    },
    /// 분할할 구역의 entity가 둘보다 적다.
    TooFewEntities,
    /// 두 축 모두 entity를 반으로 가르는 선이 구역 안에 없다.
    NoLine,
    SameZone,
    /// 두 구역이 한 변을 통째로 맞대지 않았다.
    NotAdjacent,
}

impl Zones {
    /// 구역 배치가 월드(x와 y 모두 0부터 WORLD_MAX)를 빈틈과 겹침 없이 덮어야 한다.
    /// 구역이 모두 월드 안에 있고 서로 겹치지 않으면, 넓이의 합이 월드의 넓이와 같을 때 빈틈이 없다.
    /// 분할과 병합은 덮음을 지키므로 바꿀 때마다 다시 검사하지 않는다.
    pub fn new(zones: Vec<Zone>, halo: f32) -> Result<Self> {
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
            slots: zones
                .into_iter()
                .map(|zone| Slot {
                    zone,
                    born: Some(0),
                    dies: None,
                    owner: Owner::default(),
                })
                .collect(),
            standby: VecDeque::new(),
            procedures: Vec::new(),
            halo,
        })
    }

    /// halo의 폭
    pub fn halo(&self) -> f32 {
        self.halo
    }

    /// 가장 최근에 정해진 구역 배치에서 (x, y)를 담은 구역 번호. 소유 변경이 정해졌으면 from_tick 전이어도 새 구역 배치다.
    pub fn zone_of(&self, x: f32, y: f32) -> u32 {
        self.zone_at(x, y, LATEST)
    }

    /// tick의 구역 배치에서 (x, y)를 담은 구역 번호. 월드 밖의 점은 마지막 구역으로 본다.
    pub fn zone_at(&self, x: f32, y: f32, tick: u64) -> u32 {
        let live = |s: &Slot| s.in_layout(tick..=tick);
        self.slots
            .iter()
            .position(|s| live(s) && s.zone.contains(x, y))
            .or_else(|| self.slots.iter().rposition(live))
            .expect("the layout covers the world") as u32
    }

    /// tick에 구역 zone의 entity를 움직이는 node
    pub fn authority(&self, zone: u32, tick: u64) -> Option<PeerId> {
        let slot = &self.slots[zone as usize];
        if !slot.in_layout(tick..=tick) {
            None
        } else if tick >= slot.owner.from_tick {
            slot.owner.node
        } else {
            slot.owner.prev
        }
    }

    /// 구역 zone에 가장 최근에 정해진 소유 node. from_tick 전이어도 돌려준다.
    pub fn owner(&self, zone: u32) -> Option<PeerId> {
        self.slots[zone as usize].owner.node
    }

    /// tick에 (x, y)의 Update를 받을 node. 구역+halo가 (x, y)를 담는 구역마다 그 소유 node와 그 구역으로 join 중인 node다(docs/adr/0022).
    /// 소유 변경이 정해졌으면 from_tick 전까지 옛 소유 node와 새 소유 node가 함께 받는다. join 중인 node는 from_tick 전부터 받아 이어 움직인다(docs/adr/0010).
    pub fn receivers(&self, x: f32, y: f32, tick: u64) -> impl Iterator<Item = PeerId> + '_ {
        let owners = self
            .slots
            .iter()
            .filter(move |s| s.in_layout(tick..=LATEST) && s.zone.reaches(x, y, self.halo))
            .flat_map(move |s| {
                [
                    s.owner.node,
                    s.owner.prev.filter(|_| tick < s.owner.from_tick),
                ]
            })
            .flatten();
        let joining = self
            .procedures
            .iter()
            .flat_map(|p| &p.new)
            .filter(move |n| self.slots[n.zone].zone.reaches(x, y, self.halo))
            .filter_map(|n| n.node);
        owners.chain(joining)
    }

    /// tick에 끝나지 않은 구역, 곧 tick이나 그 뒤의 구역 배치에 드는 구역마다 그 구역의 LayoutZone
    pub fn layout(&self, tick: u64) -> impl Iterator<Item = LayoutZone> {
        self.slots
            .iter()
            .enumerate()
            .filter(move |(_, s)| s.in_layout(tick..=LATEST))
            .map(|(i, s)| LayoutZone {
                zone: i as u32,
                range: s.zone,
                node: s.owner.node,
                from_tick: s.owner.from_tick,
                until_tick: s.dies,
            })
    }

    /// 아직 구역 배치에 들지 않은 생길 구역마다 (구역 번호, 범위)
    pub fn pending(&self) -> impl Iterator<Item = (u32, Zone)> {
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.born.is_none())
            .map(|(i, s)| (i as u32, s.zone))
    }

    /// 구역 zone이 now(µs)에 소유 변경을 받을 수 있으면 그 slot 색인을 돌려준다.
    /// 소유 변경은 구역마다 한 번에 하나다. 진행 중인 절차를 덮어쓰면 그 절차가 끝나지 않고,
    /// from_tick 전에 다음 소유 변경을 정하면 약속한 from_tick보다 먼저 권한 node가 바뀐다.
    fn changeable(&self, zone: u32, now: u64) -> Result<usize, Rejected> {
        let z = zone as usize;
        let slot = self.slots.get(z).ok_or(Rejected::NoSuchZone)?;
        if self.procedures.iter().any(|p| p.holds(z)) {
            return Err(Rejected::InProcedure);
        }
        let tick = now / TICK_US;
        match slot.dies {
            Some(from_tick) if tick < from_tick => Err(Rejected::HandingOff { from_tick }),
            Some(_) => Err(Rejected::NoSuchZone),
            None if tick < slot.owner.from_tick => Err(Rejected::HandingOff {
                from_tick: slot.owner.from_tick,
            }),
            None => Ok(z),
        }
    }

    /// 생길 구역을 하나 더하고 그 번호를 돌려준다. 번호는 지금까지 매긴 번호의 다음이다.
    fn add(&mut self, zone: Zone) -> usize {
        self.slots.push(Slot {
            zone,
            born: None,
            dies: None,
            owner: Owner::default(),
        });
        self.slots.len() - 1
    }

    /// Join을 마친 node는 구역을 받을 때까지 붙은 순서대로 기다린다.
    pub fn join(&mut self, node: PeerId) {
        self.standby.push_back(node);
    }

    pub fn standby_count(&self) -> u32 {
        self.standby.len() as u32
    }

    /// 진행 중인 절차를 먼저 채우고, 그 밖의 빈 구역은 작은 번호부터 맡긴다.
    pub fn assign(&mut self, now: u64) -> Option<(PeerId, u32, Zone)> {
        let &node = self.standby.front()?;
        let zone = if let Some(n) = self
            .procedures
            .iter_mut()
            .flat_map(|p| &mut p.new)
            .find(|n| n.node.is_none())
        {
            n.node = Some(node);
            n.zone
        } else {
            let (z, _) = self
                .unowned()
                .find(|(_, s)| s.owner.from_tick <= now / TICK_US)?;
            let mut p = Procedure::new(vec![z], [z]);
            p.new[0].node = Some(node);
            self.procedures.push(p);
            z
        };
        self.standby.pop_front();
        Some((node, zone as u32, self.slots[zone].zone))
    }

    pub fn next_assignment_time(&self) -> Option<u64> {
        self.standby.front()?;
        self.unowned()
            .map(|(_, s)| s.owner.from_tick * TICK_US)
            .min()
    }

    /// 대기 node를 기다리는 자리 수. 진행 중인 절차에서 node가 없는 새 구역과, 절차 밖에서 소유 node가 없는 구역이다.
    pub fn vacancies(&self) -> u32 {
        let new = self
            .procedures
            .iter()
            .flat_map(|p| &p.new)
            .filter(|n| n.node.is_none())
            .count();
        (new + self.unowned().count()) as u32
    }

    /// 절차 밖에서 가장 최근 구역 배치의 소유 node가 없는 구역
    fn unowned(&self) -> impl Iterator<Item = (usize, &Slot)> {
        self.slots.iter().enumerate().filter(|(z, s)| {
            s.in_layout(LATEST..=LATEST)
                && s.owner.node.is_none()
                && !self.procedures.iter().any(|p| p.holds(*z))
        })
    }

    pub fn replace(&mut self, zone: u32, now: u64) -> Result<(), Rejected> {
        let z = self.changeable(zone, now)?;
        if self.standby.is_empty() {
            return Err(Rejected::NotEnoughStandby);
        }
        self.procedures.push(Procedure::new(vec![z], [z]));
        Ok(())
    }

    /// 구역 zone을 now(µs)에 둘로 나누기를 요청받았다. positions는 entity의 위치이고, 구역 안의 것만 본다.
    /// 축마다 위치의 중앙값을 지나는 선을 후보로 두고, 위치가 더 넓게 퍼진 축(같으면 x)의 선으로 자른다.
    /// 선은 가운데 두 값 lo 초과 hi 이하이고 선 위의 entity는 큰 쪽 조각에 들어, 두 조각의 entity 수는 많아야 하나 차이 난다.
    pub fn split(
        &mut self,
        zone: u32,
        positions: impl IntoIterator<Item = (f32, f32)>,
        now: u64,
    ) -> Result<Cut, Rejected> {
        let z = self.changeable(zone, now)?;
        if self.standby.len() < 2 {
            return Err(Rejected::NotEnoughStandby);
        }
        let range = self.slots[z].zone;
        let (mut xs, mut ys): (Vec<f32>, Vec<f32>) = positions
            .into_iter()
            .filter(|&(x, y)| range.contains(x, y))
            .unzip();
        let n = xs.len();
        if n < 2 {
            return Err(Rejected::TooFewEntities);
        }
        // 축 하나의 (퍼짐, 선). 가운데 두 값이 같거나 선이 범위의 끝에 닿으면 후보가 아니다.
        let line = |v: &mut Vec<f32>, [a, b]: [f32; 2]| {
            v.sort_by(f32::total_cmp);
            let (lo, hi) = (v[n / 2 - 1], v[n / 2]);
            // 이웃한 두 f32의 가운데는 lo로 반올림될 수 있다. 그러면 lo의 entity가 큰 쪽으로 가므로 선을 lo 위로 올린다.
            let at = ((lo + hi) / 2.0).max(lo.next_up());
            (lo < hi && a < at && at < b).then_some((v[n - 1] - v[0], at))
        };
        let (axis, at, sorted) = match (line(&mut xs, range.x), line(&mut ys, range.y)) {
            (Some((sx, _)), Some((sy, at))) if sy > sx => (Axis::Y, at, &ys),
            (Some((_, at)), _) => (Axis::X, at, &xs),
            (None, Some((_, at))) => (Axis::Y, at, &ys),
            (None, None) => return Err(Rejected::NoLine),
        };
        let below = sorted.partition_point(|&p| p < at);
        let pieces = match axis {
            Axis::X => [
                Zone {
                    x: [range.x[0], at],
                    ..range
                },
                Zone {
                    x: [at, range.x[1]],
                    ..range
                },
            ],
            Axis::Y => [
                Zone {
                    y: [range.y[0], at],
                    ..range
                },
                Zone {
                    y: [at, range.y[1]],
                    ..range
                },
            ],
        };
        let zones = pieces.map(|piece| (self.add(piece) as u32, piece));
        self.procedures
            .push(Procedure::new(vec![z], zones.map(|(z, _)| z as usize)));
        Ok(Cut {
            axis,
            at,
            counts: [below, n - below],
            zones,
        })
    }

    /// 구역 a와 b를 now(µs)에 하나로 합치기를 요청받았다. 합친 결과가 직사각형인, 한 변을 통째로 맞댄 둘만 받는다.
    /// 경계는 설정에서 읽었거나 분할에서 두 조각에 같이 들어간 값이라 맞댐을 좌표의 같음으로 본다.
    pub fn merge(&mut self, a: u32, b: u32, now: u64) -> Result<(u32, Zone), Rejected> {
        if a == b {
            return Err(Rejected::SameZone);
        }
        let (slot_a, slot_b) = (self.changeable(a, now)?, self.changeable(b, now)?);
        let (range_a, range_b) = (self.slots[slot_a].zone, self.slots[slot_b].zone);
        let touch = |u: [f32; 2], v: [f32; 2]| u[1] == v[0] || v[1] == u[0];
        if !(range_a.y == range_b.y && touch(range_a.x, range_b.x)
            || range_a.x == range_b.x && touch(range_a.y, range_b.y))
        {
            return Err(Rejected::NotAdjacent);
        }
        if self.standby.is_empty() {
            return Err(Rejected::NotEnoughStandby);
        }
        let span = |u: [f32; 2], v: [f32; 2]| [u[0].min(v[0]), u[1].max(v[1])];
        let merged = Zone {
            x: span(range_a.x, range_b.x),
            y: span(range_a.y, range_b.y),
        };
        let z = self.add(merged);
        self.procedures
            .push(Procedure::new(vec![slot_a, slot_b], [z]));
        Ok((z as u32, merged))
    }

    /// node가 Welcome을 모두 받았을 때 호출한다.
    /// 그 절차의 새 node가 모두 받았으면, Probe를 보낼 node(새 node와 옛 구역의 소유 node)를 돌려준다.
    pub fn large_acked(&mut self, node: PeerId) -> &[PeerId] {
        let Some(p) = self
            .procedures
            .iter_mut()
            .find(|p| p.new.iter().any(|n| n.node == Some(node) && !n.welcomed))
        else {
            return &[];
        };
        for n in &mut p.new {
            n.welcomed |= n.node == Some(node);
        }
        if !p.new.iter().all(|n| n.welcomed) {
            return &[];
        }
        p.waiting = p
            .new
            .iter()
            .filter_map(|n| n.node)
            .chain(p.old.iter().filter_map(|&z| self.slots[z].owner.node))
            .collect();
        &p.waiting
    }

    /// node가 hub_time(µs)에 보낸 Probe를 now(µs)에 돌려받았다. 그 절차가 기다리던 회신이 다 모이면 소유를 바꾸고 Handoff를 돌려준다.
    /// 기다리지 않는 회신이나 이미 끝난 절차의 늦은 회신이면 None이다.
    pub fn probe_returned(&mut self, node: PeerId, hub_time: u64, now: u64) -> Option<Handoff> {
        let i = self
            .procedures
            .iter()
            .position(|p| p.waiting.contains(&node))?;
        let p = &mut self.procedures[i];
        p.waiting.retain(|q| *q != node);
        // 가장 큰 RTT를 써서 네트워크 지연이 있어도 from_tick 안에 ZoneOwner가 닿게 한다.
        p.max_rtt = p.max_rtt.max(now - hub_time);
        if !p.waiting.is_empty() {
            return None;
        }
        Some(self.decide(i, now))
    }

    /// node가 끊겼다. 맡던 구역의 entity는 새 소유 node가 생길 때까지 멈춘다.
    /// 구역을 받던 node면 같은 구역을 다음 대기 node에 정해 준다.
    /// Probe 회신을 기다리던 옛 소유 node면 그 회신은 오지 않으므로 기다리지 않고, 남은 회신이 없으면 now(µs)에 소유를 바꾼다.
    pub fn left(&mut self, node: PeerId, now: u64) -> Left {
        let before = self.standby.len();
        self.standby.retain(|&p| p != node);
        let mut changed = before != self.standby.len();
        for slot in &mut self.slots {
            let live = slot.in_layout(LATEST..=LATEST);
            let owner = &mut slot.owner;
            if owner.node == Some(node) {
                owner.node = None;
                changed |= live;
            }
            if owner.prev == Some(node) {
                owner.prev = None;
            }
        }
        // 옛 node와 배정받던 node가 모두 없으면 이 구역도 다른 빈 구역과 번호순으로 배정한다.
        self.procedures.retain(|p| {
            !matches!(p.new.as_slice(), [n] if p.old == [n.zone]
                && self.slots[n.zone].owner.node.is_none()
                && (n.node.is_none() || n.node == Some(node)))
        });
        let mut ended = None;
        for (i, p) in self.procedures.iter_mut().enumerate() {
            if let Some(n) = p.new.iter_mut().find(|n| n.node == Some(node)) {
                n.node = None;
                n.welcomed = false;
                p.waiting.clear();
                p.max_rtt = 0;
            } else if p.waiting.contains(&node) {
                p.waiting.retain(|q| *q != node);
                if p.waiting.is_empty() {
                    ended = Some(i);
                }
            }
        }
        match ended {
            Some(i) => Left::Handoff(self.decide(i, now)),
            None if changed => Left::LayoutChanged,
            None => Left::Unchanged,
        }
    }

    /// 절차 i를 끝내고 소유를 바꾼다. from_tick은 now(µs)와 그 절차의 RTT로 정한다(docs/adr/0010).
    /// 옛 구역은 from_tick부터 구역 배치에서 빠지고 새 구역이 든다. node 교체는 같은 구역의 소유 node만 바뀐다.
    fn decide(&mut self, i: usize, now: u64) -> Handoff {
        let p = self.procedures.swap_remove(i);
        let rtt = p.max_rtt;
        let from_tick = now / TICK_US + 1 + (RTT_FACTOR * rtt.max(MIN_RTT)).div_ceil(TICK_US);
        let old = p
            .old
            .iter()
            .map(|&z| (z as u32, self.slots[z].owner.node))
            .collect();
        let mut gone = Vec::new();
        for &z in &p.old {
            if !p.new.iter().any(|n| n.zone == z) {
                self.slots[z].dies = Some(from_tick);
                gone.push(z as u32);
            }
        }
        let new = p
            .new
            .iter()
            .map(|n| {
                let to = n
                    .node
                    .expect("every new zone has its node once probes are out");
                let slot = &mut self.slots[n.zone];
                slot.born.get_or_insert(from_tick);
                slot.owner = Owner {
                    prev: slot.owner.node,
                    node: Some(to),
                    from_tick,
                };
                (n.zone as u32, to)
            })
            .collect();
        Handoff {
            old,
            new,
            gone,
            from_tick,
            rtt,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::net::SocketAddr;

    const HALO: f32 = 16.0;

    pub(crate) fn peer(port: u16) -> PeerId {
        PeerId::Udp(SocketAddr::from(([127, 0, 0, 1], port)))
    }

    fn one_zone() -> Zones {
        Zones::new(
            vec![Zone {
                x: [0.0, WORLD_MAX],
                y: [0.0, WORLD_MAX],
            }],
            HALO,
        )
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
    fn losing_an_owner_assigns_the_first_waiting_node() {
        let (mut zones, now) = owned_grid();
        zones.join(peer(20));
        zones.join(peer(21));
        assert!(zones.assign(now).is_none());
        zones.left(peer(3), now);
        let (node, zone, _) = zones.assign(now).unwrap();
        assert_eq!((node, zone), (peer(20), 2));
        assert_eq!(zones.standby_count(), 1);
    }

    #[test]
    fn fresh_and_interrupted_recoveries_take_nodes_in_zone_order() {
        let (mut zones, now) = owned_grid();
        zones.left(peer(4), now);
        zones.join(peer(5));
        assert_eq!(zones.assign(now).unwrap().1, 3);
        zones.left(peer(5), now);
        zones.left(peer(1), now);
        zones.join(peer(6));
        zones.join(peer(7));
        assert_eq!(zones.assign(now).unwrap().1, 0);
        assert_eq!(zones.assign(now).unwrap().1, 3);
    }

    #[test]
    fn zone_of_reads_both_axes_and_includes_the_far_edges_of_the_world() {
        let zones = Zones::new(grid(), HALO).unwrap();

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
        assert!(Zones::new(gap, HALO).is_err());

        let mut overlap = grid();
        overlap[3].x = [400.0, WORLD_MAX];
        assert!(Zones::new(overlap, HALO).is_err());
    }

    /// node가 구역 0으로 join하고, `all_replied`로 정해진 소유 변경을 돌려준다.
    pub(crate) fn handoff(zones: &mut Zones, node: PeerId, now: u64) -> Handoff {
        zones.join(node);
        if zones.owner(0).is_some() {
            zones.replace(0, now).unwrap();
        }
        zones.assign(now).unwrap();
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
        zones.join(b);
        zones.replace(0, now).unwrap();
        zones.assign(now).unwrap();
        zones.large_acked(b);

        assert!(matches!(zones.left(a, now), Left::LayoutChanged));
        let h = zones.probe_returned(b, now, now).unwrap();

        assert_eq!(h.new, [(0, b)]);
        assert_eq!(zones.authority(0, h.from_tick), Some(b));
    }

    #[test]
    fn handoff_ends_when_the_old_owner_leaves_after_the_new_node_replied() {
        let mut zones = one_zone();
        let (a, b) = (peer(1), peer(2));
        let first = handoff(&mut zones, a, 0);
        let now = first.from_tick * TICK_US;
        zones.join(b);
        zones.replace(0, now).unwrap();
        zones.assign(now).unwrap();
        zones.large_acked(b);
        assert!(zones.probe_returned(b, now, now).is_none());

        let Left::Handoff(h) = zones.left(a, now) else {
            panic!("the handoff ends")
        };

        assert_eq!(h.new, [(0, b)]);
        assert_eq!(zones.authority(0, h.from_tick), Some(b));
    }

    #[test]
    fn old_owner_keeps_the_zone_when_the_joining_node_leaves() {
        let mut zones = one_zone();
        let (a, b) = (peer(1), peer(2));
        let first = handoff(&mut zones, a, 0);
        let now = first.from_tick * TICK_US;
        zones.join(b);
        zones.replace(0, now).unwrap();
        zones.assign(now).unwrap();
        zones.large_acked(b);
        assert!(zones.probe_returned(a, now, now).is_none());

        assert!(matches!(zones.left(b, now), Left::Unchanged));
        assert!(zones.probe_returned(b, now, now).is_none());

        assert_eq!(zones.authority(0, first.from_tick + 1000), Some(a));
        assert_eq!(zones.owner(0), Some(a));
    }

    #[test]
    fn another_replacement_is_rejected_during_handoff() {
        let mut zones = one_zone();
        let (a, b, c) = (peer(1), peer(2), peer(3));
        let first = handoff(&mut zones, a, 0);
        let now = first.from_tick * TICK_US;
        zones.join(b);
        zones.replace(0, now).unwrap();
        zones.assign(now).unwrap();

        zones.join(c);
        assert_eq!(zones.replace(0, now), Err(Rejected::InProcedure));

        // 앞 join은 덮어쓰이지 않고 그대로 끝난다.
        assert!(zones.large_acked(c).is_empty());
        let h = all_replied(&mut zones, b, now);
        assert_eq!((h.old, h.new), (vec![(0, Some(a))], vec![(0, b)]));
        assert_eq!(zones.authority(0, h.from_tick), Some(b));
    }

    #[test]
    fn replacement_after_a_decided_handoff_is_rejected_until_its_from_tick() {
        let mut zones = one_zone();
        let (a, b, c) = (peer(1), peer(2), peer(3));
        let first = handoff(&mut zones, a, 0);
        let h = handoff(&mut zones, b, first.from_tick * TICK_US);

        zones.join(c);
        assert_eq!(
            zones.replace(0, h.from_tick * TICK_US - 1),
            Err(Rejected::HandingOff {
                from_tick: h.from_tick
            })
        );
        assert!(zones.replace(0, h.from_tick * TICK_US).is_ok());
    }

    #[test]
    fn losing_the_new_owner_defers_recovery_until_the_handoff_tick() {
        let mut zones = one_zone();
        let first = handoff(&mut zones, peer(1), 0);
        let h = handoff(&mut zones, peer(2), first.from_tick * TICK_US);
        zones.join(peer(3));
        zones.left(peer(2), h.from_tick * TICK_US - 1);
        assert!(zones.assign(h.from_tick * TICK_US - 1).is_none());
        assert_eq!(zones.authority(0, h.from_tick - 1), Some(peer(1)));
        assert_eq!(zones.next_assignment_time(), Some(h.from_tick * TICK_US));
        assert_eq!(zones.assign(h.from_tick * TICK_US).unwrap().0, peer(3));
    }

    /// 2×2의 구역마다 node 하나(포트 1부터 4)가 맡은 뒤의 상태와, 모두 맡은 tick의 시각(µs)
    pub(crate) fn owned_grid() -> (Zones, u64) {
        let mut zones = Zones::new(grid(), HALO).unwrap();
        let mut from_tick = 0;
        for zone in 0..4 {
            let node = peer(zone as u16 + 1);
            zones.join(node);
            assert_eq!(zones.assign(0).unwrap().1, zone);
            from_tick = from_tick.max(all_replied(&mut zones, node, 0).from_tick);
        }
        (zones, from_tick * TICK_US)
    }

    fn grid_with_standby(count: u16) -> (Zones, u64) {
        let (mut zones, now) = owned_grid();
        for port in 11..11 + count {
            zones.join(peer(port));
        }
        (zones, now)
    }

    /// tick에 (x, y)의 entity를 움직이는 node
    fn authority_at(zones: &Zones, x: f32, y: f32, tick: u64) -> Option<PeerId> {
        zones.authority(zones.zone_at(x, y, tick), tick)
    }

    /// 새 구역마다 배정된 node(포트 port부터)가 모두 now(µs)에 회신한다. 정해진 소유 변경을 돌려준다.
    fn acknowledge_all(zones: &mut Zones, new: &[u32], port: u16, now: u64) -> Handoff {
        let nodes: Vec<PeerId> = (port..).take(new.len()).map(peer).collect();
        while zones.assign(now).is_some() {}
        for &node in &nodes[..nodes.len() - 1] {
            assert!(zones.large_acked(node).is_empty());
        }
        all_replied(zones, nodes[nodes.len() - 1], now)
    }

    /// 구역 0의 아래쪽 가운데에 x로 길게 놓인 무리: x는 100부터 10씩 여섯, y는 300과 301과 302
    fn cluster() -> Vec<(f32, f32)> {
        (0..6)
            .map(|i| (100.0 + 10.0 * i as f32, 300.0 + (i % 3) as f32))
            .collect()
    }

    #[test]
    fn split_halves_two_entities_at_neighbouring_floats() {
        let (mut zones, now) = grid_with_standby(2);
        // 두 x의 가운데가 f32로 반올림되면 작은 쪽 값이 된다.
        let positions = [(1.0, 300.0), (1.0f32.next_up(), 300.0)];

        let cut = zones.split(0, positions, now).unwrap();

        assert_eq!(cut.axis, Axis::X);
        assert_eq!(cut.counts, [1, 1]);
    }

    #[test]
    fn split_line_runs_through_the_cluster_and_halves_its_entities() {
        let (mut zones, now) = grid_with_standby(2);
        // 다른 구역의 entity는 보지 않는다.
        let positions = cluster().into_iter().chain([(700.0, 700.0)]);

        let cut = zones.split(0, positions, now).unwrap();

        // 가운데 두 x(120, 130)의 가운데에서 세로로 자른다. y는 셋째와 넷째가 같아(301) 후보가 없다.
        assert_eq!(cut.counts, [3, 3]);
        assert_eq!(
            cut.zones,
            [
                (
                    4,
                    Zone {
                        x: [0.0, 125.0],
                        y: [0.0, 500.0]
                    }
                ),
                (
                    5,
                    Zone {
                        x: [125.0, 500.0],
                        y: [0.0, 500.0]
                    }
                ),
            ]
        );
    }

    #[test]
    fn wider_vertical_spread_cuts_horizontally_with_the_lower_piece_first() {
        let (mut zones, now) = grid_with_standby(2);
        let positions = [10.0, 20.0, 30.0, 40.0, 50.0].map(|y| (100.0 + y / 10.0, y));

        let cut = zones.split(0, positions, now).unwrap();

        assert_eq!(cut.axis, Axis::Y);
        assert_eq!(cut.counts, [2, 3]);
        assert_eq!(cut.zones[0].1.y, [0.0, 25.0]);
        assert_eq!(cut.zones[1].1.y, [25.0, 500.0]);
        assert_eq!(cut.zones[0].1.x, [0.0, 500.0]);
    }

    #[test]
    fn equal_spreads_cut_on_x_and_a_flat_axis_falls_to_the_other() {
        let (mut zones, now) = grid_with_standby(4);
        let tie = zones
            .split(0, [(100.0, 100.0), (200.0, 200.0)], now)
            .unwrap();
        assert_eq!(tie.zones[0].1.x, [0.0, 150.0]);

        let flat = zones
            .split(1, [(600.0, 10.0), (600.0, 20.0), (600.0, 30.0)], now)
            .unwrap();
        assert_eq!(flat.axis, Axis::Y);
        assert_eq!(flat.zones[0].1.y, [0.0, 15.0]);
    }

    #[test]
    fn split_hands_the_pieces_over_only_when_both_new_nodes_are_ready() {
        let (mut zones, now) = grid_with_standby(2);
        let cut = zones.split(0, cluster(), now).unwrap();
        let [(left, _), (right, _)] = cut.zones;
        assert_eq!(zones.assign(now).unwrap().1, left);
        assert!(zones.large_acked(peer(11)).is_empty());
        assert_eq!(zones.assign(now).unwrap().1, right);

        let waiting = zones.large_acked(peer(12)).to_vec();
        assert_eq!(waiting, [peer(11), peer(12), peer(1)]);
        assert!(zones.probe_returned(peer(11), now, now).is_none());
        assert!(zones.probe_returned(peer(12), now, now).is_none());
        let h = zones.probe_returned(peer(1), now, now).unwrap();

        assert_eq!(h.old, [(0, Some(peer(1)))]);
        assert_eq!(h.new, [(left, peer(11)), (right, peer(12))]);
        let t = h.from_tick;
        assert_eq!(authority_at(&zones, 100.0, 300.0, t - 1), Some(peer(1)));
        assert_eq!(authority_at(&zones, 200.0, 300.0, t - 1), Some(peer(1)));
        assert_eq!(authority_at(&zones, 100.0, 300.0, t), Some(peer(11)));
        assert_eq!(authority_at(&zones, 200.0, 300.0, t), Some(peer(12)));
        // 옛 구역은 T부터 아무도 움직이지 않는다.
        assert_eq!(zones.authority(0, t), None);
        // 다른 구역은 그대로다.
        assert_eq!(authority_at(&zones, 700.0, 700.0, t), Some(peer(4)));
    }

    #[test]
    fn neighbours_side_by_side_or_stacked_merge_into_their_span() {
        let (mut zones, now) = grid_with_standby(2);

        let (side, range) = zones.merge(0, 1, now).unwrap();
        assert_eq!(
            range,
            Zone {
                x: [0.0, WORLD_MAX],
                y: [0.0, 500.0]
            }
        );
        let (stacked, range) = zones.merge(3, 2, now).unwrap();
        assert_eq!(
            range,
            Zone {
                x: [0.0, WORLD_MAX],
                y: [500.0, WORLD_MAX]
            }
        );

        let h = acknowledge_all(&mut zones, &[side], 11, now);
        assert_eq!(h.old, [(0, Some(peer(1))), (1, Some(peer(2)))]);
        let t = h.from_tick;
        assert_eq!(authority_at(&zones, 100.0, 100.0, t - 1), Some(peer(1)));
        assert_eq!(authority_at(&zones, 700.0, 100.0, t - 1), Some(peer(2)));
        assert_eq!(authority_at(&zones, 100.0, 100.0, t), Some(peer(11)));
        assert_eq!(authority_at(&zones, 700.0, 100.0, t), Some(peer(11)));

        let h = acknowledge_all(&mut zones, &[stacked], 12, now);
        assert_eq!(
            authority_at(&zones, 100.0, 700.0, h.from_tick),
            Some(peer(12))
        );
    }

    #[test]
    fn merging_the_pieces_of_a_split_gives_back_the_range_under_a_new_number() {
        let (mut zones, now) = grid_with_standby(3);
        let cut = zones.split(0, cluster(), now).unwrap();
        let [(left, _), (right, _)] = cut.zones;
        let h = acknowledge_all(&mut zones, &[left, right], 11, now);
        let now = h.from_tick * TICK_US;

        let (merged, range) = zones.merge(left, right, now).unwrap();

        assert_eq!(merged, 6);
        assert_eq!(
            range,
            Zone {
                x: [0.0, 500.0],
                y: [0.0, 500.0]
            }
        );
        let h = acknowledge_all(&mut zones, &[merged], 13, now);
        assert_eq!(
            authority_at(&zones, 100.0, 300.0, h.from_tick),
            Some(peer(13))
        );
        assert_eq!(zones.layout(LATEST).count(), 4);
    }

    #[test]
    fn a_refused_split_preserves_the_last_standby_and_allocates_no_zone() {
        let (mut zones, now) = grid_with_standby(1);
        assert!(matches!(
            zones.split(0, cluster(), now),
            Err(Rejected::NotEnoughStandby)
        ));
        assert_eq!(zones.pending().count(), 0);
        assert_eq!(zones.standby_count(), 1);
        zones.replace(0, now).unwrap();
        assert_eq!(zones.assign(now).unwrap().0, peer(11));
        assert_eq!(zones.standby_count(), 0);
        assert_eq!(zones.merge(1, 3, now), Err(Rejected::NotEnoughStandby));
        assert_eq!(zones.replace(2, now), Err(Rejected::NotEnoughStandby));
        assert_eq!(zones.pending().count(), 0);
    }

    #[test]
    fn another_standby_finishes_a_replacement_if_welcome_was_lost() {
        let (mut zones, now) = grid_with_standby(2);
        zones.replace(1, now).unwrap();
        let (first, zone, _) = zones.assign(now).unwrap();
        assert_eq!((first, zone), (peer(11), 1));
        zones.left(first, now);
        let (next, zone, _) = zones.assign(now).unwrap();
        assert_eq!((next, zone), (peer(12), 1));
        let h = all_replied(&mut zones, next, now);
        assert_eq!(h.old, [(1, Some(peer(2)))]);
        assert_eq!(h.new, [(1, next)]);
    }

    #[test]
    fn refused_requests_leave_the_layout_as_it_was() {
        let (mut zones, now) = grid_with_standby(3);

        assert!(matches!(
            zones.split(9, cluster(), now),
            Err(Rejected::NoSuchZone)
        ));
        assert!(matches!(
            zones.split(0, [(100.0, 100.0)], now),
            Err(Rejected::TooFewEntities)
        ));
        assert!(matches!(
            zones.split(0, [(100.0, 100.0); 3], now),
            Err(Rejected::NoLine)
        ));
        assert_eq!(zones.merge(0, 3, now), Err(Rejected::NotAdjacent));
        assert_eq!(zones.merge(1, 1, now), Err(Rejected::SameZone));
        assert_eq!(zones.merge(1, 9, now), Err(Rejected::NoSuchZone));
        assert_eq!(zones.layout(LATEST).count(), 4);
        assert_eq!(zones.pending().count(), 0);

        // 구역 1을 가로로 나누면 아래 조각은 구역 0과 변의 일부만 맞댄다.
        let cut = zones
            .split(1, [(600.0, 100.0), (600.0, 200.0)], now)
            .unwrap();
        let h = acknowledge_all(&mut zones, &cut.zones.map(|(z, _)| z), 11, now);
        let now = h.from_tick * TICK_US;
        assert_eq!(
            zones.merge(0, cut.zones[0].0, now),
            Err(Rejected::NotAdjacent)
        );
        // 받지 않은 요청은 번호를 쓰지 않는다.
        assert_eq!(
            zones.merge(cut.zones[0].0, cut.zones[1].0, now).unwrap().0,
            6
        );
    }

    #[test]
    fn a_zone_in_a_procedure_takes_no_other_request() {
        let (mut zones, now) = grid_with_standby(2);
        let cut = zones.split(0, cluster(), now).unwrap();
        let [(left, _), _] = cut.zones;

        assert_eq!(zones.replace(0, now), Err(Rejected::InProcedure));
        assert!(matches!(
            zones.split(0, cluster(), now),
            Err(Rejected::InProcedure)
        ));
        assert_eq!(zones.merge(0, 1, now), Err(Rejected::InProcedure));
        assert!(matches!(
            zones.split(left, cluster(), now),
            Err(Rejected::InProcedure)
        ));
        assert_eq!(zones.assign(now).unwrap().1, left);
        assert_eq!(zones.replace(left, now), Err(Rejected::InProcedure));
    }

    #[test]
    fn procedures_on_separate_zones_end_on_their_own() {
        let (mut zones, now) = grid_with_standby(3);
        let cut = zones.split(0, cluster(), now).unwrap();
        let (merged, _) = zones.merge(1, 3, now).unwrap();

        let h = acknowledge_all(&mut zones, &[merged], 13, now);
        assert_eq!(h.new, [(merged, peer(13))]);
        assert_eq!(zones.pending().count(), 2);

        let h = acknowledge_all(&mut zones, &cut.zones.map(|(z, _)| z), 11, now);
        assert_eq!(h.old, [(0, Some(peer(1)))]);
        assert_eq!(zones.pending().count(), 0);
    }

    #[test]
    fn a_new_node_that_left_before_the_handoff_is_replaced_by_the_next_join() {
        let (mut zones, now) = grid_with_standby(2);
        let cut = zones.split(0, cluster(), now).unwrap();
        let [(left, _), (right, _)] = cut.zones;
        assert_eq!(zones.assign(now).unwrap().1, left);
        assert_eq!(zones.assign(now).unwrap().1, right);
        zones.large_acked(peer(11));
        zones.large_acked(peer(12));
        assert!(zones.probe_returned(peer(1), now, now).is_none());

        assert!(matches!(zones.left(peer(11), now), Left::Unchanged));
        assert!(zones.probe_returned(peer(12), now, now).is_none());
        zones.join(peer(21));
        assert_eq!(zones.assign(now).unwrap().1, left);
        let h = all_replied(&mut zones, peer(21), now);

        assert_eq!(h.new, [(left, peer(21)), (right, peer(12))]);
    }

    #[test]
    fn split_ends_on_the_replies_left_after_the_old_owner_left() {
        let (mut zones, now) = grid_with_standby(2);
        let cut = zones.split(0, cluster(), now).unwrap();
        let [(left, _), (right, _)] = cut.zones;
        assert_eq!(zones.assign(now).unwrap().1, left);
        assert_eq!(zones.assign(now).unwrap().1, right);
        zones.large_acked(peer(11));
        zones.large_acked(peer(12));
        assert!(zones.probe_returned(peer(11), now, now).is_none());
        assert!(zones.probe_returned(peer(12), now, now).is_none());

        let Left::Handoff(h) = zones.left(peer(1), now) else {
            panic!("the handoff ends")
        };

        assert_eq!(h.old, [(0, None)]);
        assert_eq!(h.new, [(left, peer(11)), (right, peer(12))]);
    }

    /// tick의 구역 배치 알림에 실릴 구역마다 (구역 번호, 소유 node, from_tick, until_tick)
    fn layout_at(zones: &Zones, tick: u64) -> Vec<(u32, Option<PeerId>, u64, Option<u64>)> {
        zones
            .layout(tick)
            .map(|z| (z.zone, z.node, z.from_tick, z.until_tick))
            .collect()
    }

    #[test]
    fn first_layout_has_no_owner_and_no_end() {
        let zones = Zones::new(grid(), HALO).unwrap();

        assert_eq!(
            layout_at(&zones, 0),
            (0..4).map(|z| (z, None, 0, None)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn layout_after_a_split_keeps_the_old_zone_until_t_and_the_pieces_from_t() {
        let (mut zones, now) = grid_with_standby(2);
        let cut = zones.split(0, cluster(), now).unwrap();
        let [(left, _), (right, _)] = cut.zones;
        let h = acknowledge_all(&mut zones, &[left, right], 11, now);
        let (t, before) = (h.from_tick, now / TICK_US);

        let others = [(1, Some(peer(2))), (2, Some(peer(3))), (3, Some(peer(4)))];
        let others = others.map(|(z, node)| (z, node, before, None));
        let mut expected = vec![(0, Some(peer(1)), before, Some(t))];
        expected.extend(others);
        expected.extend([
            (left, Some(peer(11)), t, None),
            (right, Some(peer(12)), t, None),
        ]);
        assert_eq!(layout_at(&zones, t - 1), expected);
        expected.remove(0);
        assert_eq!(layout_at(&zones, t), expected);
    }

    #[test]
    fn layout_after_a_merge_keeps_both_old_zones_until_t_and_the_merged_one_from_t() {
        let (mut zones, now) = grid_with_standby(2);
        let (merged, _) = zones.merge(0, 1, now).unwrap();
        let h = acknowledge_all(&mut zones, &[merged], 11, now);
        let (t, before) = (h.from_tick, now / TICK_US);

        assert_eq!(
            layout_at(&zones, t - 1),
            [
                (0, Some(peer(1)), before, Some(t)),
                (1, Some(peer(2)), before, Some(t)),
                (2, Some(peer(3)), before, None),
                (3, Some(peer(4)), before, None),
                (merged, Some(peer(11)), t, None),
            ]
        );
        assert_eq!(
            layout_at(&zones, t).iter().map(|z| z.0).collect::<Vec<_>>(),
            [2, 3, merged]
        );
    }

    #[test]
    fn layout_after_a_node_replacement_shows_the_new_node_from_t() {
        let mut zones = one_zone();
        let (a, b) = (peer(1), peer(2));
        let first = handoff(&mut zones, a, 0);
        let h = handoff(&mut zones, b, first.from_tick * TICK_US);

        assert_eq!(
            layout_at(&zones, h.from_tick - 1),
            [(0, Some(b), h.from_tick, None)]
        );
    }

    #[test]
    fn leaving_changes_the_layout_only_for_an_owner_of_a_zone_in_it() {
        let (mut zones, now) = grid_with_standby(2);
        let cut = zones.split(0, cluster(), now).unwrap();
        let [(left, _), (right, _)] = cut.zones;
        zones.join(peer(9));
        assert!(matches!(zones.left(peer(9), now), Left::LayoutChanged));
        // 구역을 맡지 않은 node
        assert!(matches!(zones.left(peer(8), now), Left::Unchanged));
        // 생길 구역에 배정된 node
        assert_eq!(zones.assign(now).unwrap().1, left);
        assert_eq!(zones.assign(now).unwrap().1, right);
        assert!(matches!(zones.left(peer(11), now), Left::Unchanged));

        zones.join(peer(11));
        // 오른쪽 구역은 이미 둘째 대기 node를 받았다.
        // 구역 배치에 든 구역의 소유 node
        assert!(matches!(zones.left(peer(2), now), Left::LayoutChanged));
        assert_eq!(
            layout_at(&zones, now / TICK_US)[1],
            (1, None, now / TICK_US, None)
        );

        // 없어지기로 정해진 구역의 옛 소유 node는 T 전에 끊겨도 알리지 않는다. 받은 hub tick이 시계 오차로 T−1일 수 있다.
        let h = acknowledge_all(&mut zones, &[left, right], 11, now);
        let before_t = (h.from_tick - 1) * TICK_US;
        assert!(matches!(zones.left(peer(1), before_t), Left::Unchanged));
        // T 전이어도 새 구역의 node는 알린다.
        assert!(matches!(
            zones.left(peer(12), before_t),
            Left::LayoutChanged
        ));
    }

    /// tick에 (x, y)의 Update를 받을 node들
    fn receivers_at(zones: &Zones, x: f32, y: f32, tick: u64) -> HashSet<PeerId> {
        zones.receivers(x, y, tick).collect()
    }

    fn peers<const N: usize>(ports: [u16; N]) -> HashSet<PeerId> {
        ports.map(peer).into()
    }

    #[test]
    fn receivers_are_the_owners_whose_zone_and_halo_hold_the_position() {
        let (zones, now) = owned_grid();
        let tick = now / TICK_US;

        assert_eq!(receivers_at(&zones, 100.0, 100.0, tick), peers([1]));
        // 구역 0과 1의 경계(x = 500)에서 halo의 폭 안이면 양쪽이 받는다.
        assert_eq!(receivers_at(&zones, 490.0, 100.0, tick), peers([1, 2]));
        assert_eq!(receivers_at(&zones, 510.0, 100.0, tick), peers([1, 2]));
        assert_eq!(receivers_at(&zones, 515.9, 100.0, tick), peers([1, 2]));
        assert_eq!(receivers_at(&zones, 516.0, 100.0, tick), peers([2]));
        assert_eq!(receivers_at(&zones, 484.0, 100.0, tick), peers([1, 2]));
        assert_eq!(receivers_at(&zones, 483.9, 100.0, tick), peers([1]));
        // 네 구역이 만나는 점 둘레는 넷 모두 받는다.
        assert_eq!(
            receivers_at(&zones, 495.0, 505.0, tick),
            peers([1, 2, 3, 4])
        );
        assert_eq!(receivers_at(&zones, WORLD_MAX, WORLD_MAX, tick), peers([4]));
    }

    #[test]
    fn with_a_zero_halo_only_the_owner_of_the_zone_receives() {
        let mut zones = Zones::new(grid(), 0.0).unwrap();
        for zone in 0..4 {
            zones.join(peer(zone as u16 + 1));
            assert_eq!(zones.assign(0).unwrap().1, zone);
            all_replied(&mut zones, peer(zone as u16 + 1), 0);
        }

        assert_eq!(receivers_at(&zones, 499.9, 100.0, LATEST), peers([1]));
        assert_eq!(receivers_at(&zones, 500.0, 100.0, LATEST), peers([2]));
    }

    #[test]
    fn a_replacing_node_receives_from_assignment_and_the_old_owner_until_t() {
        let (mut zones, now) = grid_with_standby(2);
        let tick = now / TICK_US;
        zones.replace(0, now).unwrap();
        zones.assign(now).unwrap();

        assert_eq!(receivers_at(&zones, 100.0, 100.0, tick), peers([1, 11]));
        assert_eq!(receivers_at(&zones, 510.0, 100.0, tick), peers([1, 2, 11]));

        let t = all_replied(&mut zones, peer(11), now).from_tick;
        assert_eq!(receivers_at(&zones, 100.0, 100.0, t - 1), peers([1, 11]));
        assert_eq!(receivers_at(&zones, 100.0, 100.0, t), peers([11]));
    }

    #[test]
    fn split_pieces_receive_from_assignment_and_the_old_zone_until_t() {
        let (mut zones, now) = grid_with_standby(2);
        let tick = now / TICK_US;
        // 구역 0을 x = 125에서 나눈다.
        let cut = zones.split(0, cluster(), now).unwrap();
        let [(left, _), (right, _)] = cut.zones;
        assert_eq!(zones.assign(now).unwrap().1, left);

        // 오른쪽 조각은 아직 node가 없다. 왼쪽 조각의 halo는 x = 141까지다.
        assert_eq!(receivers_at(&zones, 130.0, 100.0, tick), peers([1, 11]));
        assert_eq!(receivers_at(&zones, 300.0, 100.0, tick), peers([1]));

        zones.large_acked(peer(11));
        assert_eq!(zones.assign(now).unwrap().1, right);
        let t = all_replied(&mut zones, peer(12), now).from_tick;
        assert_eq!(
            receivers_at(&zones, 130.0, 100.0, t - 1),
            peers([1, 11, 12])
        );
        assert_eq!(receivers_at(&zones, 130.0, 100.0, t), peers([11, 12]));
        assert_eq!(receivers_at(&zones, 300.0, 100.0, t), peers([12]));
    }

    #[test]
    fn a_merged_zone_receives_from_assignment_and_both_old_zones_until_t() {
        let (mut zones, now) = grid_with_standby(2);
        let tick = now / TICK_US;
        let (merged, _) = zones.merge(0, 1, now).unwrap();
        assert_eq!(zones.assign(now).unwrap().1, merged);

        assert_eq!(receivers_at(&zones, 700.0, 100.0, tick), peers([2, 11]));

        let t = all_replied(&mut zones, peer(11), now).from_tick;
        assert_eq!(receivers_at(&zones, 700.0, 100.0, t - 1), peers([2, 11]));
        assert_eq!(receivers_at(&zones, 700.0, 100.0, t), peers([11]));
        assert_eq!(receivers_at(&zones, 490.0, 100.0, t), peers([11]));
    }
}
