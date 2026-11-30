use std::net::SocketAddr;
use std::time::Duration;

use bytes::Bytes;
use prost::Message;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior, sleep, sleep_until};
use tracing::info;
use x2::SIM_TICK;
use x2::error::Result;
use x2::net::{Channel, Event, PeerSender, udp};
use x2::proto::packet::Body;
use x2::proto::{Packet, TimeSync, Update};

// 첫 인자로 바꿀 수 있다(손실 프록시를 거칠 때).
const HUB_ADDR: &str = "127.0.0.1:9001";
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

/// 동기화 묶음을 보낸다. 답은 run이 events에서 받는다.
fn send_sync(hub: PeerSender, start: Instant) {
    tokio::spawn(async move {
        for _ in 0..SYNC_SAMPLES {
            let packet = Packet { body: Some(Body::TimeSync(TimeSync { node_time: micros(start) })) };
            if hub.send(Channel::Unreliable, Bytes::from(packet.encode_to_vec())).and_then(|()| hub.flush()).is_err() {
                return;
            }
            sleep(SYNC_GAP).await;
        }
    });
}

/// TimeSync 답이면 받은 순간 기준으로 샘플을 만들고, best보다 RTT가 작으면 바꾼다.
fn on_event(event: Event, start: Instant, best: &mut Option<Sample>) {
    let Event::Message { payload, .. } = event else {
        return;
    };
    let Ok(Packet {
        body: Some(Body::TimeSyncReply(reply)),
    }) = Packet::decode(payload)
    else {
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
    let mut offset = loop {
        send_sync(hub.clone(), start);
        let deadline = Instant::now() + SYNC_GAP * (SYNC_SAMPLES - 1) + SYNC_WAIT;
        loop {
            tokio::select! {
                event = events.recv() => match event {
                    Some(event) => on_event(event, start, &mut best),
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

    let mut e = Update { id: 1, x: 100.0, y: 500.0, vx: 200.0, vy: 0.0, tick: 0 };
    let dt = SIM_TICK.as_secs_f32();
    let mut resync = tokio::time::interval_at(Instant::now() + RESYNC_EVERY, RESYNC_EVERY);
    resync.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            // 기한이 지났으면 바로 돌아와, 밀린 tick을 연달아 돈다.
            _ = sleep_until(tick_start(start, n, offset)) => {
                advance(&mut e.x, &mut e.vx, dt);
                advance(&mut e.y, &mut e.vy, dt);
                e.tick = n;
                let packet = Packet { body: Some(Body::Update(e)) };
                // 연결이 끊기면(Ctrl-C, timeout) connect가 끝나며 송신 채널이 닫힌다.
                // tick을 마치며 flush해 net tick을 기다리지 않고 보낸다.
                if hub.send(Channel::Unreliable, Bytes::from(packet.encode_to_vec())).and_then(|()| hub.flush()).is_err() {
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
            Some(event) = events.recv() => on_event(event, start, &mut best),
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    x2::log::init();
    let start = Instant::now(); // node 시계의 0
    let hub_addr: SocketAddr = std::env::args()
        .nth(1)
        .as_deref()
        .unwrap_or(HUB_ADDR)
        .parse()
        .expect("hub 주소 형식: 127.0.0.1:9001");
    let socket = UdpSocket::bind("127.0.0.1:0").await?;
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
