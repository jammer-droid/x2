//! 월드 계층의 node 쪽: sim tick 루프. hub 시계는 `clock`이 맞춘다. 게임은 `Game`으로 꽂는다(docs/specs/architecture.md).

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use metrics::{gauge, histogram};
use prost::Message;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use tracing::{debug, info, warn};

use crate::SIM_TICK;
use crate::clock::{Clock, micros};
use crate::metrics::{SIM_TICK_DURATION, SIM_TICK_START_DELAY};
use crate::net::{Channel, DisconnectReason, Event, PeerSender};
use crate::proto::packet::Body;
use crate::proto::{Despawn, EntityMessage, Join, Packet, Spawn, Update};

/// 월드의 한 변. 좌표는 x, y 모두 0 이상 WORLD_MAX 이하다.
pub const WORLD_MAX: f32 = 1000.0;
// 지금 tick보다 이만큼 넘게 앞선 tick의 입력 내용은 버린다. 잘못된 시계가 node에 내용을 쌓지 않는다(docs/specs/world/input.md).
const MAX_INPUT_LEAD: u64 = 10;
// Update를 쓰는 버퍼 덩어리. net의 송수신 버퍼 덩어리와 같은 크기다.
const UPDATE_BUF: usize = 64 * 1024;

/// p가 범위 a 이상 b 미만 안인가. b가 WORLD_MAX면 그것도 포함한다. hub와 node가 구역의 범위를 이 뜻으로 읽는다.
pub fn within([a, b]: [f32; 2], p: f32) -> bool {
    p >= a && (p < b || b == WORLD_MAX)
}

/// 두 구역이 한 변을 통째로 맞대어 병합할 수 있는가(docs/specs/world/zones.md).
pub fn adjacent(ax: [f32; 2], ay: [f32; 2], bx: [f32; 2], by: [f32; 2]) -> bool {
    let touch = |u: [f32; 2], v: [f32; 2]| u[1] == v[0] || v[1] == u[0];
    ay == by && touch(ax, bx) || ax == bx && touch(ay, by)
}

/// (x, y)가 x 범위 xs와 y 범위 ys의 사각형을 상하좌우로 halo만큼 넓힌 사각형 안인가. hub와 node가 구역+halo를 이 뜻으로 읽는다(docs/specs/world/interest.md).
/// 월드 밖으로 넓힌 몫은 월드 안의 위치를 더 담지 않는다.
pub fn reaches(xs: [f32; 2], ys: [f32; 2], halo: f32, x: f32, y: f32) -> bool {
    let near = |[a, b]: [f32; 2], p| within([a - halo, b + halo], p);
    near(xs, x) && near(ys, y)
}

/// hub는 id를 재사용하지 않는다. 연달아 지운 id는 한 구간으로 쥐어, 수명이 짧은 entity마다 기록을 남기지 않는다.
#[derive(Default)]
struct Despawned(BTreeMap<u32, u32>);

impl Despawned {
    fn contains(&self, id: u32) -> bool {
        self.0
            .range(..=id)
            .next_back()
            .is_some_and(|(_, &end)| id <= end)
    }

    fn insert(&mut self, id: u32) {
        let mut start = id;
        if let Some((&first, &end)) = self.0.range(..=id).next_back() {
            if id <= end {
                return;
            }
            if end + 1 == id {
                start = first;
            }
        }
        let end = id
            .checked_add(1)
            .and_then(|next| self.0.remove(&next))
            .unwrap_or(id);
        self.0.insert(start, end);
    }
}

/// entity 하나가 한 step에서 월드 계층에 요청한 일.
#[derive(Default)]
pub struct StepOutput {
    /// (받는 entity id, 내용)
    pub messages: Vec<(u32, Bytes)>,
    /// (spawn 위치 x, y, 게임이 정한 내용). id는 hub가 매긴다.
    pub spawns: Vec<(f32, f32, Bytes)>,
    /// 다른 entity가 아니라 이 step의 entity를 지운다.
    pub despawn: bool,
}

impl StepOutput {
    /// 자기 despawn을 요청한 step의 entity 메시지는 따로 보내지 않고 Despawn에 실어, hub가 지운 요청의 것만 넘기게 한다.
    /// 이양 중 두 node가 같은 entity를 각자 지워도 효과는 한 번이다. 묶음은 다른 메시지와 순서가 필요 없어 Unordered다(docs/specs/world/entity-lifecycle.md).
    fn take_requests(
        &mut self,
        id: u32,
        spawns: &mut Vec<((u32, usize), Spawn)>,
        sent: &mut Vec<(Channel, Body)>,
    ) -> bool {
        let messages = self.messages.drain(..).map(|(id, content)| EntityMessage {
            id,
            content,
            from_client: false,
        });
        let despawn = std::mem::take(&mut self.despawn);
        if despawn {
            let messages = messages.collect();
            sent.push((Channel::Unordered, Body::Despawn(Despawn { id, messages })));
        } else {
            sent.extend(messages.map(|m| (Channel::Unordered, Body::EntityMessage(m))));
        }
        for (i, (x, y, content)) in self.spawns.drain(..).enumerate() {
            let spawn = Spawn {
                x,
                y,
                content,
                ..Default::default()
            };
            spawns.push(((id, i), spawn));
        }
        despawn
    }
}

/// 게임 계층. entity가 무엇이고 한 sim tick에 무엇을 하는지 정한다.
pub trait Game {
    /// `Update.state`에 싣는 게임 상태. step은 tick 시작의 상태를 월드 뷰로 두고 복사본을 움직인다.
    type State: Message + Default + Clone;
    /// (x, y)에 만들 entity 하나의 게임 상태를 spawn 요청의 내용으로 만든다. id와 위치는 월드 계층이 정한다.
    /// from_client면 클라이언트가 요청한 것이다(hub가 표시한다). 게임은 출처마다 받을 내용을 정한다.
    fn spawn(
        &mut self,
        x: f32,
        y: f32,
        content: Bytes,
        from_client: bool,
        nickname: String,
    ) -> Self::State;
    /// 클라이언트가 보낸 그 tick의 입력 내용을 entity의 게임 상태에 적는다. 권한 node가 step 앞에 부른다(docs/specs/world/input.md).
    fn input(&mut self, state: &mut Self::State, content: Bytes);
    /// entity 메시지의 내용을 entity의 게임 상태에 적용한다. 권한 node가 tick 번호 tick의 시작에 step 앞에서 부른다(docs/specs/world/simulation.md).
    /// from_client면 클라이언트가 보낸 것이다(hub가 표시한다). 게임은 클라이언트가 보내도 되는 내용만 받는다.
    fn message(&mut self, state: &mut Self::State, content: Bytes, from_client: bool, tick: u64);
    /// entity id 하나를 sim tick 하나만큼 움직인다. 쓰는 것은 자기 위치와 게임 상태뿐이고, 다른 entity는 view에서 읽는다(docs/specs/world/simulation.md).
    /// 월드 계층은 out의 요청을 hub로 보낸다(docs/specs/world/simulation.md, docs/specs/world/entity-lifecycle.md).
    fn step(
        &mut self,
        id: u32,
        x: &mut f32,
        y: &mut f32,
        state: &mut Self::State,
        view: &View<Self::State>,
        out: &mut StepOutput,
    );
}

/// node가 아는 entity 하나. 게임 상태는 받을 때 한 번 푼다.
pub struct Entity<S> {
    x: f32,
    y: f32,
    state: S,
    tick: u64,                    // 이 상태를 만든 sim tick의 번호. spawn한 entity는 0이다.
    inputs: BTreeMap<u64, Bytes>, // 아직 오지 않은 tick의 입력 내용. tick 번호 → 내용
}

impl<S> Entity<S> {
    /// (x, y)에 있는, 아직 움직이지 않은 entity
    pub fn new(x: f32, y: f32, state: S) -> Self {
        Self {
            x,
            y,
            state,
            tick: 0,
            inputs: BTreeMap::new(),
        }
    }
}

/// 격자 칸의 한 변. 게임이 쓰는 가장 큰 반경보다 커서, 반경 조회 하나가 축마다 많아야 3개의 격자 칸을 본다(GLOSSARY `격자 칸`).
const CELL: f32 = 8.0;
/// 월드 한 축의 격자 칸 수
const CELLS: usize = (WORLD_MAX / CELL) as usize;

/// 위치 v의 격자 칸 번호. 월드 끝 좌표는 마지막 격자 칸에 든다. 월드 밖은 가장자리 격자 칸에 붙인다.
fn cell(v: f32) -> usize {
    ((v / CELL) as usize).min(CELLS - 1)
}

/// 반경 조회가 보는 사각형을 반경보다 넓히는 몫. f32 거리 판정은 반올림으로 반경을 조금 넘는 entity도 들이는데,
/// 월드 안의 좌표와 반경에서 그 몫은 1e-3보다 작다.
const SLACK: f32 = 0.01;

/// 격자 칸 색인: 항목을 위치의 격자 칸 순서로 늘어놓아, 사각형 하나가 걸치는 격자 칸의 항목만 보게 한다.
/// node의 월드 뷰와 hub의 관심 범위가 함께 쓴다(docs/specs/world/interest.md).
pub struct Grid<T> {
    // 격자 칸 번호 y * CELLS + x 순서로 늘어놓은 항목. 한 행에서 이웃한 격자 칸들은 by_cell에서도 이웃한다.
    by_cell: Vec<T>,
    // 격자 칸 c의 항목은 by_cell[starts[c]..starts[c + 1]]이다.
    starts: Vec<u32>,
}

impl<T> Grid<T> {
    /// items를 at이 준 위치의 격자 칸 순서로 늘어놓는다. items는 두 번 훑는다.
    pub fn new<I>(items: I, at: impl Fn(&T) -> (f32, f32)) -> Self
    where
        I: IntoIterator<Item = T>,
        I::IntoIter: Clone,
    {
        let items = items.into_iter();
        let index = |t: &T| {
            let (x, y) = at(t);
            cell(y) * CELLS + cell(x)
        };
        // 격자 칸마다 세어 끝 위치를 구한 뒤, 끝에서부터 채우면 starts는 시작 위치가 된다.
        let mut starts = vec![0u32; CELLS * CELLS + 1];
        let mut by_cell: Vec<T> = items.clone().inspect(|t| starts[index(t)] += 1).collect();
        let mut end = 0;
        for s in &mut starts {
            end += *s;
            *s = end;
        }
        // 받은 순서로 채운 by_cell을 격자 칸 순서로 덮어쓴다.
        for t in items {
            let c = index(&t);
            starts[c] -= 1;
            by_cell[starts[c] as usize] = t;
        }
        Self { by_cell, starts }
    }

    /// (x, y)에서 상하좌우로 r만큼 넓힌 사각형이 걸치는 격자 칸의 항목. 사각형 밖의 항목도 들어 있어, 부르는 쪽이 위치로 거른다.
    pub fn around(&self, x: f32, y: f32, r: f32) -> impl Iterator<Item = &T> {
        let (x0, x1) = (cell(x - r), cell(x + r));
        (cell(y - r)..=cell(y + r)).flat_map(move |cy| {
            let row = cy * CELLS;
            &self.by_cell[self.starts[row + x0] as usize..self.starts[row + x1 + 1] as usize]
        })
    }
}

/// 월드 뷰: tick 번호 tick이 시작할 때 node가 든 entity들. 맡은 구역의 entity와 halo의 ghost다(docs/specs/world/simulation.md, docs/specs/world/interest.md).
/// 반경 조회가 반경이 걸치는 격자 칸의 entity만 보도록, 만들 때 entity를 격자 칸 색인에 늘어놓는다.
pub struct View<'a, S> {
    tick: u64,
    grid: Grid<(u32, &'a Entity<S>)>,
}

impl<'a, S> View<'a, S> {
    pub fn new(entities: &'a HashMap<u32, Entity<S>>, tick: u64) -> Self {
        Self {
            tick,
            grid: Grid::new(entities.iter().map(|(&id, e)| (id, e)), |&(_, e)| {
                (e.x, e.y)
            }),
        }
    }

    /// 이 월드 뷰의 tick 번호. step이 움직이는 tick이다.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// (x, y)에서 반경 r 안의 entity들의 id, 위치, 게임 상태. 찾는 쪽 자신도 든다. 순서는 정하지 않는다.
    /// node는 halo까지만 들므로 r은 halo의 폭보다 좁게 잡는다(docs/specs/world/interest.md).
    pub fn near(&self, x: f32, y: f32, r: f32) -> impl Iterator<Item = (u32, f32, f32, &'a S)> {
        self.grid
            .around(x, y, r + SLACK)
            .filter(move |(_, e)| (e.x - x).powi(2) + (e.y - y).powi(2) <= r * r)
            .map(|&(id, e)| (id, e.x, e.y, &e.state))
    }
}

/// 맡은 구역에서 node가 있는 단계. ZoneOwner가 바꾸고, tick마다 step할지와 끝낼지를 정한다(docs/specs/world/zone-handoff.md).
#[derive(Clone, Copy)]
enum Phase {
    /// Join을 보냈고 내 ZoneOwner를 기다린다.
    Joining,
    /// from_tick부터 구역의 entity를 움직인다.
    Owning { from_tick: u64 },
    /// until_tick부터 다른 node가 맡거나 구역이 없어진다. 그 전 tick까지 움직이고 끝낸다.
    Leaving { until_tick: u64 },
}

impl Phase {
    fn steps(self, n: u64) -> bool {
        match self {
            Phase::Joining => false,
            Phase::Owning { from_tick } => n >= from_tick,
            Phase::Leaving { until_tick } => n < until_tick,
        }
    }
}

/// tick n이 시작하는 node 시각. hub 시각 n × SIM_TICK에서 offset을 뺀다.
fn tick_start(start: Instant, n: u64, offset: i64) -> Instant {
    start + Duration::from_micros((n as i64 * SIM_TICK.as_micros() as i64 - offset) as u64)
}

/// TimeSyncReply는 받는 즉시 clock에 넘긴다. Probe는 받는 즉시 그대로 돌려보낸다. tick 시작까지 미루면 그 대기가 hub가 재는 RTT에 섞인다.
/// entity 메시지는 되돌릴 때 다시 인코딩하지 않도록 받은 바이트와 함께 messages에, 다른 메시지는 pending에 추가한다.
/// hub 연결이 끝났으면 그 이유를 돌려준다. event가 None이면 connect가 끝나 events가 닫힌 것이다.
fn on_event(
    event: Option<Event>,
    hub: &PeerSender,
    clock: &mut Clock,
    pending: &mut Vec<Body>,
    messages: &mut Vec<(EntityMessage, Bytes)>,
) -> Option<DisconnectReason> {
    let payload = match event {
        Some(Event::Message { payload, .. }) => payload,
        Some(Event::Disconnected { reason, .. }) => return Some(reason),
        // connect가 Disconnected 없이 끝났다(소켓 I/O 오류). 그 오류는 connect의 Err로 돌아온다.
        None => return Some(DisconnectReason::Error),
        Some(_) => return None,
    };
    let Ok(Packet { body: Some(body) }) = Packet::decode(payload.clone()) else {
        return None;
    };
    match body {
        Body::TimeSyncReply(reply) => clock.reply(reply),
        Body::Probe(_) => {
            if let Err(e) = hub.send_now(Channel::Unordered, payload) {
                warn!(error = %e, "send probe failed");
            }
        }
        Body::EntityMessage(m) => messages.push((m, payload)),
        body => pending.push(body),
    }
    None
}

/// Update에서 entity를 푼다. 게임 상태를 풀지 못하면 warn을 남기고 None이다.
fn decode<S: Message + Default>(u: Update) -> Option<Entity<S>> {
    match S::decode(u.state) {
        Ok(state) => Some(Entity {
            tick: u.tick,
            ..Entity::new(u.x, u.y, state)
        }),
        Err(e) => {
            warn!(id = u.id, error = %e, "bad game state");
            None
        }
    }
}

/// run이 끝난 이유. node의 종료 코드를 정한다.
pub enum End {
    /// `Phase::Leaving`의 until_tick이 왔다.
    HandedOff,
    /// hub 연결이 끝났다. Ctrl-C로 끝냈으면 `Shutdown`, connect가 소켓 I/O 오류로 끝났으면 `Error`다.
    Disconnected(DisconnectReason),
}

/// 첫 동기화를 마치고 구역 번호 없이 join하고, hub 시계에 맞춰 tick을 돌며, hub가 정한 tick부터 위치가 맡은 구역 안인 entity를 game으로 움직인다.
/// 연결이 끊기거나 구역을 떠나는 tick이 오면 그 이유를 돌려준다.
/// events는 빌려 받는다. 돌아온 뒤에도 events가 열려 있어야 connect가 hub에 disconnect를 보내고 끝난다.
pub async fn run<G: Game>(
    hub: PeerSender,
    events: &mut mpsc::UnboundedReceiver<Event>,
    start: Instant,
    mut game: G,
) -> End {
    // 첫 동기화: 답이 하나라도 올 때까지 묶음을 보낸다. 그 전에는 시뮬레이션을 시작하지 않는다.
    let mut clock = Clock::new(&hub, start);
    let mut pending = Vec::new(); // tick 시작에 반영할 hub 메시지
    let mut messages = Vec::new(); // tick 시작에 적용하거나 되돌릴 entity 메시지와 받은 바이트
    let mut offset = loop {
        tokio::select! {
            event = events.recv() => if let Some(reason) = on_event(event, &hub, &mut clock, &mut pending, &mut messages) {
                return End::Disconnected(reason);
            },
            _ = sleep_until(clock.due()) => if let Some(sample) = clock.close(&hub) {
                break sample.offset;
            },
        }
    };
    let mut n = ((micros(start) as i64 + offset) / SIM_TICK.as_micros() as i64 + 1) as u64;
    info!(offset_us = offset, tick = n, "synced");
    // hub는 join한 node의 tick이 이미 돌고 있다고 보고 소유를 넘길 tick을 정한다. 그래서 동기화를 마친 뒤 보낸다.
    let join = Packet {
        body: Some(Body::Join(Join {})),
    };
    // 첫 sim tick의 flush에 실려 나간다. 송신이 실패하면 connect가 끝난 것이다. 끝난 이유는 events(Disconnected 또는 닫힘)로 온다.
    let _ = hub.send(Channel::Ordered, Bytes::from(join.encode_to_vec()));

    let mut zone = None; // Welcome이 정한 구역 번호
    let mut me = None; // Welcome이 알려 준 내 node id
    let mut phase = Phase::Joining;
    let mut range = None; // 맡은 구역의 x 범위와 y 범위와 halo의 폭. Welcome을 반영하면 정해진다. 구역+halo 밖의 entity는 들지 않는다(docs/specs/world/interest.md).
    let mut despawned = Despawned::default();
    let mut entities: HashMap<u32, Entity<G::State>> = HashMap::new(); // 맡은 구역의 entity와 halo의 ghost의 최신 상태
    let mut sent_ticks: HashMap<u32, u64> = HashMap::new(); // entity id → hub가 이 node에 보낸 그 entity의 Update 가운데 가장 큰 tick. Despawn이 지운다.
    let mut zone_metrics = None;
    let mut pending_bounds = None;
    let mut stepped = Vec::new(); // 이 tick에 움직인 entity의 id와 새 위치와 게임 상태. 모두 움직인 뒤에 적는다.
    let mut out = StepOutput::default();
    let mut sent = Vec::new();
    let mut spawns = Vec::new();
    // 보낼 Update를 앞에서부터 잘라 쓴다. 잘라 준 Bytes가 모두 drop되면 같은 메모리를 처음부터 다시 쓴다.
    let mut buf = BytesMut::with_capacity(UPDATE_BUF);
    loop {
        let due = tick_start(start, n, offset);
        tokio::select! {
            // 기한이 지났으면 바로 돌아와, 밀린 tick을 연달아 돈다.
            _ = sleep_until(due) => {
                let woke = Instant::now();
                for body in pending.drain(..) {
                    match body {
                        Body::Welcome(w) => {
                            info!(node = w.node, zone = w.zone, x_min = w.x_min, x_max = w.x_max, y_min = w.y_min, y_max = w.y_max, halo = w.halo, entities = w.entities.len(), tick = n, "welcome");
                            zone = Some(w.zone);
                            let labels = [("zone", w.zone.to_string())];
                            zone_metrics = Some((
                                gauge!("zone_entities", &labels),
                                gauge!("node_entities", &labels),
                                histogram!(SIM_TICK_DURATION, &labels),
                                histogram!(SIM_TICK_START_DELAY, &labels),
                            ));
                            me = Some(w.node);
                            let (xs, ys, halo) = ([w.x_min, w.x_max], [w.y_min, w.y_max], w.halo);
                            range = Some((xs, ys, halo));
                            pending_bounds = Some((w.zone, xs, ys));
                            // Welcome은 Large라 뒤에 보낸 Spawn·Update·Despawn이 먼저 와 있을 수 있다. 그쪽이 더 새 상태다.
                            for u in w.entities {
                                if despawned.contains(u.id) || sent_ticks.get(&u.id).is_some_and(|&t| u.tick <= t) {
                                    continue;
                                }
                                sent_ticks.insert(u.id, u.tick);
                                if let Entry::Vacant(slot) = entities.entry(u.id)
                                    && let Some(e) = decode(u)
                                {
                                    slot.insert(e);
                                }
                            }
                            // Welcome 전에는 구역+halo를 몰라 받은 Update를 모두 들었다. 그 가운데 벗어난 것을 지운다.
                            // 스냅샷을 채운 뒤에 지워야, 벗어난 entity의 자리를 스냅샷의 옛 상태가 다시 채우지 않는다.
                            entities.retain(|_, e| reaches(xs, ys, halo, e.x, e.y));
                        }
                        Body::Spawn(s) => {
                            info!(id = s.id, x = s.x, y = s.y, tick = n, "spawn");
                            entities.insert(s.id, Entity::new(s.x, s.y, game.spawn(s.x, s.y, s.content, s.from_client, s.nickname)));
                        }
                        Body::Despawn(d) => {
                            info!(id = d.id, tick = n, "despawn");
                            entities.remove(&d.id);
                            sent_ticks.remove(&d.id);
                            despawned.insert(d.id);
                        }
                        // hub와 node 사이의 UDP가 순서를 바꾸면 hub가 앞서 보낸 것보다 옛 Update가 늦게 닿는다. 지운 ghost를 되살리면
                        // hub는 그 node에 그 entity의 Update를 더 보내지 않아 Despawn까지 남으므로 버린다. 든 상태의 tick은 이 node가 움직인
                        // tick일 수 있어 견주지 않는다(docs/specs/world/interest.md).
                        Body::Update(u) if sent_ticks.get(&u.id).map_or_else(|| despawned.contains(u.id), |&t| u.tick <= t) => {}
                        // hub는 구역+halo를 벗어나는 Update를 넘겨 알린다. 그 ghost를 지운다(docs/specs/world/interest.md).
                        Body::Update(u) if range.is_some_and(|(xs, ys, halo)| !reaches(xs, ys, halo, u.x, u.y)) => {
                            debug!(id = u.id, x = u.x, y = u.y, tick = n, "ghost dropped");
                            sent_ticks.insert(u.id, u.tick);
                            entities.remove(&u.id);
                        }
                        // 다른 node가 움직인 상태다. 넘겨받을 tick의 입력 내용을 먼저 받아 두었으면 그대로 둔다(docs/specs/world/input.md).
                        // 지운 ghost의 것이면 다시 들어온 것이다.
                        Body::Update(u) => {
                            let id = u.id;
                            sent_ticks.insert(id, u.tick);
                            if let Some(mut e) = decode(u) {
                                if let Some(old) = entities.remove(&id) {
                                    e.inputs = old.inputs;
                                }
                                entities.insert(id, e);
                            }
                        }
                        // 내용은 오래된 것부터 i.tick의 것까지 한 tick에 하나다. 지난 tick과 너무 먼 tick의 것은 버리고,
                        // 같은 tick의 것이 다시 오면 앞서 받은 것을 둔다(docs/specs/world/input.md).
                        Body::Input(i) => {
                            if let Some(e) = entities.get_mut(&i.id) {
                                for (t, content) in (0..=i.tick).rev().zip(i.contents.into_iter().rev()) {
                                    if (n..=n + MAX_INPUT_LEAD).contains(&t) {
                                        e.inputs.entry(t).or_insert(content);
                                    }
                                }
                            }
                        }
                        // hub는 Welcome을 모두 받은 node에만 소유를 넘기므로, 내 node id는 이미 안다.
                        Body::ZoneOwner(o) if Some(o.zone) == zone => {
                            info!(zone, node = ?o.node, from_tick = o.from_tick, tick = n, "zone owner");
                            phase = if o.node == me { Phase::Owning { from_tick: o.from_tick } } else { Phase::Leaving { until_tick: o.from_tick } };
                        }
                        Body::ZoneOwner(_) => {}
                        body => warn!(?body, "unexpected packet"),
                    }
                }
                // 이 tick에 이 node가 움직이는 entity: 위치가 맡은 구역 안이고 이 tick의 상태를 아직 받지 않았다. 구역을 넘는 tick에
                // 옛 권한 node의 Update가 내 tick보다 먼저 닿으면, 움직였다간 그 tick에 두 번 걷는다. 입력과 entity 메시지도 움직이는 tick에만 적용한다.
                // hub는 Welcome을 모두 받은 node에만 소유를 넘기므로, 움직이는 tick에는 range가 정해져 있다.
                let steps = phase.steps(n);
                // 생길 구역은 구역 배치가 바뀌는 첫 소유 tick부터 낸다. 이양 때 프로세스가 끝나면 시계열도 끝난다.
                if steps && let Some((zone, [x_min, x_max], [y_min, y_max])) = pending_bounds.take() {
                    for (edge, value) in [("x_min", x_min), ("x_max", x_max), ("y_min", y_min), ("y_max", y_max)] {
                        gauge!("zone_bound", "zone" => zone.to_string(), "edge" => edge).set(value);
                    }
                }
                let inside = |x: f32, y: f32| range.is_some_and(|(xs, ys, _)| within(xs, x) && within(ys, y));
                let moves = |e: &Entity<G::State>| steps && inside(e.x, e.y) && e.tick < n;
                // entity 메시지는 tick 시작에 step 앞에서 게임 상태에 적용한다. 이 tick에 그 entity를 움직이지 않으면
                // 받은 그대로 hub로 되돌려, hub가 아는 최신 위치의 권한 node로 다시 넘기게 한다(docs/specs/world/simulation.md).
                for (m, payload) in messages.drain(..) {
                    match entities.get_mut(&m.id) {
                        Some(e) if moves(e) => game.message(&mut e.state, m.content, m.from_client, n),
                        _ => {
                            debug!(id = m.id, tick = n, "entity message returned");
                            let _ = hub.send(Channel::Unordered, payload);
                        }
                    }
                }
                // 넘겨주는 tick에는 아무 entity도 움직이지 않으니, 받아 둔 entity 메시지는 위에서 모두 hub로 되돌렸다. 끝나면 connect가 그것을 보낸다.
                if let Phase::Leaving { until_tick } = phase
                    && n >= until_tick
                {
                    info!(zone, tick = n, "zone handed off");
                    return End::HandedOff;
                }
                if steps {
                    for e in entities.values_mut() {
                        // n번 내용을 꺼내고, 그보다 앞선 것은 지난 tick의 것이라 버린다. 움직일 entity면 게임 상태에 적는다.
                        // 없으면 게임 상태의 직전 방향으로 걷는다.
                        let content = e.inputs.remove(&n);
                        e.inputs.retain(|&t, _| t > n);
                        if let Some(content) = content
                            && moves(e)
                        {
                            game.input(&mut e.state, content);
                        }
                    }
                    // 모두 같은 월드 뷰를 읽도록, 움직인 결과는 모두 움직인 뒤에 적는다. 도는 순서가 결과를 바꾸지 않는다(docs/specs/world/simulation.md).
                    let view = View::new(&entities, n);
                    for (&id, e) in &entities {
                        if moves(e) {
                            let (mut x, mut y, mut state) = (e.x, e.y, e.state.clone());
                            game.step(id, &mut x, &mut y, &mut state, &view, &mut out);
                            let despawn = out.take_requests(id, &mut spawns, &mut sent);
                            stepped.push((id, x, y, state, despawn));
                        }
                    }
                    for (id, x, y, state, despawn) in stepped.drain(..) {
                        // 지우는 entity의 마지막 Update는 보내지 않는다. 클라이언트와 다른 node는 hub가 보내는 Despawn으로 지운다.
                        if despawn {
                            entities.remove(&id);
                            sent_ticks.remove(&id);
                            despawned.insert(id);
                            continue;
                        }
                        let e = entities.get_mut(&id).expect("stepped entities are held");
                        (e.x, e.y, e.state, e.tick) = (x, y, state, n);
                        // 구역을 넘는 Update를 잃으면 어느 node도 이 entity를 움직이지 않으므로 Ordered로 보낸다.
                        // 넘었으면 쥐고 있던 내용을 버린다. 새 권한 node는 다음 입력에 겹쳐 실린 내용으로 메운다.
                        let channel = if inside(e.x, e.y) {
                            Channel::Unreliable
                        } else {
                            e.inputs.clear();
                            Channel::Ordered
                        };
                        let head = Update { id, tick: n, x: e.x, y: e.y, state: Bytes::new() };
                        head.encode_head(e.state.encoded_len(), &mut buf);
                        e.state.encode(&mut buf).expect("BytesMut grows to fit");
                        if let Err(err) = hub.send(channel, buf.split().freeze()) {
                            warn!(id, error = %err, "send update failed");
                        }
                    }
                    spawns.sort_unstable_by_key(|&(order, _)| order);
                    let ordered = spawns.drain(..).map(|(_, s)| (Channel::Ordered, Body::Spawn(s)));
                    for (channel, body) in ordered.chain(sent.drain(..)) {
                        let packet = Packet { body: Some(body) };
                        let _ = hub.send(channel, Bytes::from(packet.encode_to_vec()));
                    }
                }
                // tick을 마치며 flush해 net tick을 기다리지 않고 보낸다.
                let _ = hub.flush();
                if let Some((zone_entities, node_entities, duration, start_delay)) = &zone_metrics {
                    duration.record(woke.elapsed());
                    start_delay.record(woke.duration_since(due));
                    zone_entities.set(entities.values().filter(|e| inside(e.x, e.y)).count() as f64);
                    node_entities.set(entities.len() as f64);
                }
                n += 1;
            }
            _ = sleep_until(clock.due()) => if let Some(sample) = clock.close(&hub)
                && sample.offset != offset
            {
                info!(from_us = offset, to_us = sample.offset, tick = n, "offset moved");
                offset = sample.offset;
            },
            event = events.recv() => if let Some(reason) = on_event(event, &hub, &mut clock, &mut pending, &mut messages) {
                return End::Disconnected(reason);
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::net::SocketAddr;

    use rand::rngs::StdRng;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::net::PeerId;
    use crate::proto::{Spawn, TimeSyncReply, Welcome, ZoneOwner};

    /// 받은 entity 메시지 수를 세는 게임 상태
    #[derive(Clone, PartialEq, Message)]
    struct Count {
        #[prost(uint32, tag = "1")]
        got: u32,
    }

    /// 반경 REACH 안의 다른 entity마다 tick마다 entity 메시지를 하나씩 보내고, 받은 것을 센다.
    struct Greeter;

    const REACH: f32 = 5.0;

    impl Game for Greeter {
        type State = Count;
        fn spawn(
            &mut self,
            _x: f32,
            _y: f32,
            _content: Bytes,
            _from_client: bool,
            _nickname: String,
        ) -> Count {
            Count::default()
        }
        fn input(&mut self, _state: &mut Count, _content: Bytes) {}
        fn message(&mut self, state: &mut Count, _content: Bytes, _from_client: bool, _tick: u64) {
            state.got += 1;
        }
        fn step(
            &mut self,
            id: u32,
            x: &mut f32,
            y: &mut f32,
            _state: &mut Count,
            view: &View<Count>,
            out: &mut StepOutput,
        ) {
            out.messages.extend(
                view.near(*x, *y, REACH)
                    .filter(|&(other, ..)| other != id)
                    .map(|(other, ..)| (other, Bytes::new())),
            );
        }
    }

    /// 받은 entity 메시지 수와, 메시지를 적용한 tick에 움직였는지를 세는 게임 상태
    #[derive(Clone, PartialEq, Message)]
    struct Seen {
        #[prost(uint32, tag = "1")]
        got: u32,
        #[prost(uint64, tag = "2")]
        applied_at: u64,
        #[prost(uint32, tag = "3")]
        stepped_when_applied: u32,
    }

    /// 메시지를 적용한 tick을 적고, step에서 그 tick에 움직였으면 센다. 사건이 난 tick을 step에서 알아보는 게임의 모양이다.
    struct Witness;

    impl Game for Witness {
        type State = Seen;
        fn spawn(
            &mut self,
            _x: f32,
            _y: f32,
            _content: Bytes,
            _from_client: bool,
            _nickname: String,
        ) -> Seen {
            Seen::default()
        }
        fn input(&mut self, _state: &mut Seen, _content: Bytes) {}
        fn message(&mut self, state: &mut Seen, _content: Bytes, _from_client: bool, tick: u64) {
            state.got += 1;
            state.applied_at = tick;
        }
        fn step(
            &mut self,
            _id: u32,
            _x: &mut f32,
            _y: &mut f32,
            state: &mut Seen,
            view: &View<Seen>,
            _out: &mut StepOutput,
        ) {
            if state.applied_at == view.tick() {
                state.stepped_when_applied += 1;
            }
        }
    }

    /// game으로 구역 0을 도는 node를 띄운다. hub로 보낸 패킷을 받는 쪽과 hub가 보낸 것을 넣는 쪽을 돌려준다.
    fn start<G: Game + Send + 'static>(
        game: G,
    ) -> (mpsc::UnboundedReceiver<Bytes>, mpsc::UnboundedSender<Event>)
    where
        G::State: Send,
    {
        let (to_hub, hub) = mpsc::unbounded_channel();
        let (to_node, mut events) = mpsc::unbounded_channel();
        let start = Instant::now();
        tokio::spawn(async move { run(PeerSender::tcp(to_hub), &mut events, start, game).await });
        (hub, to_node)
    }

    /// hub가 body를 보낸 것
    fn from_hub(body: Body) -> Event {
        Event::Message {
            peer: PeerId::Tcp(SocketAddr::from(([127, 0, 0, 1], 9001))),
            channel: Channel::Unordered,
            payload: Packet { body: Some(body) }.encode_to_vec().into(),
        }
    }

    /// node가 hub로 보낸 다음 패킷의 body
    async fn next(hub: &mut mpsc::UnboundedReceiver<Bytes>) -> Body {
        let Packet { body: Some(body) } = Packet::decode(hub.recv().await.unwrap()).unwrap() else {
            panic!("empty packet")
        };
        body
    }

    /// 가짜 hub가 시계 맞추기와 join에 보내는 답. join에는 x 0 이상 x_max 미만인 구역 0을 tick 0부터 node 1에 맡기고 (id, x, y)마다 spawn한다.
    /// 그 밖의 것은 Err로 돌려 테스트가 답한다.
    fn handshake(body: Body, x_max: f32, spawns: &[(u32, f32, f32)]) -> Result<Vec<Body>, Body> {
        match body {
            Body::TimeSync(s) => Ok(vec![Body::TimeSyncReply(TimeSyncReply {
                sender_time: s.sender_time,
                hub_time: s.sender_time,
            })]),
            Body::Join(_) => {
                let welcome = Body::Welcome(Welcome {
                    zone: 17,
                    node: 1,
                    x_min: 0.0,
                    x_max,
                    y_min: 0.0,
                    y_max: WORLD_MAX,
                    halo: 16.0,
                    entities: vec![],
                });
                let owner = Body::ZoneOwner(ZoneOwner {
                    zone: 17,
                    node: Some(1),
                    from_tick: 0,
                });
                let spawns = spawns.iter().map(|&(id, x, y)| {
                    Body::Spawn(Spawn {
                        id,
                        x,
                        y,
                        ..Default::default()
                    })
                });
                Ok([welcome, owner].into_iter().chain(spawns).collect())
            }
            body => Err(body),
        }
    }

    /// 시계와 Join에는 hub 대신 답하고, 테스트가 다룰 다음 패킷을 꺼낸다.
    async fn next_game(
        hub: &mut mpsc::UnboundedReceiver<Bytes>,
        node: &mpsc::UnboundedSender<Event>,
        x_max: f32,
        spawns: &[(u32, f32, f32)],
    ) -> Body {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let packet = tokio::time::timeout_at(deadline, next(hub))
                .await
                .expect("node did not send a game packet");
            match handshake(packet, x_max, spawns) {
                Ok(replies) => {
                    for body in replies {
                        node.send(from_hub(body)).unwrap();
                    }
                }
                Err(body) => return body,
            }
        }
    }

    #[tokio::test(start_paused = true)]
    async fn spawn_requests_reach_the_hub_in_requester_order() {
        struct Spawner;
        impl Game for Spawner {
            type State = Count;
            fn spawn(&mut self, _: f32, _: f32, _: Bytes, _: bool, _: String) -> Count {
                Count::default()
            }
            fn input(&mut self, _: &mut Count, _: Bytes) {}
            fn message(&mut self, _: &mut Count, _: Bytes, _: bool, _: u64) {}
            fn step(
                &mut self,
                id: u32,
                _: &mut f32,
                _: &mut f32,
                _: &mut Count,
                _: &View<Count>,
                out: &mut StepOutput,
            ) {
                for y in [2., 1.] {
                    out.spawns.push((id as f32, y, Bytes::new()));
                }
            }
        }
        let (mut hub, node) = start(Spawner);
        let parents: Vec<_> = (1..=12).rev().map(|id| (id, 0., 0.)).collect();
        let mut requests = Vec::new();
        for _ in 0..64 {
            match next_game(&mut hub, &node, WORLD_MAX, &parents).await {
                Body::Update(_) => {}
                Body::Spawn(s) => {
                    requests.push((s.x, s.y));
                    if requests.len() == 24 {
                        break;
                    }
                }
                b => panic!("unexpected {b:?}"),
            }
        }
        let expected: Vec<_> = (1..=12)
            .flat_map(|id| [(id as f32, 2.), (id as f32, 1.)])
            .collect();
        assert_eq!(requests, expected);
    }

    #[tokio::test(start_paused = true)]
    async fn step_replaces_itself_with_a_hub_assigned_entity_in_the_view() {
        struct Replace;
        impl Game for Replace {
            type State = Count;
            fn spawn(&mut self, _: f32, _: f32, _: Bytes, _: bool, _: String) -> Count {
                Count::default()
            }
            fn input(&mut self, _: &mut Count, _: Bytes) {}
            fn message(&mut self, _: &mut Count, _: Bytes, _: bool, _: u64) {}
            fn step(
                &mut self,
                id: u32,
                x: &mut f32,
                y: &mut f32,
                _: &mut Count,
                view: &View<Count>,
                out: &mut StepOutput,
            ) {
                if id == 17 {
                    out.spawns.push((*x, *y, Bytes::from_static(b"child")));
                    out.despawn = true;
                } else {
                    let seen: Vec<_> = view.near(*x, *y, 1.0).map(|(id, ..)| id).collect();
                    assert_eq!(seen, [43]);
                    out.messages.push((id, Bytes::new()));
                }
            }
        }
        let (mut hub, node) = start(Replace);
        let mut spawned = false;
        let mut despawned = false;
        for _ in 0..40 {
            let reply = match next_game(&mut hub, &node, WORLD_MAX, &[(17, 1.0, 2.0)]).await {
                Body::Spawn(s) => {
                    assert!(!spawned);
                    assert_eq!((s.x, s.y, s.content.as_ref()), (1.0, 2.0, &b"child"[..]));
                    spawned = true;
                    vec![Body::Spawn(Spawn { id: 43, ..s })]
                }
                Body::Despawn(d) => {
                    assert_eq!(d.id, 17);
                    despawned = true;
                    // 앞서 보낸 Unreliable Update가 Ordered Despawn보다 늦게 도착한다.
                    vec![
                        Body::Despawn(d),
                        Body::Update(Update {
                            id: 17,
                            x: 1.0,
                            y: 2.0,
                            tick: 1,
                            ..Default::default()
                        }),
                    ]
                }
                Body::EntityMessage(m) => {
                    assert!(spawned && despawned);
                    assert_eq!(m.id, 43);
                    return;
                }
                Body::Update(_) => vec![],
                b => panic!("unexpected {b:?}"),
            };
            for body in reply {
                node.send(from_hub(body)).unwrap();
            }
        }
        panic!("child did not observe its assigned id");
    }

    /// 지우는 entity의 Update와 따로 된 entity 메시지는 보내지 않는다. Despawn은 첫 step의 tick에, 다른 entity의 Update 뒤에 나간다.
    #[tokio::test(start_paused = true)]
    async fn a_self_despawn_carries_its_step_messages_instead_of_a_last_update() {
        struct Pickup;
        impl Game for Pickup {
            type State = Count;
            fn spawn(&mut self, _: f32, _: f32, _: Bytes, _: bool, _: String) -> Count {
                Count::default()
            }
            fn input(&mut self, _: &mut Count, _: Bytes) {}
            fn message(&mut self, _: &mut Count, _: Bytes, _: bool, _: u64) {}
            fn step(
                &mut self,
                id: u32,
                _: &mut f32,
                _: &mut f32,
                _: &mut Count,
                _: &View<Count>,
                out: &mut StepOutput,
            ) {
                if id == 1 {
                    out.messages.push((2, Bytes::from_static(b"heal")));
                    out.despawn = true;
                }
            }
        }
        let (mut hub, node) = start(Pickup);
        let mut despawn = None;
        let mut updates = 0;
        while updates < 3 {
            match next_game(&mut hub, &node, WORLD_MAX, &[(1, 1.0, 1.0), (2, 2.0, 1.0)]).await {
                Body::Despawn(d) => {
                    assert!(despawn.is_none(), "despawned twice");
                    despawn = Some(d);
                }
                Body::Update(u) => {
                    assert_eq!(u.id, 2, "update of the despawned entity");
                    updates += 1;
                }
                b => panic!("unexpected {b:?}"),
            }
        }
        let heal = EntityMessage {
            id: 2,
            content: Bytes::from_static(b"heal"),
            from_client: false,
        };
        assert_eq!(
            despawn,
            Some(Despawn {
                id: 1,
                messages: vec![heal]
            })
        );
    }

    /// 묶은 Despawn을 잃으면 효과도 despawn도 사라지므로, 순서는 없어도 ack까지 다시 보내는 채널로 보낸다.
    #[test]
    fn a_self_despawn_request_goes_on_a_reliable_unordered_channel() {
        let mut out = StepOutput {
            messages: vec![(2, Bytes::new())],
            despawn: true,
            ..Default::default()
        };
        let mut sent = Vec::new();
        assert!(out.take_requests(1, &mut Vec::new(), &mut sent));
        let [(channel, Body::Despawn(_))] = &sent[..] else {
            panic!("expected one despawn, got {sent:?}")
        };
        assert_eq!(*channel, Channel::Unordered);
    }

    #[tokio::test(start_paused = true)]
    async fn zone_metrics_follow_welcome_and_ownership_ticks() {
        let recorder = crate::metrics::prometheus_builder().build_recorder();
        let _guard = metrics::set_default_local_recorder(&recorder);
        let epoch = Instant::now();
        let (mut hub, to_node) = start(Greeter);
        loop {
            let body = next(&mut hub).await;
            if matches!(body, Body::Join(_)) {
                let scrape = recorder.handle().render();
                for name in [
                    "zone_entities",
                    "node_entities",
                    SIM_TICK_DURATION,
                    SIM_TICK_START_DELAY,
                ] {
                    assert!(!scrape.contains(name), "{scrape}");
                }
            }
            if matches!(body, Body::Update(_)) {
                break;
            }
            let join = matches!(body, Body::Join(_));
            let from_tick = (epoch.elapsed().as_micros() / SIM_TICK.as_micros()) as u64 + 3;
            for mut reply in handshake(body, 20.0, &[(1, 10.0, 10.0), (2, 20.0, 10.0)]).unwrap() {
                match &mut reply {
                    Body::Welcome(w) => (w.x_min, w.y_min) = (1.25, 2.5),
                    Body::ZoneOwner(o) => o.from_tick = from_tick,
                    _ => {}
                }
                to_node.send(from_hub(reply)).unwrap();
            }
            if join {
                sleep_until(tick_start(epoch, from_tick, 0) - SIM_TICK / 2).await;
                let scrape = recorder.handle().render();
                assert!(
                    scrape.contains("zone_entities{zone=\"17\"} 1\n"),
                    "{scrape}"
                );
                assert!(!scrape.contains("zone_bound"), "{scrape}");
            }
        }
        let scrape = recorder.handle().render();
        assert_eq!(scrape.matches("\nzone_bound{").count(), 4);
        for (edge, value) in [
            ("x_min", 1.25),
            ("x_max", 20.0),
            ("y_min", 2.5),
            ("y_max", 1000.0),
        ] {
            assert!(
                scrape.contains(&format!(
                    "zone_bound{{zone=\"17\",edge=\"{edge}\"}} {value}\n"
                )),
                "{scrape}"
            );
        }
        assert!(
            scrape.contains("zone_entities{zone=\"17\"} 1\n"),
            "{scrape}"
        );
        assert!(
            scrape.contains("node_entities{zone=\"17\"} 2\n"),
            "{scrape}"
        );
        for name in [SIM_TICK_DURATION, SIM_TICK_START_DELAY] {
            assert!(
                scrape.contains(&format!("{name}_bucket{{zone=\"17\",le=\"0.05\"}} ")),
                "{scrape}"
            );
        }
    }

    /// 한 node가 맡은 entity끼리의 entity 메시지는 tick 끝에 hub로 갔다가 돌아와 다음 tick 시작에 닿는다.
    /// 월드 뷰는 반경 안의 entity만 내준다. hub는 받은 entity 메시지를 그대로 돌려보내는 가짜다.
    #[tokio::test(start_paused = true)]
    async fn entity_messages_from_step_reach_their_entity_on_the_next_tick() {
        let (mut hub, to_node) = start(Greeter);
        // entity 1과 2는 서로 반경 안이고, 3은 둘의 반경 밖이다.
        let spawns = [(1, 10.0, 10.0), (2, 13.0, 10.0), (3, 100.0, 10.0)];
        let mut got: HashMap<u32, Vec<(u64, u32)>> = HashMap::new();
        while got.len() < 3 || got.values().any(|ticks| ticks.len() < 5) {
            let reply = match next_game(&mut hub, &to_node, WORLD_MAX, &spawns).await {
                Body::EntityMessage(m) => vec![Body::EntityMessage(m)],
                Body::Update(u) => {
                    got.entry(u.id)
                        .or_default()
                        .push((u.tick, Count::decode(u.state).unwrap().got));
                    vec![]
                }
                body => panic!("unexpected {body:?}"),
            };
            for body in reply {
                to_node.send(from_hub(body)).unwrap();
            }
        }

        let first = got[&1][0].0;
        let expected: Vec<_> = (first..first + 5)
            .map(|t| (t, (t - first) as u32))
            .collect();
        assert_eq!(got[&1][..5], expected);
        assert_eq!(got[&2][..5], expected);
        assert_eq!(
            got[&3][..5],
            (first..first + 5).map(|t| (t, 0)).collect::<Vec<_>>()
        );
    }

    /// 구역을 넘는 tick에 옛 권한 node의 Update가 먼저 닿아 이 tick의 상태를 이미 받은 entity는 이 tick에 움직이지 않는다.
    /// 그 entity에게 온 메시지는 그 tick에 적용하지 않고 hub로 되돌려, 언제나 그 entity를 움직이는 tick에 적용된다.
    #[tokio::test(start_paused = true)]
    async fn an_entity_message_is_applied_only_on_a_tick_that_steps_the_entity() {
        let (mut hub, to_node) = start(Witness);
        let mut ahead = false;
        loop {
            let reply = match next_game(&mut hub, &to_node, WORLD_MAX, &[(1, 10.0, 10.0)]).await {
                Body::EntityMessage(m) => vec![Body::EntityMessage(m)],
                Body::Update(u) => {
                    let seen = Seen::decode(u.state.clone()).unwrap();
                    if seen.got == 1 {
                        assert_eq!(seen.stepped_when_applied, 1, "{seen:?}");
                        break;
                    }
                    if ahead {
                        vec![]
                    } else {
                        ahead = true;
                        let message = EntityMessage {
                            id: 1,
                            content: Bytes::new(),
                            from_client: false,
                        };
                        let tick = u.tick + 2;
                        vec![
                            Body::Update(Update { tick, ..u }),
                            Body::EntityMessage(message),
                        ]
                    }
                }
                body => panic!("unexpected {body:?}"),
            };
            for body in reply {
                to_node.send(from_hub(body)).unwrap();
            }
        }
    }

    /// 구역을 넘겨주는 tick 직전에 받은 entity 메시지는 끝나는 node가 받은 그대로 hub로 되돌려, 새 권한 node가 적용한다(docs/specs/world/simulation.md).
    #[tokio::test(start_paused = true)]
    async fn an_entity_message_received_before_the_handoff_tick_goes_back_to_hub() {
        let (mut hub, to_node) = start(Witness);
        let mut handed = false;
        loop {
            let reply = match next_game(&mut hub, &to_node, WORLD_MAX, &[(1, 10.0, 10.0)]).await {
                Body::EntityMessage(m) => {
                    assert!(handed && m.id == 1, "{m:?}");
                    break;
                }
                Body::Update(_) if handed => vec![],
                Body::Update(u) => {
                    handed = true;
                    let owner = ZoneOwner {
                        zone: 17,
                        node: Some(2),
                        from_tick: u.tick + 1,
                    };
                    let message = EntityMessage {
                        id: 1,
                        content: Bytes::new(),
                        from_client: false,
                    };
                    vec![Body::ZoneOwner(owner), Body::EntityMessage(message)]
                }
                body => panic!("unexpected {body:?}"),
            };
            for body in reply {
                to_node.send(from_hub(body)).unwrap();
            }
        }
    }

    /// 구역+halo를 벗어나는 Update(tick k+1) 뒤에 늦게 닿은 Update(tick k)는 지운 ghost를 되살리지 않고,
    /// 그보다 큰 tick의 Update는 다시 들어온 것이라 ghost를 만든다(docs/specs/world/interest.md). ghost는 월드 뷰에 들면 entity 메시지를 받는 것으로 본다.
    #[tokio::test(start_paused = true)]
    async fn a_late_update_does_not_bring_back_a_dropped_ghost() {
        let (mut hub, to_node) = start(Greeter);
        let ghost = |tick, x| {
            Body::Update(Update {
                id: 2,
                tick,
                x,
                y: 10.0,
                state: Bytes::new(),
            })
        };
        let mut updates = 0; // 받은 entity 1의 Update 수
        loop {
            // 구역 0은 x 0 이상 100 미만이다. entity 1은 구역 끝에 있어 x 102의 ghost가 반경 안에 든다.
            let reply = match next_game(&mut hub, &to_node, 100.0, &[(1, 98.0, 10.0)]).await {
                // 다시 들인 Update를 보낸 뒤 첫 tick에야 ghost가 월드 뷰에 든다.
                Body::EntityMessage(m) => {
                    assert_eq!((m.id, updates), (2, 5));
                    break;
                }
                Body::Update(_) => {
                    updates += 1;
                    assert!(updates <= 5, "the re-entered ghost got no entity message");
                    match updates {
                        1 => vec![ghost(5, 102.0), ghost(6, 200.0), ghost(5, 102.0)],
                        4 => vec![ghost(7, 102.0)],
                        _ => vec![],
                    }
                }
                body => panic!("unexpected {body:?}"),
            };
            for body in reply {
                to_node.send(from_hub(body)).unwrap();
            }
        }
    }

    /// Welcome 전에 받은 벗어나는 Update(tick 6)도 적어 두어, Welcome 뒤에 늦게 닿은 halo 안의 Update(tick 5)는 ghost를 만들지 않는다(docs/specs/world/interest.md).
    #[tokio::test(start_paused = true)]
    async fn an_exit_before_welcome_keeps_a_late_update_from_making_a_ghost() {
        let (mut hub, to_node) = start(Greeter);
        let ghost = |tick, x| {
            Body::Update(Update {
                id: 2,
                tick,
                x,
                y: 10.0,
                state: Bytes::new(),
            })
        };
        let mut updates = 0; // 받은 entity 1의 Update 수
        while updates < 3 {
            let reply = match next(&mut hub).await {
                // 구역 0은 x 0 이상 100 미만이다. ghost가 생기면 x 98의 entity 1의 반경 안이라 entity 메시지를 받는다.
                body @ Body::Join(_) => {
                    let welcome = handshake(body, 100.0, &[(1, 98.0, 10.0)]).unwrap();
                    [ghost(6, 200.0)]
                        .into_iter()
                        .chain(welcome)
                        .chain([ghost(5, 102.0)])
                        .collect()
                }
                body => match handshake(body, 100.0, &[]) {
                    Ok(reply) => reply,
                    Err(Body::Update(u)) => {
                        assert_eq!(u.id, 1);
                        updates += 1;
                        vec![]
                    }
                    Err(body) => panic!("unexpected {body:?}"),
                },
            };
            for body in reply {
                to_node.send(from_hub(body)).unwrap();
            }
        }
    }

    /// node가 몇 tick 움직인 entity라도, hub가 그 entity에 보낸 적 없는 tick의 벗어나는 Update는 node의 tick 이하여도 그 entity를 지운다.
    /// 든 상태의 tick은 node 자신의 step일 수 있어 hub가 보낸 Update와 견주지 않는다(docs/specs/world/interest.md).
    #[tokio::test(start_paused = true)]
    async fn an_exit_at_or_below_the_local_tick_removes_an_entity_the_node_stepped() {
        let (mut hub, to_node) = start(Greeter);
        // 구역 0은 x 0 이상 300 미만이다. entity 2는 entity 1에서 멀리 있어, entity 1이 지워진 뒤에도 tick마다 Update를 보낸다.
        let spawns = [(1, 10.0, 10.0), (2, 200.0, 10.0)];
        let mut stepped = 0; // 받은 entity 1의 Update 수
        let mut after_exit = Vec::new();
        let mut exit = None; // 벗어나는 Update의 tick
        loop {
            let reply = match next_game(&mut hub, &to_node, 300.0, &spawns).await {
                Body::Update(u) => match exit {
                    Some(t) if u.tick > t + 1 => {
                        assert_eq!(after_exit, [2], "updates on the first tick after exit");
                        break;
                    }
                    Some(t) if u.tick == t + 1 => {
                        after_exit.push(u.id);
                        vec![]
                    }
                    Some(_) => vec![],
                    None if u.id == 1 => {
                        stepped += 1;
                        if stepped < 3 {
                            vec![]
                        } else {
                            // node가 방금 움직인 tick이다. hub는 entity 1의 Update를 이 node에 보낸 적이 없다.
                            exit = Some(u.tick);
                            vec![Body::Update(Update { x: 900.0, ..u })]
                        }
                    }
                    None => vec![],
                },
                body => panic!("unexpected {body:?}"),
            };
            for body in reply {
                to_node.send(from_hub(body)).unwrap();
            }
        }
    }

    fn near_ids(view: &View<()>, x: f32, y: f32, r: f32) -> BTreeSet<u32> {
        view.near(x, y, r).map(|(id, ..)| id).collect()
    }

    fn world(entities: &[(u32, f32, f32)]) -> HashMap<u32, Entity<()>> {
        entities
            .iter()
            .map(|&(id, x, y)| (id, Entity::new(x, y, ())))
            .collect()
    }

    #[test]
    fn near_finds_entities_at_or_within_r_across_grid_cell_edges() {
        // (7, 8)은 격자 칸 경계 x = 8의 왼쪽, y = 8 위에 있다.
        let entities = world(&[
            (1, 7.0, 8.0),   // 찾는 쪽 자신
            (2, 9.0, 8.0),   // x 경계 너머, 거리 정확히 2
            (3, 9.01, 8.0),  // x 경계 너머, 2를 조금 넘는다
            (4, 7.0, 6.0),   // y 경계 아래, 거리 정확히 2
            (5, 8.5, 7.0),   // 대각선 이웃 격자 칸, 거리 약 1.8
            (6, 8.5, 6.5),   // 대각선 이웃 격자 칸, 거리 약 2.1
            (7, 16.0, 16.0), // 사각형 밖의 격자 칸
        ]);
        let view = View::new(&entities, 0);
        assert_eq!(near_ids(&view, 7.0, 8.0, 2.0), BTreeSet::from([1, 2, 4, 5]));
        assert_eq!(near_ids(&view, 7.0, 8.0, 0.0), BTreeSet::from([1]));
        // 반경이 격자 칸 한 변보다 크다. (16, 16)까지는 약 12.04다.
        assert_eq!(
            near_ids(&view, 7.0, 8.0, 12.0),
            BTreeSet::from([1, 2, 3, 4, 5, 6])
        );
        assert_eq!(
            near_ids(&view, 7.0, 8.0, 12.1),
            BTreeSet::from([1, 2, 3, 4, 5, 6, 7])
        );
        // (24, 16)과 x 거리 차이를 f32로 빼면 정확히 16이 되는, 경계 x = 8 바로 왼쪽의 entity
        let edge = world(&[(1, 8.0_f32.next_down(), 16.0)]);
        assert_eq!(
            near_ids(&View::new(&edge, 0), 24.0, 16.0, 16.0),
            BTreeSet::from([1])
        );
    }

    #[test]
    fn near_finds_entities_at_the_world_edges() {
        let world = world(&[
            (1, 0.0, 0.0),
            (2, WORLD_MAX, WORLD_MAX),
            (3, WORLD_MAX - 4.0, WORLD_MAX),
            (4, WORLD_MAX, 0.0),
        ]);
        let view = View::new(&world, 0);
        // 반경이 월드 밖으로 나간다.
        assert_eq!(near_ids(&view, 1.0, 1.0, 6.0), BTreeSet::from([1]));
        assert_eq!(
            near_ids(&view, WORLD_MAX - 1.0, WORLD_MAX - 1.0, 6.0),
            BTreeSet::from([2, 3])
        );
        assert_eq!(
            near_ids(&view, WORLD_MAX, WORLD_MAX, 0.0),
            BTreeSet::from([2])
        );
        assert_eq!(near_ids(&view, WORLD_MAX, 3.0, 3.0), BTreeSet::from([4]));
        assert!(near_ids(&View::new(&HashMap::new(), 0), 500.0, 500.0, 6.0).is_empty());
    }

    #[test]
    fn near_matches_measuring_every_entity() {
        let mut rng = StdRng::seed_from_u64(203);
        // 월드 전체에 흩은 entity와, 격자 칸 경계 위와 바로 양옆의 entity
        let mut points: Vec<(f32, f32)> = (0..2000)
            .map(|_| {
                (
                    rng.random_range(0.0..=WORLD_MAX),
                    rng.random_range(0.0..=WORLD_MAX),
                )
            })
            .collect();
        for _ in 0..1000 {
            let edge = |rng: &mut StdRng| {
                let v = CELL * rng.random_range(0..=CELLS) as f32;
                let v = [v - 0.01, v.next_down(), v, v.next_up(), v + 0.01][rng.random_range(0..5)];
                v.clamp(0.0, WORLD_MAX)
            };
            points.push((edge(&mut rng), edge(&mut rng)));
        }
        let world: HashMap<u32, Entity<()>> = points
            .iter()
            .enumerate()
            .map(|(id, &(x, y))| (id as u32, Entity::new(x, y, ())))
            .collect();
        let view = View::new(&world, 0);
        for i in 0..500 {
            // 반은 entity 자리에서, 반은 아무 데서나 찾는다.
            let (x, y) = if i % 2 == 0 {
                points[rng.random_range(0..points.len())]
            } else {
                (
                    rng.random_range(0.0..=WORLD_MAX),
                    rng.random_range(0.0..=WORLD_MAX),
                )
            };
            for r in [0.0, 1.0, 1.5, 2.0, 6.0, 8.0, 13.0, 40.0] {
                let all: BTreeSet<u32> = world
                    .iter()
                    .filter(|(_, e)| (e.x - x).powi(2) + (e.y - y).powi(2) <= r * r)
                    .map(|(&id, _)| id)
                    .collect();
                assert_eq!(near_ids(&view, x, y, r), all, "near({x}, {y}, {r})");
            }
        }
    }
}
