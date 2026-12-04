//! 구역 배치와 구역별 소유 node, 그리고 소유 node를 바꾸는 절차(join, 이양, docs/adr/0010).
//! 소켓과 시계를 쓰지 않는다. hub의 run이 이벤트와 시각을 넣고, 돌려받은 것을 보낸다.

use serde::Deserialize;
use x2::SIM_TICK;
use x2::error::{Error, Result};
use x2::net::PeerId;
use x2::world::WORLD_MAX;

// 소유를 바꾸는 tick의 여유는 잰 RTT의 이만큼이다. ZoneOwner(Ordered)의 편도 0.5 RTT에 재전송 한 번의 대기(RTO = 2 × RTT)를 더했다.
const RTT_FACTOR: u64 = 3;
// 잰 RTT가 이보다 짧아도 이 값으로 본다(µs). localhost의 RTT(수 ms)는 tick보다 훨씬 짧지만, node는 ZoneOwner를 tick 시작에만 반영하고
// tick 위상도 hub와 조금 어긋나 여유가 tick 한두 개로 줄어든다.
const MIN_RTT: u64 = SIM_TICK.as_micros() as u64;

/// 구역 하나. y는 월드 전체다.
#[derive(Deserialize)]
pub struct Zone {
    pub x: [f32; 2], // a 이상 b 미만. 마지막 구역만 WORLD_MAX를 포함한다.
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
    node: PeerId,
    waiting: Vec<PeerId>, // Welcome을 모두 받기 전에는 비어 있다.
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
    zones: Vec<Zone>,
    owners: Vec<Owner>,            // 구역 번호 → 소유
    joining: Vec<Option<Joining>>, // 구역 번호 → 진행 중인 join
}

impl Zones {
    /// 구역 배치가 x 0부터 WORLD_MAX까지 빈틈과 겹침 없이 덮어야 한다.
    pub fn new(zones: Vec<Zone>) -> Result<Self> {
        let mut a = 0.0;
        for (i, zone) in zones.iter().enumerate() {
            if zone.x[0] != a || zone.x[1] <= a {
                return Err(Error::Config(format!(
                    "zones[{i}].x = {:?}: must start at {a} and end after it",
                    zone.x
                )));
            }
            a = zone.x[1];
        }
        if a != WORLD_MAX {
            return Err(Error::Config(format!(
                "zones end at {a}, not WORLD_MAX {WORLD_MAX}"
            )));
        }
        Ok(Self {
            owners: zones.iter().map(|_| Owner::default()).collect(),
            joining: zones.iter().map(|_| None).collect(),
            zones,
        })
    }

    /// x를 담은 구역 번호
    pub fn zone_of(&self, x: f32) -> usize {
        self.zones
            .iter()
            .position(|z| x < z.x[1])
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

    /// node가 구역 zone으로 join했다. Welcome에 실을 범위를 돌려준다. 없는 구역이면 None이다.
    pub fn join(&mut self, node: PeerId, zone: u32) -> Option<[f32; 2]> {
        let range = self.zones.get(zone as usize)?.x;
        self.joining[zone as usize] = Some(Joining {
            node,
            waiting: Vec::new(),
            max_rtt: 0,
        });
        Some(range)
    }

    /// node가 Welcome을 모두 받았다. Probe를 보낼 node(새 node와 옛 소유 node)를 돌려준다.
    pub fn large_acked(&mut self, node: PeerId) -> &[PeerId] {
        let found = self
            .joining
            .iter_mut()
            .zip(&self.owners)
            .find_map(|(j, owner)| {
                Some((
                    j.as_mut()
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
        let (zone, j) = self
            .joining
            .iter_mut()
            .enumerate()
            .find_map(|(z, j)| Some((z, j.as_mut().filter(|j| j.waiting.contains(&node))?)))?;
        j.waiting.retain(|p| *p != node);
        j.max_rtt = j.max_rtt.max(now - hub_time);
        if !j.waiting.is_empty() {
            return None;
        }
        let (to, rtt) = (j.node, j.max_rtt);
        self.joining[zone] = None;
        let tick = SIM_TICK.as_micros() as u64;
        let from_tick = now / tick + 1 + (RTT_FACTOR * rtt.max(MIN_RTT)).div_ceil(tick);
        let owner = &mut self.owners[zone];
        *owner = Owner {
            prev: owner.node,
            node: Some(to),
            from_tick,
        };
        Some(Handoff {
            zone: zone as u32,
            from: owner.prev,
            to,
            from_tick,
            rtt,
        })
    }

    /// node가 끊겼다. 맡던 구역의 entity는 새 소유 node가 생길 때까지 멈춘다.
    pub fn left(&mut self, node: PeerId) {
        for owner in &mut self.owners {
            if owner.node == Some(node) {
                owner.node = None;
            }
            if owner.prev == Some(node) {
                owner.prev = None;
            }
        }
        for slot in &mut self.joining {
            if slot.as_ref().is_some_and(|j| j.node == node) {
                *slot = None;
            }
        }
    }
}
