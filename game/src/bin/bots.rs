//! 사용: cargo run -p x2-game --bin bots -- <gw IP:포트> <봇 수> [목적지 사냥터 id]
//! 실행기의 `--stdin` 모드는 줄마다 목표 동접 수를 받고 EOF에 끝난다.
use std::{env, error::Error, io::BufRead, net::SocketAddr, process, time::Duration};

use prost::Message;
use prost::bytes::Bytes;
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinSet,
    time::{Instant, MissedTickBehavior, interval},
};
use x2::{
    SIM_TICK,
    client::{Session, is_entity_state, player_update},
    proto::{Packet, packet::Body},
};
use x2_game::proto::{
    Attack, Direction, HuntingGround, MapContent, MessageContent, Player, PlayerInput,
    message_content,
};

type Result<T, E = Box<dyn Error + Send + Sync>> = std::result::Result<T, E>;

struct Hunt {
    ground: HuntingGround,
    target: (f32, f32),
    position: Option<(f32, f32)>,
    last_tick: Option<u64>,
    moved_at: u64,
    detour_until: u64,
    direction: Direction,
    inside: bool,
}

impl Hunt {
    fn new(ground: HuntingGround) -> Self {
        Self {
            target: waypoint(ground),
            ground,
            position: None,
            last_tick: None,
            moved_at: 0,
            detour_until: 0,
            direction: Direction::None,
            inside: false,
        }
    }

    fn observe(&mut self, tick: u64, x: f32, y: f32) {
        self.last_tick = Some(tick);
        let g = self.ground;
        self.inside = (g.x0..=g.x1).contains(&x) && (g.y0..=g.y1).contains(&y);
        if self.position.replace((x, y)) != Some((x, y)) {
            self.moved_at = tick;
        } else if tick - self.moved_at >= 12 {
            // 같은 위치가 이어지면 옆으로 비켜 간 뒤 목적지를 다시 향한다.
            self.direction = match (self.direction, fastrand::bool()) {
                (Direction::Left | Direction::Right, true) => Direction::Up,
                (Direction::Left | Direction::Right, false) => Direction::Down,
                (_, true) => Direction::Right,
                (_, false) => Direction::Left,
            };
            self.detour_until = tick + fastrand::u64(20..100);
            self.moved_at = tick;
        }
        if tick < self.detour_until {
            return;
        }
        if self.inside && (self.target.0 - x).abs().max((self.target.1 - y).abs()) < 1. {
            self.target = waypoint(g);
        }
        let (dx, dy) = (self.target.0 - x, self.target.1 - y);
        self.direction = if dx.abs() > dy.abs() {
            if dx > 0. {
                Direction::Right
            } else {
                Direction::Left
            }
        } else if dy > 0. {
            Direction::Up
        } else {
            Direction::Down
        };
    }
}

fn waypoint(g: HuntingGround) -> (f32, f32) {
    (
        g.x0 + fastrand::f32() * (g.x1 - g.x0),
        g.y0 + fastrand::f32() * (g.y1 - g.y0),
    )
}

async fn bot(
    gw: SocketAddr,
    index: u16,
    destination: Option<u32>,
    mut stop: oneshot::Receiver<()>,
) -> Result<u64> {
    let mut session = Session::connect(gw).await?;
    let nickname = format!("b{:x}{index:02x}", process::id());
    let mut states = 0;
    let received = metrics::counter!("bot_entity_states_received_total");
    let mut published = 0;
    let mut ready = false;
    let mut hunt: Option<Hunt> = None;
    let mut frame = interval(SIM_TICK);
    frame.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut attack_at = Instant::now();
    let attack: Bytes = MessageContent {
        kind: Some(message_content::Kind::Attack(Attack {})),
    }
    .encode_to_vec()
    .into();
    let mut input = Vec::new();
    let mut exp = 0;
    loop {
        let packet = tokio::select! {
            packet = session.recv() => packet?,
            _ = frame.tick() => {
                received.increment(states - published);
                published = states;
                if !ready && session.player_id().is_some() && session.clock().is_some() {
                    metrics::gauge!("bots_ready").increment(1.);
                    ready = true;
                }
                if let (Some(h), Some(id)) = (&hunt, session.player_id()) && h.position.is_some() {
                    input.clear();
                    PlayerInput { direction: h.direction as i32 }.encode(&mut input)?;
                    session.input(&input, false)?;
                    let now = Instant::now();
                    if h.inside && now >= attack_at {
                        session.message(id, attack.clone())?;
                        attack_at = now + Duration::from_secs(1);
                    }
                }
                continue;
            }
            _ = &mut stop => break,
        };
        if is_entity_state(&packet) {
            states += 1;
            if let (Some(h), Some(id)) = (&mut hunt, session.player_id())
                && let Some(u) = player_update(packet, id)
                && h.last_tick.is_none_or(|last| u.tick > last)
            {
                h.observe(u.tick, u.x, u.y);
                let current = Player::decode(u.state)?.exp;
                if current > exp {
                    exp = current;
                    println!("{nickname} exp={exp}");
                }
            }
            continue;
        }
        match Packet::decode(packet)?.body {
            Some(Body::Map(map)) => {
                let map = MapContent::decode(map.content)?;
                let ground = match destination {
                    Some(id) => map
                        .grounds
                        .iter()
                        .find(|g| g.id == id)
                        .ok_or_else(|| format!("unknown hunting ground: {id}"))?,
                    None => {
                        fastrand::choice(map.grounds.iter()).ok_or("map has no hunting grounds")?
                    }
                };
                hunt = Some(Hunt::new(*ground));
                // 시작 지점의 광장에서 관찰자가 여러 플레이어를 구별할 수 있게 한다.
                let x = map.start_x as f32 + f32::from(index % 5) - 2.;
                let y = map.start_y as f32 + f32::from(index / 5 % 5) - 2.;
                session.spawn(nickname.clone(), x, y, Default::default())?;
            }
            Some(Body::SpawnRejected(reason)) => {
                return Err(format!("{nickname}: {:?}", reason.reason()).into());
            }
            _ => (),
        }
    }
    session.close().await?;
    received.increment(states - published);
    if ready {
        metrics::gauge!("bots_ready").decrement(1.);
    }
    Ok(states)
}

#[tokio::main]
async fn main() -> Result<()> {
    let usage = "usage: bots <gw IP:port> <count: 1..256 | --stdin> [destination ground id]";
    let mut args = env::args().skip(1);
    let gw = args.next().ok_or(usage)?.parse()?;
    let mode = args.next().ok_or(usage)?;
    let destination = args.next().map(|arg| arg.parse()).transpose()?;
    if args.next().is_some() {
        return Err(usage.into());
    }
    let managed = mode == "--stdin";
    let (tx, mut targets) = mpsc::unbounded_channel();
    let mut target: u16 = if managed {
        x2::metrics::init("0.0.0.0:9120".parse()?)?;
        metrics::gauge!("bots_ready").set(0.);
        metrics::counter!("bot_entity_states_received_total").absolute(0);
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        0
    } else {
        let count = mode.parse()?;
        if !(1..=256).contains(&count) {
            return Err(usage.into());
        }
        count
    };
    let mut stops = Vec::new();
    let mut bots = JoinSet::new();
    let mut states = 0;
    loop {
        stops.truncate(target.into());
        for index in stops.len() as u16..target {
            let (stop, stopping) = oneshot::channel();
            stops.push(stop);
            bots.spawn(bot(gw, index, destination, stopping));
        }
        tokio::select! {
            line = targets.recv(), if managed => {
                let Some(line) = line else { break };
                target = line?.parse()?;
                if target > 256 {
                    return Err("bot target must be 0..256".into());
                }
            }
            Some(result) = bots.join_next(), if !bots.is_empty() => states += result??,
            signal = tokio::signal::ctrl_c() => { signal?; break; }
        }
    }
    drop(stops);
    while let Some(result) = bots.join_next().await {
        states += result??;
    }
    println!("received EntityState: {states}");
    Ok(())
}
