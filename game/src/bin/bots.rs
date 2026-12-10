//! 사용: cargo run -p x2-game --bin bots -- <gw IP:포트> <봇 수 | --stdin> [목적지 사냥터 id]
//! `--stdin`은 줄마다 `<목표 수> [x y]...`를 받고 EOF에 끝난다. 새 봇은 차례로 지정한 자리에,
//! 자리가 모자라면 시작 광장에 spawn한다. 사냥터를 지정하지 않으면 가장 가까운 사냥터로 간다.
use std::{collections::HashMap, env, error::Error, io::BufRead, net::SocketAddr, time::Duration};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use prost::Message;
use prost::bytes::Bytes;
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinSet,
    time::{Instant, MissedTickBehavior, interval},
};
use x2::{
    SIM_TICK,
    client::Session,
    proto::{Packet, Update, packet::Body},
};
use x2_game::proto::{
    Attack, Direction, HuntingGround, MapContent, MessageContent, MonsterSpec, Player, PlayerInput,
    message_content, player::Kind,
};

type Result<T, E = Box<dyn Error + Send + Sync>> = std::result::Result<T, E>;

const STALL_TICKS: u64 = 12;

struct Hunt {
    ground: HuntingGround,
    target: (f32, f32),
    position: Option<(f32, f32)>,
    last_tick: Option<u64>,
    moved_at: u64,
    detour_until: u64,
    direction: Direction,
    inside: bool,
    player_size: f32,
    npc_size: f32,
    monsters: Vec<MonsterSpec>,
    ground_monsters: HashMap<u32, (u64, bool)>,
    retreating: bool,
    max_separation: f32,
    overlaps: HashMap<u32, u64>,
}

impl Hunt {
    fn new(ground: HuntingGround, map: MapContent) -> Self {
        let largest = map
            .monsters
            .iter()
            .map(|m| m.body_size)
            .fold(map.player_body_size.max(map.npc_body_size), f32::max);
        Self {
            target: waypoint(ground),
            ground,
            position: None,
            last_tick: None,
            moved_at: 0,
            detour_until: 0,
            direction: Direction::None,
            inside: false,
            player_size: map.player_body_size,
            npc_size: map.npc_body_size,
            monsters: map.monsters,
            ground_monsters: HashMap::new(),
            retreating: false,
            max_separation: (map.player_body_size + largest) * 0.5,
            overlaps: HashMap::new(),
        }
    }

    fn observe_other(&mut self, u: Update) -> Result<()> {
        let p = Player::decode(u.state)?;
        if let Some(Kind::Monster(m)) = &p.kind
            && m.ground == self.ground.id
        {
            let seen = self.ground_monsters.entry(u.id).or_default();
            if u.tick >= seen.0 {
                *seen = (u.tick, p.hp > 0);
            }
        }
        let Some((x, y)) = self.position else {
            return Ok(());
        };
        if self.last_tick.is_some_and(|tick| u.tick < tick)
            || self.overlaps.get(&u.id).is_some_and(|&tick| u.tick < tick)
        {
            return Ok(());
        }
        let gap = (u.x - x).abs().max((u.y - y).abs());
        if gap < self.max_separation {
            let size = match p.kind {
                None => self.player_size,
                Some(Kind::Npc(_)) => self.npc_size,
                Some(Kind::Monster(m)) => self.monsters[m.species() as usize].body_size,
                _ => 0.,
            };
            if p.hp > 0 && size > 0. && gap < (self.player_size + size) * 0.5 {
                self.overlaps.insert(u.id, u.tick);
                return Ok(());
            }
        }
        self.overlaps.remove(&u.id);
        Ok(())
    }

    fn observe(&mut self, tick: u64, x: f32, y: f32) {
        self.last_tick = Some(tick);
        let g = self.ground;
        self.inside = (g.x0..=g.x1).contains(&x) && (g.y0..=g.y1).contains(&y);
        let retreat = !self.ground_monsters.is_empty()
            && self.ground_monsters.values().all(|&(_, alive)| !alive);
        if retreat != self.retreating {
            self.retreating = retreat;
            self.detour_until = tick;
            self.moved_at = tick;
        }
        if self.position.replace((x, y)) != Some((x, y)) {
            self.moved_at = tick;
            self.overlaps.clear();
        } else if self.direction != Direction::None && tick - self.moved_at >= STALL_TICKS {
            let overlaps = self.overlaps.values().any(|&seen| seen >= tick - 1);
            self.detour_until = if retreat
                || overlaps
                || x2_game::map::terrain_blocks_player_step(x, y, self.direction)
            {
                self.direction = match (self.direction, fastrand::bool()) {
                    (Direction::Left | Direction::Right, true) => Direction::Up,
                    (Direction::Left | Direction::Right, false) => Direction::Down,
                    (_, true) => Direction::Right,
                    (_, false) => Direction::Left,
                };
                tick + fastrand::u64(20..100)
            } else {
                tick
            };
            self.moved_at = tick;
            self.overlaps.clear();
        }
        if retreat {
            let (distance, outward) = [
                (x - g.x0, Direction::Left),
                (g.x1 - x, Direction::Right),
                (y - g.y0, Direction::Down),
                (g.y1 - y, Direction::Up),
            ]
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
            if distance <= -self.monsters[g.species() as usize].body_size {
                self.direction = Direction::None;
                self.detour_until = tick;
            } else if tick >= self.detour_until {
                self.direction = outward;
            }
            return;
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

fn choose_ground(
    grounds: &[HuntingGround],
    destination: Option<u32>,
    (x, y): (f32, f32),
) -> Result<HuntingGround> {
    if let Some(id) = destination {
        return grounds
            .iter()
            .find(|g| g.id == id)
            .copied()
            .ok_or_else(|| format!("unknown hunting ground: {id}").into());
    }
    let distance_squared = |g: &HuntingGround| {
        let dx = x - x.clamp(g.x0, g.x1);
        let dy = y - y.clamp(g.y0, g.y1);
        dx * dx + dy * dy
    };
    grounds
        .iter()
        .min_by(|a, b| distance_squared(a).total_cmp(&distance_squared(b)))
        .copied()
        .ok_or_else(|| "map has no hunting grounds".into())
}

fn nickname(pid: u32, serial: u32) -> String {
    let id = (u64::from(pid) << 32) | u64::from(serial);
    let mut name = String::with_capacity("봇".len() + 11);
    name.push('봇');
    URL_SAFE_NO_PAD.encode_string(id.to_be_bytes(), &mut name);
    name
}

fn default_spawn(map: &MapContent, index: u16) -> (f32, f32) {
    (
        map.start_x as f32 + f32::from(index % 16) * 2. - 15.,
        map.start_y as f32 + f32::from(index / 16) * 2. - 15.,
    )
}

async fn bot(
    gw: SocketAddr,
    index: u16,
    serial: u32,
    position: Option<(f32, f32)>,
    destination: Option<u32>,
    mut stop: oneshot::Receiver<()>,
) -> u64 {
    let nickname = nickname(std::process::id(), serial);
    let mut states = 0;
    let received = metrics::counter!("bot_entity_states_received_total");
    let mut published = 0;
    let mut ready = false;
    let result: Result<()> = async {
        let mut session = Session::connect(gw).await?;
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
            match Packet::decode(packet)?.body {
                Some(Body::EntityState(state)) => {
                    states += 1;
                    let (Some(h), Some(id), Some(u)) =
                        (&mut hunt, session.player_id(), state.update)
                    else {
                        continue;
                    };
                    if u.id != id {
                        h.observe_other(u)?;
                        continue;
                    }
                    if h.last_tick.is_some_and(|last| u.tick <= last) {
                        continue;
                    }
                    h.observe(u.tick, u.x, u.y);
                    let current = Player::decode(u.state)?.exp;
                    if current > exp {
                        exp = current;
                        println!("{nickname} exp={exp}");
                    }
                }
                Some(Body::Map(map)) => {
                    let map = MapContent::decode(map.content)?;
                    let (x, y) = position.unwrap_or_else(|| default_spawn(&map, index));
                    let ground = choose_ground(&map.grounds, destination, (x, y))?;
                    hunt = Some(Hunt::new(ground, map));
                    session.spawn(nickname.clone(), x, y, Default::default())?;
                }
                Some(Body::Despawn(d)) => {
                    if let Some(h) = &mut hunt {
                        h.overlaps.remove(&d.id);
                    }
                }
                Some(Body::SpawnRejected(reason)) => {
                    return Err(format!("spawn rejected: {:?}", reason.reason()).into());
                }
                _ => (),
            }
        }
        session.close().await?;
        Ok(())
    }
    .await;
    drop(stop);
    received.increment(states - published);
    if ready {
        metrics::gauge!("bots_ready").decrement(1.);
    }
    if let Err(error) = result {
        metrics::counter!("bots_ended_total").increment(1);
        eprintln!("{nickname} ended: {error}");
    }
    states
}

fn apply_target(
    line: &str,
    current: u16,
    mut add: impl FnMut(u16, Option<(f32, f32)>),
) -> Result<u16> {
    let mut words = line.split_whitespace();
    let target = words.next().ok_or("missing bot target")?.parse()?;
    if target > 1024 {
        return Err("bot target must be 0..1024".into());
    }
    for index in current..target {
        let position = match words.next() {
            Some(x) => Some((x.parse()?, words.next().ok_or("missing spawn y")?.parse()?)),
            None => None,
        };
        add(index, position);
    }
    Ok(target)
}

#[tokio::main]
async fn main() -> Result<()> {
    let usage = "usage: bots <gw IP:port> <count: 1..1024 | --stdin> [destination ground id]";
    let mut args = env::args().skip(1);
    let gw = args.next().ok_or(usage)?.parse()?;
    let mode = args.next().ok_or(usage)?;
    let destination = args.next().map(|arg| arg.parse()).transpose()?;
    if args.next().is_some() {
        return Err(usage.into());
    }
    let managed = mode == "--stdin";
    let (tx, mut targets) = mpsc::unbounded_channel();
    if managed {
        x2::metrics::init("0.0.0.0:9120".parse()?)?;
        metrics::gauge!("bots_ready").set(0.);
        metrics::counter!("bots_ended_total").absolute(0);
        metrics::counter!("bot_entity_states_received_total").absolute(0);
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    } else {
        let count: u16 = mode.parse()?;
        if !(1..=1024).contains(&count) {
            return Err(usage.into());
        }
        tx.send(Ok(mode))?;
    }
    let mut stops: Vec<oneshot::Sender<()>> = Vec::new();
    let mut bots = JoinSet::new();
    let mut states = 0;
    let mut serial = 0;
    loop {
        tokio::select! {
            line = targets.recv() => {
                let Some(line) = line else { break };
                stops.retain(|stop| !stop.is_closed());
                let target = apply_target(&line?, stops.len() as u16, |index, position| {
                    let (stop, stopping) = oneshot::channel();
                    stops.push(stop);
                    bots.spawn(bot(gw, index, serial, position, destination, stopping));
                    serial += 1;
                })?;
                stops.truncate(target.into());
            }
            Some(result) = bots.join_next(), if !bots.is_empty() => {
                states += result?;
                if !managed && bots.is_empty() {
                    break;
                }
            }
            signal = tokio::signal::ctrl_c() => { signal?; break; }
        }
    }
    drop(stops);
    while let Some(result) = bots.join_next().await {
        states += result?;
    }
    println!("received EntityState: {states}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hunting() -> Hunt {
        Hunt::new(
            HuntingGround {
                id: 7,
                x0: 500.,
                x1: 506.,
                y0: 502.,
                y1: 504.,
                species: x2_game::proto::MonsterSpecies::Ranged as i32,
                ..Default::default()
            },
            MapContent {
                monsters: vec![
                    MonsterSpec::default(),
                    MonsterSpec {
                        body_size: 2.5,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
        )
    }

    fn monster(id: u32, tick: u64, ground: u32, hp: u32) -> Update {
        Update {
            id,
            tick,
            state: Player {
                hp,
                kind: Some(Kind::Monster(x2_game::proto::Monster {
                    ground,
                    ..Default::default()
                })),
                ..Default::default()
            }
            .encode_to_vec()
            .into(),
            ..Default::default()
        }
    }

    #[test]
    fn hunt_retreats_and_waits_when_all_seen_ground_monsters_are_dead() {
        let mut hunt = hunting();
        hunt.observe_other(monster(10, 1, 7, 5)).unwrap();
        hunt.observe_other(monster(11, 1, 7, 0)).unwrap();
        hunt.observe(2, 495., 503.);
        assert_eq!(hunt.direction, Direction::Right);
        hunt.observe_other(monster(10, 2, 7, 0)).unwrap();
        hunt.observe_other(monster(12, 2, 8, 5)).unwrap();
        for (tick, x) in [(3, 500.), (4, 499.), (5, 497.75)] {
            hunt.observe(tick, x, 503.);
            assert_eq!(hunt.direction, Direction::Left);
        }
        for tick in 6..30 {
            hunt.observe(tick, 497.5, 503.);
            assert_eq!(hunt.direction, Direction::None);
        }
    }

    #[test]
    fn a_living_ground_monster_sends_a_retreating_hunt_back_to_the_ground() {
        let mut hunt = hunting();
        hunt.observe_other(monster(10, 1, 7, 0)).unwrap();
        hunt.observe(1, 498.5, 503.);
        assert_eq!(hunt.direction, Direction::Left);
        hunt.observe(1 + STALL_TICKS, 498.5, 503.);
        assert!(matches!(hunt.direction, Direction::Up | Direction::Down));
        hunt.observe_other(monster(10, 15, 7, 5)).unwrap();
        hunt.observe_other(monster(10, 14, 7, 0)).unwrap();
        hunt.observe(16, 498.5, 503.);
        assert_eq!(hunt.direction, Direction::Right);
    }

    #[test]
    fn hunt_approaches_until_it_sees_a_monster_from_its_ground() {
        let mut hunt = hunting();
        hunt.observe(1, 495., 503.);
        assert_eq!(hunt.direction, Direction::Right);
        hunt.observe_other(monster(10, 2, 8, 0)).unwrap();
        hunt.observe(2, 496., 503.);
        assert_eq!(hunt.direction, Direction::Right);
    }

    #[test]
    fn a_hunt_stalled_on_open_terrain_keeps_facing_its_target() {
        let mut hunt = Hunt::new(
            HuntingGround {
                x0: 510.,
                x1: 510.,
                y0: 495.,
                y1: 495.,
                ..Default::default()
            },
            MapContent::default(),
        );
        for tick in 1..=30 {
            hunt.observe(tick, 495., 495.);
            assert_eq!(hunt.direction, Direction::Right);
        }
    }

    #[test]
    fn a_stalled_hunt_detours_only_when_inside_a_living_monsters_body() {
        for (dx, hp, detour) in [(1.25, 30, true), (1.5, 30, false), (1.25, 0, false)] {
            let ground = HuntingGround {
                id: 7,
                x0: 510.,
                x1: 510.,
                y0: 495.,
                y1: 495.,
                ..Default::default()
            };
            let map = MapContent {
                player_body_size: 1.,
                monsters: vec![x2_game::proto::MonsterSpec {
                    body_size: 2.,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let mut hunt = Hunt::new(ground, map);
            let body = Player {
                hp,
                kind: Some(x2_game::proto::player::Kind::Monster(Default::default())),
                ..Default::default()
            };
            hunt.observe(1, 495., 495.);
            hunt.observe_other(Update {
                id: 7,
                tick: 13,
                x: 495. + dx,
                y: 495.,
                state: body.encode_to_vec().into(),
            })
            .unwrap();
            hunt.observe(13, 495., 495.);
            assert_eq!(hunt.direction != Direction::Right, detour);
        }
    }

    #[test]
    fn all_256_default_spawn_spots_are_distinct() {
        let map = MapContent {
            start_x: 495,
            start_y: 495,
            ..Default::default()
        };
        let spots: std::collections::HashSet<_> = (0..256)
            .map(|index| {
                let (x, y) = default_spawn(&map, index);
                (x.to_bits(), y.to_bits())
            })
            .collect();
        assert_eq!(spots.len(), 256);
    }

    #[test]
    fn nicknames_distinguish_generators_and_fit_the_hub_limit() {
        let names = [(1, 0), (2, 0), (1, 1), (u32::MAX, u32::MAX)]
            .map(|(pid, serial)| nickname(pid, serial));
        assert_eq!(
            names.iter().collect::<std::collections::HashSet<_>>().len(),
            4
        );
        assert!(
            names
                .iter()
                .all(|n| n.starts_with('봇') && n.chars().count() <= 12)
        );
    }

    #[test]
    fn target_line_places_only_new_bots_in_order() {
        let mut added = Vec::new();
        let target = apply_target("4 300 300 700.5 700", 1, |index, position| {
            added.push((index, position));
        })
        .unwrap();
        assert_eq!(target, 4);
        assert_eq!(
            added,
            [(1, Some((300., 300.))), (2, Some((700.5, 700.))), (3, None)]
        );
        assert_eq!(
            apply_target("2 unused", target, |_, _| unreachable!()).unwrap(),
            2
        );
    }

    #[test]
    fn destination_uses_ground_bounds_unless_an_id_is_given() {
        let grounds = [
            HuntingGround {
                id: 1,
                x0: 4.,
                x1: 5.,
                y0: 1.,
                y1: 2.,
                ..Default::default()
            },
            HuntingGround {
                id: 2,
                x0: 0.,
                x1: 100.,
                y0: 3.,
                y1: 4.,
                ..Default::default()
            },
        ];
        assert_eq!(choose_ground(&grounds, None, (1., 1.)).unwrap().id, 2);
        assert_eq!(choose_ground(&grounds, None, (5., 1.)).unwrap().id, 1);
        assert_eq!(choose_ground(&grounds, Some(1), (1., 1.)).unwrap().id, 1);
    }
}
