use std::collections::HashMap;
use std::time::Duration;

use bytes::Bytes;
use prost::Message;
use serde::Deserialize;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior, sleep, sleep_until};
use tracing::{info, warn};
use x2::SIM_TICK;
use x2::error::Result;
use x2::net::{Channel, Event, PeerSender, udp};
use x2::proto::packet::Body;
use x2::proto::{Packet, TimeSync, Update};

const HUB_TIMEOUT: Duration = Duration::from_secs(10);
// net의 재전송·heartbeat 주기. 시뮬레이션 tick과는 뜻이 다르다.
const HUB_NET_TICK: Duration = Duration::from_millis(50);
const WORLD_MAX: f32 = 1000.0;
// 동기화 묶음: TimeSync를 SYNC_GAP 간격으로 하나씩 flush한다. 한 번에 flush하면 한 패킷에 묶여 샘플이 독립이 아니다.
const SYNC_SAMPLES: u32 = 8;
const SYNC_GAP: Duration = Duration::from_millis(10);
// 첫 동기화가 마지막 TimeSync 뒤 답을 모으는 시간. 손실 프록시의 최대 RTT(160ms)보다 길다.
const SYNC_WAIT: Duration = Duration::from_millis(200);
// 재동기화는 직전 묶음을 다음 묶음을 보낼 때 마감한다.
const RESYNC_EVERY: Duration = Duration::from_secs(5);
// 새 offset이 쓰는 offset과 이만큼 넘게 다를 때만 바꾼다. 측정 잡음(localhost 1ms 미만)은 따르지 않는다.
const RESYNC_THRESHOLD_US: i64 = 2_000;

/// 좌표 하나를 dt만큼 움직이고, 월드 끝(0, WORLD_MAX)을 넘으면 넘은 만큼 되돌려 튕긴다.
fn advance(p: &mut f32, v: &mut f32, dt: f32) {
    *p += *v * dt;
    if *p < 0.0 {
        *p = -*p;
        *v = -*v;
    } else if *p > WORLD_MAX {
        *p = 2.0 * WORLD_MAX - *p;
        *v = -*v;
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
                .send(Channel::Unreliable, Bytes::from(packet.encode_to_vec()))
                .and_then(|()| hub.flush())
                .is_err()
            {
                return;
            }
            sleep(SYNC_GAP).await;
        }
    });
}

/// TimeSyncReploy는 받는 즉시 동기화 샘플을 만들고, 가장 작은 RTT를 best로 갱신한다.
/// 다른 메시지는 pending에 추가한다.
fn on_event(event: Event, start: Instant, best: &mut Option<Sample>, pending: &mut Vec<Body>) {
    let Event::Message { payload, .. } = event else {
        return;
    };
    let Ok(Packet { body: Some(body) }) = Packet::decode(payload) else {
        return;
    };
    let Body::TimeSyncReply(reply) = body else {
        pending.push(body);
        return;
    };
    let recv = micros(start);
    let rtt = recv - reply.node_time;
    let offset = (reply.hub_time + rtt / 2) as i64 - recv as i64;
    if best.is_none_or(|b| rtt < b.rtt) {
        *best = Some(Sample { rtt, offset });
    }
}

/// 첫 동기화를 마치고 hub 시계에 맞춰 tick을 돈다. 연결이 끊기면 돌아온다.
async fn run(hub: PeerSender, mut events: mpsc::UnboundedReceiver<Event>, start: Instant) {
    // 첫 동기화: 답이 하나라도 올 때까지 묶음을 보낸다. 그 전에는 시뮬레이션을 시작하지 않는다.
    let mut best = None;
    let mut pending = Vec::new(); // tick 시작에 반영할 hub 메시지
    let mut offset = loop {
        send_sync(hub.clone(), start);
        let deadline = Instant::now() + SYNC_GAP * (SYNC_SAMPLES - 1) + SYNC_WAIT;
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(event) => on_event(event, start, &mut best, &mut pending),
                    None => return,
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

    let mut me = None; // 내 node 번호. Welcome을 반영하면 정해진다.
    let mut entities: HashMap<u32, Update> = HashMap::new(); // 아는 entity의 최신 상태
    let mut authority: HashMap<u32, u32> = HashMap::new(); // entity id → 권한 node 번호
    let dt = SIM_TICK.as_secs_f32();
    let mut resync = tokio::time::interval_at(Instant::now() + RESYNC_EVERY, RESYNC_EVERY);
    // 매번 tick이 깨어나는 순간을 기점으로 다시 interval만큼 대기
    resync.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            // 기한이 지났으면 바로 돌아와, 밀린 tick을 연달아 돈다.
            _ = sleep_until(tick_start(start, n, offset)) => {
                for body in pending.drain(..) {
                    match body {
                        // 자기 구역 가운데에 구 하나를 만든다. id는 node끼리 겹치지 않는다.
                        Body::Welcome(w) => {
                            info!(node = w.node, tick = n, "welcome");
                            me = Some(w.node);
                            let id = w.node + 1;
                            entities.insert(id, Update { id, x: 250.0 + 500.0 * w.node as f32, y: 500.0, vx: 200.0, vy: 0.0, tick: 0 });
                            authority.insert(id, w.node);
                        }
                        Body::Update(u) => {
                            entities.insert(u.id, u);
                        }
                        Body::Authority(a) => {
                            info!(id = a.id, node = a.node, tick = n, "authority");
                            authority.insert(a.id, a.node);
                        }
                        body => warn!(?body, "unexpected packet"),
                    }
                }
                // 자기 권한인 entity만 움직인다. 넘겨받은 entity는 저장된 속도로 이어서 움직인다.
                for (id, node) in &authority {
                    if Some(*node) == me
                        && let Some(e) = entities.get_mut(id)
                    {
                        advance(&mut e.x, &mut e.vx, dt);
                        advance(&mut e.y, &mut e.vy, dt);
                        e.tick = n;
                        let packet = Packet { body: Some(Body::Update(*e)) };
                        // 연결이 끊기면(Ctrl-C, timeout) connect가 끝나며 송신 채널이 닫힌다.
                        if hub.send(Channel::Unreliable, Bytes::from(packet.encode_to_vec())).is_err() {
                            return;
                        }
                    }
                }
                // tick을 마치며 flush해 net tick을 기다리지 않고 보낸다.
                if hub.flush().is_err() {
                    return;
                }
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
            Some(event) = events.recv() => on_event(event, start, &mut best, &mut pending),
        }
    }
}

/// `--config`로 읽는 node 설정. 빠진 값은 기본값이다.
#[derive(Deserialize)]
#[serde(default)]
struct Config {
    hub_addr: String, // 붙을 hub 주소. 손실 프록시를 거칠 때는 프록시 주소다.
}

impl Default for Config {
    fn default() -> Self {
        Self { hub_addr: "127.0.0.1:9001".into() }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let start = Instant::now(); // node 시계의 0
    let config: Config = x2::config::load()?;
    let hub_addr = x2::config::resolve(&config.hub_addr).await?;
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    let (events_tx, mut events_rx) = mpsc::unbounded_channel();
    let conn = tokio::spawn(udp::connect(
        socket,
        hub_addr,
        events_tx,
        tokio::signal::ctrl_c(),
        HUB_TIMEOUT,
        HUB_NET_TICK,
    ));
    // connect가 Connected 없이 끝나면(Timeout) None이 온다.
    if let Some(Event::Connected { tx: hub, .. }) = events_rx.recv().await {
        info!(addr = %hub_addr, "connected to hub");
        run(hub, events_rx, start).await;
    }
    conn.await.expect("udp::connect panicked")
}
