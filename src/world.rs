//! 월드 계층의 node 쪽: hub 시계 동기화, sim tick 루프. 게임은 `Game`으로 꽂는다(docs/adr/0009).

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::time::Duration;

use bytes::{Bytes, BytesMut};
use metrics::histogram;
use prost::Message;
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior, sleep, sleep_until};
use tracing::{info, warn};

use crate::SIM_TICK;
use crate::metrics::{SIM_TICK_DURATION, SIM_TICK_START_DELAY};
use crate::net::{Channel, DisconnectReason, Event, PeerSender};
use crate::proto::packet::Body;
use crate::proto::{Join, Packet, TimeSync, Update};

/// 월드의 한 변. 좌표는 x, y 모두 0 이상 WORLD_MAX 이하다.
pub const WORLD_MAX: f32 = 1000.0;
// 동기화 묶음: TimeSync를 SYNC_GAP 간격으로 하나씩 flush한다. 한 번에 flush하면 한 패킷에 묶여 샘플이 독립이 아니다.
const SYNC_SAMPLES: u32 = 8;
const SYNC_GAP: Duration = Duration::from_millis(10);
// 첫 동기화가 마지막 TimeSync 뒤 답을 모으는 시간. 손실 프록시의 최대 RTT(160ms)보다 길다.
const SYNC_WAIT: Duration = Duration::from_millis(200);
// 재동기화는 직전 묶음을 다음 묶음을 보낼 때 마감한다.
const RESYNC_EVERY: Duration = Duration::from_secs(5);
// 새 offset이 쓰는 offset과 이만큼 넘게 다를 때만 바꾼다. 측정 잡음(localhost 1ms 미만)은 따르지 않는다.
const RESYNC_THRESHOLD_US: i64 = 2_000;
// Update를 쓰는 버퍼 덩어리. net의 송수신 버퍼 덩어리와 같은 크기다.
const UPDATE_BUF: usize = 64 * 1024;

/// p가 범위 a 이상 b 미만 안인가. b가 WORLD_MAX면 그것도 포함한다. hub와 node가 구역의 범위를 이 뜻으로 읽는다.
pub fn within([a, b]: [f32; 2], p: f32) -> bool {
    p >= a && (p < b || b == WORLD_MAX)
}

/// 게임 계층. entity가 무엇이고 한 sim tick에 무엇을 하는지 정한다.
pub trait Game {
    /// `Update.state`에 싣는 게임 상태
    type State: Message + Default;
    /// (x, y)에 만들 entity 하나의 게임 상태를 돌려준다. id와 위치는 월드 계층이 정한다.
    fn spawn(&mut self, x: f32, y: f32) -> Self::State;
    /// 클라이언트가 보낸 입력의 내용을 그 entity의 게임 상태에 적는다(docs/adr/0014).
    fn input(&mut self, state: &mut Self::State, content: Bytes);
    /// entity 하나를 dt초만큼 움직인다.
    fn step(&mut self, x: &mut f32, y: &mut f32, state: &mut Self::State, dt: f32);
}

/// node가 아는 entity 하나. 게임 상태는 받을 때 한 번 푼다.
struct Entity<S> {
    x: f32,
    y: f32,
    state: S,
    seq: u32, // 게임에 넘긴 마지막 입력의 번호. 다른 node가 움직이는 동안에는 Update로 다시 만들어져 0이다.
}

/// 맡은 구역에서 node가 있는 단계. ZoneOwner가 바꾸고, tick마다 step할지와 끝낼지를 정한다(docs/adr/0010).
#[derive(Clone, Copy)]
enum Phase {
    /// Join을 보냈고 내 ZoneOwner를 기다린다.
    Joining,
    /// from_tick부터 구역의 entity를 움직인다.
    Owning { from_tick: u64 },
    /// 다른 node가 until_tick부터 맡는다. 그 전 tick까지 움직이고 끝낸다.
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

/// node 시계: start부터 흐른 µs
fn micros(start: Instant) -> u64 {
    start.elapsed().as_micros() as u64
}

/// tick n이 시작하는 node 시각. hub 시각 n × SIM_TICK에서 offset을 뺀다.
fn tick_start(start: Instant, n: u64, offset: i64) -> Instant {
    start + Duration::from_micros((n as i64 * SIM_TICK.as_micros() as i64 - offset) as u64)
}

/// TimeSync 답 하나. offset = hub 시계 − node 시계(µs)
#[derive(Clone, Copy)]
struct Sample {
    rtt: u64,
    offset: i64,
}

/// TimeSync 패킷 묶음을 보낸다. 답은 run이 events에서 받는다.
fn send_sync(hub: PeerSender, start: Instant) {
    tokio::spawn(async move {
        for _ in 0..SYNC_SAMPLES {
            let packet = Packet {
                body: Some(Body::TimeSync(TimeSync {
                    node_time: micros(start),
                })),
            };
            if hub
                .send_now(Channel::Unreliable, Bytes::from(packet.encode_to_vec()))
                .is_err()
            {
                return;
            }
            sleep(SYNC_GAP).await;
        }
    });
}

/// TimeSyncReploy는 받는 즉시 동기화 샘플을 만들고, 가장 작은 RTT를 best로 갱신한다.
/// Probe는 받는 즉시 그대로 돌려보낸다. tick 시작까지 미루면 그 대기가 hub가 재는 RTT에 섞인다.
/// 다른 메시지는 pending에 추가한다. hub 연결이 끝났으면 그 이유를 돌려준다. event가 None이면 connect가 끝나 events가 닫힌 것이다.
fn on_event(
    event: Option<Event>,
    hub: &PeerSender,
    start: Instant,
    best: &mut Option<Sample>,
    pending: &mut Vec<Body>,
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
    let reply = match body {
        Body::TimeSyncReply(reply) => reply,
        Body::Probe(_) => {
            if let Err(e) = hub.send_now(Channel::Unordered, payload) {
                warn!(error = %e, "send probe failed");
            }
            return None;
        }
        body => {
            pending.push(body);
            return None;
        }
    };
    let recv = micros(start);
    let rtt = recv - reply.node_time;
    let offset = (reply.hub_time + rtt / 2) as i64 - recv as i64;
    if best.is_none_or(|b| rtt < b.rtt) {
        *best = Some(Sample { rtt, offset });
    }
    None
}

/// Update에서 entity를 푼다. 게임 상태를 풀지 못하면 warn을 남기고 None이다.
fn decode<S: Message + Default>(u: Update) -> Option<Entity<S>> {
    match S::decode(u.state) {
        Ok(state) => Some(Entity {
            x: u.x,
            y: u.y,
            state,
            seq: 0,
        }),
        Err(e) => {
            warn!(id = u.id, error = %e, "bad game state");
            None
        }
    }
}

/// run이 끝난 이유. node의 종료 코드를 정한다.
pub enum End {
    /// 다른 node가 구역을 맡는 tick이 왔다.
    HandedOff,
    /// hub가 join을 거절했다.
    Rejected,
    /// hub 연결이 끝났다. Ctrl-C로 끝냈으면 `Shutdown`, connect가 소켓 I/O 오류로 끝났으면 `Error`다.
    Disconnected(DisconnectReason),
}

/// 첫 동기화를 마치고 구역 zone으로 join하고, hub 시계에 맞춰 tick을 돌며, hub가 정한 tick부터 위치가 맡은 구역 안인 entity를 game으로 움직인다.
/// 연결이 끊기거나, join이 거절되거나, 다른 node가 구역을 맡는 tick이 오면 그 이유를 돌려준다.
/// events는 빌려 받는다. 돌아온 뒤에도 events가 열려 있어야 connect가 hub에 disconnect를 보내고 끝난다.
pub async fn run<G: Game>(
    hub: PeerSender,
    events: &mut mpsc::UnboundedReceiver<Event>,
    start: Instant,
    zone: u32,
    mut game: G,
) -> End {
    // 첫 동기화: 답이 하나라도 올 때까지 묶음을 보낸다. 그 전에는 시뮬레이션을 시작하지 않는다.
    let mut best = None;
    let mut pending = Vec::new(); // tick 시작에 반영할 hub 메시지
    let mut offset = loop {
        send_sync(hub.clone(), start);
        let deadline = Instant::now() + SYNC_GAP * (SYNC_SAMPLES - 1) + SYNC_WAIT;
        loop {
            tokio::select! {
                event = events.recv() => if let Some(reason) = on_event(event, &hub, start, &mut best, &mut pending) {
                    return End::Disconnected(reason);
                },
                _ = sleep_until(deadline) => break,
            }
        }
        if let Some(sample) = best.take() {
            break sample.offset;
        }
    };
    // 다음 hub tick부터 돈다.
    let mut n = ((micros(start) as i64 + offset) / SIM_TICK.as_micros() as i64 + 1) as u64;
    info!(offset_us = offset, tick = n, "synced");
    // hub는 join한 node의 tick이 이미 돌고 있다고 보고 소유를 넘길 tick을 정한다. 그래서 동기화를 마친 뒤 보낸다.
    let join = Packet {
        body: Some(Body::Join(Join { zone })),
    };
    // 첫 sim tick의 flush에 실려 나간다. 송신이 실패하면 connect가 끝난 것이다. 끝난 이유는 events(Disconnected 또는 닫힘)로 온다.
    let _ = hub.send(Channel::Ordered, Bytes::from(join.encode_to_vec()));

    let mut me = None; // Welcome이 알려 준 내 node id
    let mut phase = Phase::Joining;
    let mut range = None; // 맡은 구역의 x 범위와 y 범위. Welcome을 반영하면 정해진다.
    let mut despawned = Vec::new(); // Welcome 전에 받은 Despawn id. 스냅샷에서 되살리지 않는다.
    let mut entities: HashMap<u32, Entity<G::State>> = HashMap::new(); // 아는 entity의 최신 상태
    let dt = SIM_TICK.as_secs_f32();
    let mut resync = tokio::time::interval_at(Instant::now() + RESYNC_EVERY, RESYNC_EVERY);
    // 매번 tick이 깨어나는 순간을 기점으로 다시 interval만큼 대기
    resync.set_missed_tick_behavior(MissedTickBehavior::Delay);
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
                            info!(node = w.node, zone, x_min = w.x_min, x_max = w.x_max, y_min = w.y_min, y_max = w.y_max, entities = w.entities.len(), tick = n, "welcome");
                            me = Some(w.node);
                            range = Some(([w.x_min, w.x_max], [w.y_min, w.y_max]));
                            // Welcome은 Large라 뒤에 보낸 Spawn·Update·Despawn이 먼저 와 있을 수 있다. 그쪽이 더 새 상태다.
                            for u in w.entities {
                                if !despawned.contains(&u.id)
                                    && let Entry::Vacant(slot) = entities.entry(u.id)
                                    && let Some(e) = decode(u)
                                {
                                    slot.insert(e);
                                }
                            }
                        }
                        Body::Spawn(s) => {
                            info!(id = s.id, x = s.x, y = s.y, tick = n, "spawn");
                            entities.insert(s.id, Entity { x: s.x, y: s.y, state: game.spawn(s.x, s.y), seq: 0 });
                        }
                        Body::Despawn(d) => {
                            info!(id = d.id, tick = n, "despawn");
                            entities.remove(&d.id);
                            if range.is_none() {
                                despawned.push(d.id);
                            }
                        }
                        Body::Update(u) => {
                            let id = u.id;
                            if let Some(e) = decode(u) {
                                entities.insert(id, e);
                            }
                        }
                        // 앞서 받은 것보다 번호가 큰 입력만 게임에 넘긴다. 늦게 온 옛 입력이 새 입력을 덮지 않는다(docs/adr/0014).
                        Body::Input(i) => {
                            if let Some(e) = entities.get_mut(&i.id)
                                && i.seq > e.seq
                            {
                                e.seq = i.seq;
                                game.input(&mut e.state, i.content);
                            }
                        }
                        // hub는 Welcome을 모두 받은 node에만 소유를 넘기므로, 내 node id는 이미 안다.
                        Body::ZoneOwner(o) if o.zone == zone => {
                            info!(zone, node = o.node, from_tick = o.from_tick, tick = n, "zone owner");
                            phase = if Some(o.node) == me { Phase::Owning { from_tick: o.from_tick } } else { Phase::Leaving { until_tick: o.from_tick } };
                        }
                        Body::ZoneOwner(_) => {}
                        Body::JoinRejected(_) => return End::Rejected,
                        body => warn!(?body, "unexpected packet"),
                    }
                }
                if let Phase::Leaving { until_tick } = phase
                    && n >= until_tick
                {
                    info!(zone, tick = n, "zone handed off");
                    return End::HandedOff;
                }
                // 위치가 맡은 구역 안인 entity만 움직인다. 넘겨받은 entity는 받은 게임 상태에서 이어서 움직인다.
                if phase.steps(n)
                    && let Some((xs, ys)) = range
                {
                    let inside = |x: f32, y: f32| within(xs, x) && within(ys, y);
                    for (id, e) in &mut entities {
                        if !inside(e.x, e.y) {
                            continue;
                        }
                        game.step(&mut e.x, &mut e.y, &mut e.state, dt);
                        // 구역을 넘는 Update를 잃으면 어느 node도 이 entity를 움직이지 않으므로 Ordered로 보낸다.
                        let channel = if inside(e.x, e.y) { Channel::Unreliable } else { Channel::Ordered };
                        let head = Update { id: *id, tick: n, x: e.x, y: e.y, state: Bytes::new() };
                        head.encode_head(e.state.encoded_len(), &mut buf);
                        e.state.encode(&mut buf).expect("BytesMut grows to fit");
                        let _ = hub.send(channel, buf.split().freeze());
                    }
                }
                // tick을 마치며 flush해 net tick을 기다리지 않고 보낸다.
                let _ = hub.flush();
                histogram!(SIM_TICK_DURATION).record(woke.elapsed());
                histogram!(SIM_TICK_START_DELAY).record(woke.duration_since(due));
                n += 1;
            }
            _ = resync.tick() => {
                if let Some(sample) = best.take()
                    && (sample.offset - offset).abs() > RESYNC_THRESHOLD_US
                {
                    info!(from_us = offset, to_us = sample.offset, tick = n, "offset moved");
                    offset = sample.offset;
                }
                send_sync(hub.clone(), start);
            }
            event = events.recv() => if let Some(reason) = on_event(event, &hub, start, &mut best, &mut pending) {
                return End::Disconnected(reason);
            },
        }
    }
}
