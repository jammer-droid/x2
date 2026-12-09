//! visualizer 게임: 플레이어가 입력이 가리킨 방향으로 걷고, NPC가 집 둘레를, 몬스터가 사냥터 안을 돌아다닌다. 맵의 막힌 칸으로는 걷지 못한다.
//! 플레이어가 몬스터를 치면 몬스터가 HP를 잃고, 죽으면 잠깐 뒤 사냥터 안에서 되살아난다. 잡은 플레이어는 경험치를 얻는다.

use prost::Message;
use prost::bytes::Bytes;
use x2::SIM_TICK;
use x2::world::{Game, StepOutput, View, WORLD_MAX};

use crate::combat::{self, AttackPhase, MONSTER_PREPARE_TICKS};
use crate::map::{START, blocked, hash};
use crate::proto::message_content::Kind;
use crate::proto::{
    Damage, Direction, Kill, MessageContent, Monster, Move, Npc, Player, PlayerInput,
};

/// 걷는 속도. 1초에 가는 타일 수다. 맵 파일에 실어 클라이언트도 이 값으로 예측한다.
pub(crate) const SPEED: f32 = 5.0;
/// 가득 찬 HP. 플레이어, NPC, 몬스터가 모두 이만큼으로 생기고 되살아난다. 맵 파일에 실어 클라이언트가 HP 막대를 그린다.
pub(crate) const MAX_HP: u32 = 30;
/// 플레이어와 NPC의 공격이 닿는 반경. 월드 뷰를 읽는 반경이라 halo의 폭보다 좁다(docs/adr/0022).
const REACH: f32 = 2.0;
/// 몬스터 한 마리를 잡은 플레이어가 얻는 경험치
const KILL_EXP: u32 = 10;
/// 경험치 막대 한 줄을 채우는 경험치
pub(crate) const EXP_SEGMENT: u32 = 100;
/// NPC가 걷는 속도
const NPC_SPEED: f32 = 2.0;
/// NPC와 플레이어, 또는 NPC끼리 겹치지 않고 설 수 있는 거리. 맵에 실어 예측도 같은 값을 쓴다.
pub(crate) const NPC_SPACING: f32 = 1.0;
/// NPC는 집에서 가로나 세로로 이 칸 수를 넘게 벗어나면 집 쪽으로 돌아선다.
const NPC_ROAM: f32 = 8.0;
/// 몬스터가 걷는 속도
const MONSTER_SPEED: f32 = 1.5;
const KNOCKBACK_DISTANCE: f32 = 1.0;
/// NPC가 몬스터를 보고 몬스터가 때린 entity를 쫓는 거리. 월드 뷰를 읽는 반경이라 halo의 폭보다 좁다.
const CHASE_RANGE: f32 = 6.0;
/// 쫓는 몬스터는 플레이어와 가로세로 모두 이 칸 수 안이면 멈춘다.
const HOLD: f32 = 1.0;
/// 멈춰 선 몬스터의 공격이 닿는 반경. 한 칸 대각선도 닿는다.
const MONSTER_REACH: f32 = 1.5;
/// 사냥터들. (x0, y0, x1, y1)이고 양 끝을 포함한다.
/// 마을과 겹치지 않고, 안에 막힌 칸이 없다(game/src/map.rs). 처음 둘은 기본 구역 배치(2×2)의 경계 x = 500과 y = 500에 걸쳐, 몬스터가 구역을 넘나든다.
/// 마지막은 시작 지점의 마을 바로 위여서 시작하고 곧 닿는다.
pub(crate) const GROUNDS: [(f32, f32, f32, f32); 5] = [
    (470.0, 370.0, 530.0, 420.0),
    (560.0, 470.0, 640.0, 530.0),
    (300.0, 300.0, 360.0, 360.0),
    (630.0, 630.0, 690.0, 690.0),
    (480.0, 524.0, 520.0, 560.0),
];

pub struct Visualizer;

impl Game for Visualizer {
    type State = Player;

    /// 클라이언트가 요청하면 내용에서 종류와 캐릭터 스프라이트 번호를 읽어, NPC면 spawn 위치가 집인 NPC를, 아니면 아래를 보고 서 있는 플레이어를 만든다.
    /// NPC의 난수는 위치에서 정해 자리가 다른 NPC는 다르게 돌아다닌다. spawn 목록이 요청하면 내용에 적힌 entity를 만든다. 모두 HP가 찬 채로 생긴다.
    fn spawn(
        &mut self,
        x: f32,
        y: f32,
        content: Bytes,
        from_client: bool,
        nickname: String,
    ) -> Player {
        let request = Player::decode(content).unwrap_or_default();
        let mut player = if !from_client {
            request
        } else if request.npc.is_some() {
            Player {
                sprite: request.sprite,
                npc: Some(Npc {
                    home_x: x,
                    home_y: y,
                    ticks: 0,
                    seed: hash(x.to_bits() as i32, y.to_bits() as i32) | 1,
                }),
                ..Default::default()
            }
        } else {
            Player {
                facing: Direction::Down as i32,
                sprite: request.sprite,
                ..Default::default()
            }
        };
        player.nickname = nickname;
        player.hp = MAX_HP;
        player
    }

    /// 입력의 방향을 플레이어에 적고, 걸으면 그쪽을 본다. 풀지 못한 입력은 버린다.
    fn input(&mut self, player: &mut Player, content: Bytes) {
        if let Ok(input) = PlayerInput::decode(content) {
            player.direction = input.direction;
            if input.direction != Direction::None as i32 {
                player.facing = input.direction;
            }
        }
    }

    /// 클라이언트는 공격 메시지와, NPC에게 이동 메시지만 보낼 수 있다. 공격 메시지를 받으면 tick부터 ATTACK_TICKS 동안 공격한다. 공격이 끝나기 전이나 죽은 동안 닿은 것은 버린다.
    /// 이동 메시지를 받은 NPC는 집을 그 자리로 바꾼다. 피해 메시지를 받으면 HP를 DAMAGE만큼 잃고, 0이 되면 죽어 RESPAWN_TICKS 뒤에 되살아난다. 죽었거나 무적인 동안 닿은 피해는 버린다.
    /// 몬스터는 피해 메시지의 때린 entity를 쫓는 대상으로 적는다. 결과 메시지를 받으면 그 경험치를 더한다. 풀지 못한 내용은 버린다.
    fn message(&mut self, player: &mut Player, content: Bytes, from_client: bool, tick: u64) {
        let Ok(MessageContent { kind: Some(kind) }) = MessageContent::decode(content) else {
            return;
        };
        match kind {
            Kind::Attack(_)
                if player.hp > 0 && combat::attack_phase(player, tick) == AttackPhase::Idle =>
            {
                combat::start_attack(player, tick, 0);
            }
            Kind::Move(Move { x, y }) if from_client => {
                if let Some(npc) = &mut player.npc {
                    (npc.home_x, npc.home_y, npc.ticks) = (x, y, 0);
                }
            }
            Kind::Damage(damage) if !from_client => combat::apply_damage(player, damage, tick),
            Kind::Kill(Kill { exp }) if !from_client => player.exp += exp,
            _ => {}
        }
    }

    /// 죽은 entity는 되살아나는 tick까지 서 있고, 그 tick에 HP를 채운다. 몬스터는 자기 사냥터 안의 아무 데서나 쫓는 대상 없이,
    /// NPC는 집 둘레의 막히지 않은 자리에서, 플레이어는 맵의 시작 지점에서 되살아난다. 몬스터는 죽은 tick에 마지막으로 때린 entity에게 결과 메시지를 보낸다.
    /// 공격을 시작한 tick에는 보는 쪽 앞의 REACH 안에서 살아 있는 몬스터마다 피해 메시지를 보낸다.
    /// 적힌 방향으로 걷고 월드 끝(0, WORLD_MAX)에서 멈춘다. 한 걸음이 닿을 자리가 막힌 칸이면 걷지 않는다.
    /// NPC는 다른 NPC와 겹칠 걸음을 걷지 않지만, 이미 겹친 상대에게서 멀어질 수 있다. 걷는 동안은 걷는 쪽을 본다.
    /// NPC와 몬스터는 걸음이나 서 있기가 끝나면 다음 것을 고른다. 걸은 뒤에는 서고, 선 뒤에는 한 방향으로 걷는다.
    /// 집에서 NPC_ROAM 밖의 NPC는 서지 않고 집 쪽으로 걷고, 그쪽 걸음이 막힌 칸이나 다른 NPC에 막히면 비켜 걷는다.
    /// 쫓는 몬스터는 CHASE_RANGE 안에 대상이 살아 있으면 사냥터 밖이라도 한 칸 앞까지 걸어가 서서 공격한다.
    /// 대상을 놓치면 사냥터로 돌아와 그 안에서만 돌아다닌다.
    fn step(
        &mut self,
        id: u32,
        x: &mut f32,
        y: &mut f32,
        player: &mut Player,
        view: &View<Player>,
        out: &mut StepOutput,
    ) {
        let out = &mut out.messages;
        let tick = view.tick();
        if player.hp == 0 {
            if combat::died_this_tick(player, tick)
                && let Some(Monster {
                    target: Some(target),
                    ..
                }) = player.monster
            {
                out.push((target, kill()));
            }
            if combat::respawn_if_due(player, tick) {
                if let Some(monster) = &mut player.monster {
                    let (x0, y0, x1, y1) = GROUNDS[monster.ground as usize];
                    xorshift(&mut monster.seed);
                    *x = x0 + (monster.seed % 1001) as f32 / 1000.0 * (x1 - x0);
                    xorshift(&mut monster.seed);
                    *y = y0 + (monster.seed % 1001) as f32 / 1000.0 * (y1 - y0);
                } else if let Some(npc) = &mut player.npc {
                    const SIDE: u32 = 2 * NPC_ROAM as u32 + 1;
                    xorshift(&mut npc.seed);
                    let start = npc.seed % (SIDE * SIDE);
                    for offset in 0..SIDE * SIDE {
                        let cell = (start + offset) % (SIDE * SIDE);
                        let nx =
                            (npc.home_x + ((cell % SIDE) as f32 - NPC_ROAM)).clamp(0.0, WORLD_MAX);
                        let ny =
                            (npc.home_y + ((cell / SIDE) as f32 - NPC_ROAM)).clamp(0.0, WORLD_MAX);
                        if (nx, ny) != (*x, *y) && !blocked(nx, ny) {
                            (*x, *y) = (nx, ny);
                            break;
                        }
                    }
                } else {
                    (*x, *y) = (START.0 as f32, START.1 as f32);
                }
            }
            return;
        }
        let phase = combat::attack_phase(player, tick);
        if player.monster.is_none() && phase == AttackPhase::Hit {
            let (fx, fy) = toward(player.facing());
            let hit = damage(id, player.facing());
            for (target, tx, ty, other) in view.near(*x, *y, REACH) {
                if other.monster.is_some() && other.hp > 0 && (tx - *x) * fx + (ty - *y) * fy > 0.0
                {
                    out.push((target, hit.clone()));
                }
            }
        }
        let dt = SIM_TICK.as_secs_f32();
        let mut stride = SPEED * dt;
        let walking = player.direction();
        if let Some(npc) = &mut player.npc {
            stride = NPC_SPEED * dt;
            let (px, py) = (*x, *y);
            // 한 걸음 간 자리가 막힌 칸도 아니고 다른 NPC나 플레이어에게 다가서지도 않는가. 아래의 걸음과 같은 판정이다.
            let open = move |direction: Direction| {
                let (dx, dy) = toward(direction);
                let (nx, ny) = (
                    (px + dx * stride).clamp(0.0, WORLD_MAX),
                    (py + dy * stride).clamp(0.0, WORLD_MAX),
                );
                !blocked(nx, ny) && !crowded(view, id, true, (px, py), (nx, ny), (dx, dy))
            };
            if phase != AttackPhase::Idle {
                player.direction = Direction::None as i32;
                return;
            }
            let nearest = view
                .near(*x, *y, CHASE_RANGE)
                .filter(|(_, _, _, p)| p.monster.is_some() && p.hp > 0)
                .map(|(target, tx, ty, _)| {
                    let (dx, dy) = (tx - *x, ty - *y);
                    (dx * dx + dy * dy, target, dx, dy)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            if let Some((distance2, target, dx, dy)) = nearest {
                let direction = heading(dx, dy);
                let (hx, hy) = (npc.home_x - *x, npc.home_y - *y);
                npc.ticks = 0;
                if distance2 <= REACH * REACH && hx.abs().max(hy.abs()) <= NPC_ROAM {
                    player.direction = Direction::None as i32;
                    player.facing = direction as i32;
                    combat::start_attack(player, tick, 0);
                    out.push((target, damage(id, direction)));
                    return;
                }
                let (mx, my) = toward(direction);
                player.direction =
                    if (hx - mx * stride).abs().max((hy - my * stride).abs()) > NPC_ROAM {
                        homeward(hx, hy, walking, open)
                    } else {
                        direction
                    } as i32;
            } else {
                let (hx, hy) = (npc.home_x - *x, npc.home_y - *y);
                if hx.abs().max(hy.abs()) > NPC_ROAM {
                    npc.ticks = 0;
                    player.direction = homeward(hx, hy, walking, open) as i32;
                } else {
                    if npc.ticks == 0 {
                        // 같은 자리에 spawn해 seed가 같은 NPC도 서로 다른 걸음을 고른다.
                        npc.seed = npc.seed.wrapping_add(id);
                        xorshift(&mut npc.seed);
                        (player.direction, npc.ticks) =
                            if player.direction != Direction::None as i32 {
                                (Direction::None as i32, 20 + npc.seed % 61)
                            } else {
                                (1 + (npc.seed >> 8) as i32 % 4, 20 + npc.seed % 41)
                            };
                    }
                    npc.ticks -= 1;
                }
            }
        }
        let (mut x0, mut y0, mut x1, mut y1) = (0.0, 0.0, WORLD_MAX, WORLD_MAX);
        let mut attack_if_stopped = None;
        if let Some(monster) = &mut player.monster {
            if monster.knockback() != Direction::None {
                let (dx, dy) = toward(monster.knockback());
                monster.knockback = Direction::None as i32;
                let nx = (*x + dx * KNOCKBACK_DISTANCE).clamp(x0, x1);
                let ny = (*y + dy * KNOCKBACK_DISTANCE).clamp(y0, y1);
                if !blocked(nx, ny) {
                    (*x, *y) = (nx, ny);
                }
                return;
            }
            if phase != AttackPhase::Idle {
                if phase == AttackPhase::Hit
                    && let Some(target) = monster.attack_target.take()
                {
                    let (fx, fy) = toward(player.facing());
                    if view.near(*x, *y, MONSTER_REACH).any(|(id, tx, ty, p)| {
                        id == target && p.hp > 0 && (tx - *x) * fx + (ty - *y) * fy > 0.0
                    }) {
                        out.push((target, damage(id, player.facing())));
                    }
                }
                player.direction = Direction::None as i32;
                return;
            }
            stride = MONSTER_SPEED * dt;
            let chased = monster.target.and_then(|target| {
                view.near(*x, *y, CHASE_RANGE)
                    .find(|&(id, _, _, other)| id == target && other.hp > 0)
            });
            if let Some((_, tx, ty, _)) = chased {
                let (dx, dy) = (tx - *x, ty - *y);
                player.direction = heading(dx, dy) as i32;
                stride = (dx.abs().max(dy.abs()) - HOLD).clamp(0.0, stride);
                attack_if_stopped = Some((dx, dy));
            } else {
                monster.target = None;
                let ground = GROUNDS[monster.ground as usize];
                let (gx, gy) = (x.clamp(ground.0, ground.2), y.clamp(ground.1, ground.3));
                if (gx, gy) != (*x, *y) {
                    player.direction = heading(gx - *x, gy - *y) as i32;
                } else {
                    (x0, y0, x1, y1) = ground;
                    if monster.ticks == 0 {
                        xorshift(&mut monster.seed);
                        (player.direction, monster.ticks) =
                            if player.direction != Direction::None as i32 {
                                (Direction::None as i32, 20 + monster.seed % 61)
                            } else {
                                (1 + (monster.seed >> 8) as i32 % 4, 20 + monster.seed % 41)
                            };
                    }
                    monster.ticks -= 1;
                }
            }
        }
        if player.direction != Direction::None as i32 {
            player.facing = player.direction;
        }
        let (dx, dy) = toward(player.direction());
        let (nx, ny) = (
            (*x + dx * stride).clamp(x0, x1),
            (*y + dy * stride).clamp(y0, y1),
        );
        if (nx, ny) == (*x, *y) || blocked(nx, ny) {
            if let Some((dx, dy)) = attack_if_stopped {
                player.direction = Direction::None as i32;
                if dx.hypot(dy) <= MONSTER_REACH {
                    combat::start_attack(player, tick, MONSTER_PREPARE_TICKS);
                }
            }
            return;
        }
        if player.monster.is_none()
            && crowded(view, id, player.npc.is_some(), (*x, *y), (nx, ny), (dx, dy))
        {
            return;
        }
        (*x, *y) = (nx, ny);
    }
}

/// (dx, dy) 쪽에 가장 가까운 방향. 가로와 세로 가운데 더 먼 쪽이다.
fn heading(dx: f32, dy: f32) -> Direction {
    if dx.abs() > dy.abs() {
        if dx > 0.0 {
            Direction::Right
        } else {
            Direction::Left
        }
    } else if dy > 0.0 {
        Direction::Up
    } else {
        Direction::Down
    }
}

/// 집까지 (hx, hy) 남은 NPC가 걸을 방향. 가로와 세로 가운데 더 먼 쪽이고, 그쪽 걸음이 open이 아니면 다른 축으로 비켜 걷는다.
/// 지난 tick에 걸은 walking이 비키던 쪽이고 open이면 그쪽을 이어 간다. 다른 축으로 남은 거리가 작아도 위아래로 떨며 막힌 칸 앞에 서지 않게 하려는 것이다.
/// 처음 비킬 때는 다른 축의 집 쪽을, 그쪽도 open이 아니면 반대쪽을 고른다.
fn homeward(hx: f32, hy: f32, walking: Direction, open: impl Fn(Direction) -> bool) -> Direction {
    let direction = heading(hx, hy);
    if open(direction) {
        return direction;
    }
    let (toward_home, away) = match (toward(direction).0 != 0.0, hy < 0.0, hx < 0.0) {
        (true, true, _) => (Direction::Down, Direction::Up),
        (true, false, _) => (Direction::Up, Direction::Down),
        (false, _, true) => (Direction::Left, Direction::Right),
        (false, _, false) => (Direction::Right, Direction::Left),
    };
    if (walking == toward_home || walking == away) && open(walking) {
        walking
    } else if open(toward_home) {
        toward_home
    } else {
        away
    }
}

/// entity id가 from에서 (dx, dy) 쪽으로 to까지 한 걸음 가면, NPC_SPACING 안의 그쪽에 있는 entity에게 다가서는가.
/// 몬스터는 세지 않고, NPC가 아닌 entity(npc가 거짓)는 NPC에게만 다가서지 않는다.
fn crowded(
    view: &View<Player>,
    id: u32,
    npc: bool,
    (x, y): (f32, f32),
    (nx, ny): (f32, f32),
    (dx, dy): (f32, f32),
) -> bool {
    view.near(nx, ny, NPC_SPACING).any(|(other, ox, oy, p)| {
        if other == id || p.monster.is_some() || (!npc && p.npc.is_none()) {
            return false;
        }
        let next = (nx - ox).powi(2) + (ny - oy).powi(2);
        next < NPC_SPACING * NPC_SPACING && dx * (ox - x) + dy * (oy - y) > 0.0
    })
}

/// id가 때린 피해 메시지의 내용
fn damage(id: u32, facing: Direction) -> Bytes {
    MessageContent {
        kind: Some(Kind::Damage(Damage {
            from: id,
            facing: facing as i32,
        })),
    }
    .encode_to_vec()
    .into()
}

/// 몬스터를 잡은 entity에게 보내는 결과 메시지의 내용
fn kill() -> Bytes {
    MessageContent {
        kind: Some(Kind::Kill(Kill { exp: KILL_EXP })),
    }
    .encode_to_vec()
    .into()
}

/// direction 쪽으로 한 칸 가는 (x, y)의 변화. NONE이면 가지 않는다.
fn toward(direction: Direction) -> (f32, f32) {
    match direction {
        Direction::None => (0.0, 0.0),
        Direction::Up => (0.0, 1.0),
        Direction::Down => (0.0, -1.0),
        Direction::Left => (-1.0, 0.0),
        Direction::Right => (1.0, 0.0),
    }
}

/// 난수의 상태 seed를 다음 것으로 바꾼다(xorshift).
fn xorshift(seed: &mut u32) {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::{ATTACK_TICKS, DAMAGE, RESPAWN_TICKS};
    use crate::map;
    use crate::proto::Attack;
    use std::collections::HashMap;
    use x2::world::Entity;

    /// 월드 뷰에 아무도 없을 때 tick의 step
    fn step_alone(game: &mut Visualizer, x: &mut f32, y: &mut f32, player: &mut Player, tick: u64) {
        let nobody = HashMap::new();
        game.step(
            0,
            x,
            y,
            player,
            &View::new(&nobody, tick),
            &mut StepOutput::default(),
        );
    }

    fn walk(game: &mut Visualizer, player: &mut Player, direction: Direction) {
        let input = PlayerInput {
            direction: direction as i32,
        };
        game.input(player, input.encode_to_vec().into());
        step_alone(game, &mut 0.0, &mut 0.0, player, 0);
    }

    /// 플레이어는 걷기 전에는 아래를 보고, 서면 마지막으로 걸은 쪽을 그대로 본다.
    #[test]
    fn a_standing_player_faces_where_it_last_walked() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        assert_eq!(player.facing(), Direction::Down);

        walk(&mut game, &mut player, Direction::Left);
        walk(&mut game, &mut player, Direction::None);
        assert_eq!(player.direction(), Direction::None);
        assert_eq!(player.facing(), Direction::Left);
    }

    /// 문은 아랫줄 양 끝의 기둥만 막고, 가운데 열은 끝까지 지나간다.
    #[test]
    fn a_player_stops_at_solid_tiles_but_walks_through_gates_and_plants() {
        use crate::proto::TileKind::*;

        let map = &*map::MAP;
        let width = map.width as usize;
        let stride = SPEED * SIM_TICK.as_secs_f32();
        for (kind, dx) in [
            Water, Tree, House, Barrel, Rock, Flag, Statue, Stall, Gate, Flower, Tuft, Bush,
        ]
        .into_iter()
        .flat_map(|kind| {
            let width = map.kinds[kind as usize].width as usize;
            let first = if kind == Gate { 0 } else { width - 1 };
            (first..width).map(move |dx| (kind, dx))
        }) {
            let passable = matches!(kind, Flower | Tuft | Bush) || (kind == Gate && dx == 1);
            let picture = &map.kinds[kind as usize];
            let height = picture.height as f32;
            let (cx, cy) = map
                .tiles
                .iter()
                .enumerate()
                .filter(|&(_, &k)| k == kind as u8)
                .map(|(i, _)| ((i % width + dx) as f32, (i / width) as f32))
                .find(|&(x, y)| {
                    y > 0.0
                        && !blocked(x, y - 1.0)
                        && (!passable
                            || (y + height < map.height as f32 && !blocked(x, y + height)))
                })
                .unwrap_or_else(|| panic!("아래에서 걸어갈 {kind:?}가 없다"));
            let start = (cx + 0.5, cy - stride / 2.0);
            let (mut x, mut y) = start;
            let mut game = Visualizer;
            let mut player = game.spawn(x, y, Bytes::new(), true, String::new());
            player.direction = Direction::Up as i32;
            for tick in 0..=(height / stride).ceil() as u64 {
                step_alone(&mut game, &mut x, &mut y, &mut player, tick);
            }
            if passable {
                assert_eq!((x, y.floor()), (start.0, cy + height), "{kind:?}");
            } else {
                assert_eq!((x, y), start, "{kind:?}");
                player.direction = Direction::Right as i32;
                step_alone(&mut game, &mut x, &mut y, &mut player, 10);
                assert_eq!((x, y), (start.0 + stride, start.1), "{kind:?}");
            }
        }
    }

    /// spawn 목록에서 content가 고른 entity들의 위치와 게임 상태
    fn spawned(pick: impl Fn(&Player) -> bool) -> Vec<(f32, f32, Player)> {
        map::spawns()
            .spawns
            .into_iter()
            .map(|s| {
                (
                    s.x,
                    s.y,
                    Visualizer.spawn(s.x, s.y, s.content, false, s.nickname),
                )
            })
            .filter(|(_, _, p)| pick(p))
            .collect()
    }

    fn step(game: &mut Visualizer, (x, y, player): &mut (f32, f32, Player), tick: u64) {
        step_alone(game, x, y, player, tick);
    }

    /// 클라이언트가 보내는 공격 메시지의 내용
    fn attack() -> Bytes {
        MessageContent {
            kind: Some(Kind::Attack(Attack {})),
        }
        .encode_to_vec()
        .into()
    }

    /// spawn 목록처럼 내용으로 만든 첫 사냥터의 몬스터
    fn monster(game: &mut Visualizer) -> Player {
        let content = Player {
            monster: Some(Monster::default()),
            ..Default::default()
        };
        game.spawn(
            0.0,
            0.0,
            content.encode_to_vec().into(),
            false,
            String::new(),
        )
    }

    #[test]
    fn protobuf_round_trip_and_local_step_keep_nickname_and_sprite() {
        let content = Player {
            nickname: "untrusted".into(),
            sprite: u32::MAX,
            ..Default::default()
        };
        let player = Visualizer.spawn(
            495.,
            495.,
            content.encode_to_vec().into(),
            true,
            "새봄".into(),
        );
        let mut next = (
            495.,
            495.,
            Player::decode(player.encode_to_vec().as_slice()).unwrap(),
        );
        step(&mut Visualizer, &mut next, 2);
        assert_eq!(next.2.nickname, "새봄");
        assert_eq!(next.2.sprite, u32::MAX);
    }

    /// 플레이어, NPC, 몬스터 모두 HP가 찬 채로 생긴다.
    #[test]
    fn every_entity_spawns_with_full_hp() {
        assert_eq!(
            Visualizer
                .spawn(0.0, 0.0, Bytes::new(), true, String::new())
                .hp,
            MAX_HP
        );
        for (x, y, p) in spawned(|_| true) {
            assert_eq!(p.hp, MAX_HP, "({x}, {y})");
        }
    }

    /// 클라이언트의 spawn 요청은 내용이 비었거나 NPC가 아니면, 무엇을 적었든 경험치 0인, 아래를 보고 서 있는 플레이어를 만든다.
    #[test]
    fn a_client_spawn_without_an_npc_makes_a_fresh_player() {
        let content = Player {
            exp: 99,
            monster: Some(Monster::default()),
            ..Default::default()
        };
        for content in [Bytes::new(), content.encode_to_vec().into()] {
            let player = Visualizer.spawn(0.0, 0.0, content, true, String::new());
            assert_eq!(player.exp, 0);
            assert_eq!(player.monster, None);
            assert_eq!(player.npc, None);
            assert_eq!(player.facing(), Direction::Down);
            assert_eq!(player.hp, MAX_HP);
        }
    }

    /// 클라이언트의 spawn 요청이 NPC를 가지면 spawn 위치가 집인 NPC를 만든다. 내용에 적힌 집, 경험치, 몬스터는 읽지 않는다.
    /// 자리가 다른 NPC는 다르게 돌아다닌다.
    #[test]
    fn a_client_spawn_with_an_npc_makes_an_npc_at_home_whatever_else_it_carries() {
        let content = Player {
            npc: Some(Npc {
                home_x: 1.0,
                home_y: 2.0,
                ticks: 7,
                seed: 3,
            }),
            exp: 99,
            monster: Some(Monster::default()),
            ..Default::default()
        };
        let at = |x, y| Visualizer.spawn(x, y, content.encode_to_vec().into(), true, String::new());
        let (a, b) = (at(400.5, 600.0), at(401.0, 600.0));
        let npc = a.npc.expect("NPC");
        assert_eq!((npc.home_x, npc.home_y, npc.ticks), (400.5, 600.0, 0));
        assert_eq!(a.exp, 0);
        assert_eq!(a.monster, None);
        assert_eq!(a.hp, MAX_HP);
        assert_ne!(npc.seed, b.npc.expect("NPC").seed);
    }

    /// 공격을 시작한 tick에, 보는 쪽 앞의 닿는 범위 안에서 살아 있는 몬스터마다 때린 플레이어의 id를 실은 피해 메시지를 하나 보낸다.
    /// 등 뒤, 닿지 않는 거리, 죽은 몬스터, NPC는 맞지 않고, 공격이 이어지는 다음 tick에는 다시 치지 않는다.
    #[test]
    fn an_attack_damages_living_monsters_in_front_within_reach() {
        let mut game = Visualizer;
        let mut player = game.spawn(500.0, 400.0, Bytes::new(), true, String::new());
        walk(&mut game, &mut player, Direction::Right);
        walk(&mut game, &mut player, Direction::None);
        game.message(&mut player, attack(), true, 100);
        let mut dead = monster(&mut game);
        dead.hp = 0;
        let npc = Player {
            npc: Some(Npc::default()),
            hp: MAX_HP,
            ..Default::default()
        };
        let world = HashMap::from([
            (1, Entity::new(500.0, 400.0, player.clone())),
            (2, Entity::new(501.5, 400.5, monster(&mut game))),
            (3, Entity::new(499.0, 400.0, monster(&mut game))),
            (
                4,
                Entity::new(500.0 + REACH + 0.5, 400.0, monster(&mut game)),
            ),
            (5, Entity::new(501.0, 400.0, dead)),
            (6, Entity::new(501.0, 399.5, npc)),
        ]);
        let mut hits = |tick| {
            let mut out = StepOutput::default();
            game.step(
                1,
                &mut 500.0,
                &mut 400.0,
                &mut player.clone(),
                &View::new(&world, tick),
                &mut out,
            );
            out.messages
        };

        assert_eq!(hits(100), vec![(2, damage(1, Direction::Right))]);
        assert_eq!(hits(101), vec![]);
    }

    #[test]
    fn a_hit_player_takes_no_more_damage_until_the_end_tick() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        game.message(&mut player, damage(1, Direction::Right), false, 100);
        assert_eq!(player.hp, MAX_HP - DAMAGE);

        for tick in [100, 119] {
            game.message(&mut player, damage(2, Direction::Right), false, tick);
            assert_eq!(player.hp, MAX_HP - DAMAGE, "tick {tick}");
        }
        game.message(&mut player, damage(2, Direction::Right), false, 120);
        assert_eq!(player.hp, MAX_HP - 2 * DAMAGE);
    }

    #[test]
    fn monsters_and_npcs_take_consecutive_hits() {
        let mut game = Visualizer;
        let npc = Player {
            npc: Some(Npc::default()),
            ..Default::default()
        };
        let npc = game.spawn(0.0, 0.0, npc.encode_to_vec().into(), true, String::new());
        for mut target in [monster(&mut game), npc] {
            game.message(&mut target, damage(1, Direction::Right), false, 100);
            game.message(&mut target, damage(2, Direction::Right), false, 100);
            assert_eq!(target.hp, MAX_HP - 2 * DAMAGE);
        }
    }

    /// 사냥터 밖에서 죽은 몬스터도 죽은 자리에서 기다린 뒤 자기 사냥터 안에서 되살아난다.
    #[test]
    fn a_monster_dies_at_zero_hp_and_respawns_full_in_its_ground() {
        let mut game = Visualizer;
        let mut monster = (GROUNDS[0].2 + 1.0, 400.0, monster(&mut game));
        while monster.2.hp > 0 {
            game.message(&mut monster.2, damage(1, Direction::Right), false, 100);
        }
        game.message(&mut monster.2, damage(1, Direction::Right), false, 101);
        let dead = monster.clone();
        for tick in 100..100 + RESPAWN_TICKS {
            step(&mut game, &mut monster, tick);
            assert_eq!(monster, dead, "tick {tick}");
        }

        step(&mut game, &mut monster, 100 + RESPAWN_TICKS);
        let (x0, y0, x1, y1) = GROUNDS[0];
        assert_eq!(monster.2.hp, MAX_HP);
        assert!((x0..=x1).contains(&monster.0) && (y0..=y1).contains(&monster.1));
        assert_eq!(monster.2.monster.unwrap().target, None);
    }

    /// Space를 연달아 눌러도 공격이 끝나기 전에 닿은 공격은 무시하고, 끝난 tick부터 다시 공격한다.
    #[test]
    fn attack_messages_before_the_attack_ends_are_ignored() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());

        game.message(&mut player, attack(), true, 100);
        assert_eq!(player.attack_hit_at, Some(100));

        game.message(&mut player, attack(), true, 100 + ATTACK_TICKS - 1);
        assert_eq!(player.attack_hit_at, Some(100));

        game.message(&mut player, attack(), true, 100 + ATTACK_TICKS);
        assert_eq!(player.attack_hit_at, Some(100 + ATTACK_TICKS));
    }

    /// 클라이언트는 공격 메시지와 NPC의 이동 메시지만 보낼 수 있다. 클라이언트가 보낸 피해와 결과 메시지는 버려 HP도 경험치도 그대로다.
    /// 이동 메시지는 클라이언트가 보낸 것만 NPC의 집을 바꾼다.
    #[test]
    fn a_client_can_send_only_attacks_and_npc_moves() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        game.message(&mut player, damage(7, Direction::Right), true, 100);
        game.message(&mut player, kill(), true, 100);
        assert_eq!((player.hp, player.exp), (MAX_HP, 0));

        game.message(&mut player, attack(), true, 100);
        assert_eq!(player.attack_hit_at, Some(100));

        let mut npc = game.spawn(10.0, 20.0, npc_request(), true, String::new());
        game.message(&mut npc, move_to(30.0, 40.0), false, 100);
        assert_eq!(home(&npc), (10.0, 20.0));
        game.message(&mut npc, move_to(30.0, 40.0), true, 100);
        assert_eq!(home(&npc), (30.0, 40.0));
    }

    fn npc_request() -> Bytes {
        Player {
            npc: Some(Npc::default()),
            ..Default::default()
        }
        .encode_to_vec()
        .into()
    }

    /// 클라이언트가 NPC에게 보내는 이동 메시지의 내용
    fn move_to(x: f32, y: f32) -> Bytes {
        MessageContent {
            kind: Some(Kind::Move(Move { x, y })),
        }
        .encode_to_vec()
        .into()
    }

    fn home(player: &Player) -> (f32, f32) {
        let npc = player.npc.as_ref().unwrap();
        (npc.home_x, npc.home_y)
    }

    /// 이동 메시지를 받은 NPC는 새 집 둘레에 닿을 때까지 서지 않고 걷고, 닿은 뒤에는 그 둘레에서 돌아다닌다.
    /// 둘레를 한 걸음 넘으면 다음 tick에 돌아선다. 첫 사냥터 안은 막힌 칸이 없어 곧게 걷는다.
    #[test]
    fn a_moved_npc_walks_to_its_new_home_without_standing_and_roams_there() {
        let stride = NPC_SPEED * SIM_TICK.as_secs_f32();
        let mut game = Visualizer;
        let mut npc = (
            472.0,
            372.0,
            game.spawn(472.0, 372.0, npc_request(), true, String::new()),
        );
        game.message(&mut npc.2, move_to(528.0, 418.0), true, 0);
        let away = |npc: &(f32, f32, Player)| (528.0 - npc.0).abs().max((418.0 - npc.1).abs());
        let mut tick = 0;
        while away(&npc) > NPC_ROAM {
            let before = (npc.0, npc.1);
            step(&mut game, &mut npc, tick);
            assert_ne!((npc.0, npc.1), before, "tick {tick}에 섰다");
            tick += 1;
            assert!(tick < 2000, "{npc:?}");
        }
        for tick in tick..tick + 5000 {
            step(&mut game, &mut npc, tick);
            assert!(away(&npc) <= NPC_ROAM + stride, "tick {tick}: {npc:?}");
        }
    }

    /// 집 쪽 걸음이 막힌 칸이면 다른 축으로 집 쪽에 비켜 걷고, 막힌 칸을 지날 때까지 그쪽을 이어 간다.
    /// 다른 축으로 남은 거리가 비키는 걸음보다 작아도 위아래로 떨지 않고 막힌 칸을 지난다.
    #[test]
    fn an_npc_steps_aside_when_the_way_home_is_blocked() {
        let stride = NPC_SPEED * SIM_TICK.as_secs_f32();
        // 오른쪽 칸이 막혔고 위와 아래 칸, 오른쪽 위와 오른쪽 아래 칸은 열린 칸
        let (cx, cy) = (1..999)
            .flat_map(|y| (0..999).map(move |x| (x as f32, y as f32)))
            .find(|&(x, y)| {
                !blocked(x + 0.5, y + 0.5)
                    && blocked(x + 1.5, y + 0.5)
                    && [(0.5, 1.5), (0.5, -0.5), (1.5, 1.5), (1.5, -0.5)]
                        .iter()
                        .all(|&(dx, dy)| !blocked(x + dx, y + dy))
            })
            .unwrap();
        let mut game = Visualizer;
        for (home_dy, walks_up) in [(5.0, true), (-5.0, false), (0.05, true), (-0.05, false)] {
            let mut npc = (
                cx + 1.0 - stride / 2.0,
                cy + 0.5,
                game.spawn(cx, cy, npc_request(), true, String::new()),
            );
            game.message(&mut npc.2, move_to(cx + 50.0, cy + 0.5 + home_dy), true, 0);
            let x = npc.0;
            step(&mut game, &mut npc, 0);
            assert_eq!(npc.0, x);
            assert_eq!(npc.1 > cy + 0.5, walks_up, "{home_dy}: {npc:?}");
            for tick in 1..20 {
                step(&mut game, &mut npc, tick);
            }
            assert!(npc.0 > cx + 1.0, "{home_dy}: {npc:?}");
        }
    }

    /// 막힌 칸 앞에서 비키는 쪽에 다른 NPC가 있으면 반대쪽으로 비켜, 서로 길을 막은 채 서지 않는다.
    #[test]
    fn npcs_blocking_each_other_at_a_blocked_tile_both_pass() {
        let stride = NPC_SPEED * SIM_TICK.as_secs_f32();
        let (cx, cy) = (1..999)
            .flat_map(|y| (0..999).map(move |x| (x as f32, y as f32)))
            .find(|&(x, y)| {
                !blocked(x + 0.5, y + 0.5)
                    && blocked(x + 1.5, y + 0.5)
                    && [
                        (0.5, 1.5),
                        (0.5, -0.5),
                        (1.5, 1.5),
                        (1.5, -0.5),
                        (2.5, 1.5),
                        (2.5, -0.5),
                    ]
                    .iter()
                    .all(|&(dx, dy)| !blocked(x + dx, y + dy))
            })
            .unwrap();
        let npc = |x: f32, y: f32| {
            let mut npc = (
                x,
                y,
                Visualizer.spawn(x, y, npc_request(), true, String::new()),
            );
            Visualizer.message(&mut npc.2, move_to(cx + 50.0, cy + 1.5), true, 0);
            npc
        };
        // 아래 NPC는 위로 비키려 하고, 위 NPC는 오른쪽으로 가려 하지만 서로가 그 앞에 있다.
        let mut pair = [
            npc(cx + 1.0 - stride / 2.0, cy + 0.5),
            npc(cx + 0.7 - stride / 2.0, cy + 1.3),
        ];
        for tick in 1..60 {
            step_npc_pair(&mut pair, tick);
        }
        assert!(pair.iter().all(|npc| npc.0 > cx + 1.0), "{pair:?}");
    }

    /// 몬스터는 HP가 0이 되는 tick에 마지막 한 대를 때린 플레이어에게만 결과 메시지를 한 번 보내고, 그 플레이어가 경험치를 얻는다.
    /// 경험치는 플레이어가 죽고 되살아나도 그대로다.
    #[test]
    fn the_player_landing_the_last_hit_gains_exp_once_per_monster() {
        let mut game = Visualizer;
        let mut monster = (500.0, 400.0, monster(&mut game));
        game.message(&mut monster.2, damage(7, Direction::Right), false, 100);
        game.message(&mut monster.2, damage(7, Direction::Right), false, 100);
        game.message(&mut monster.2, damage(8, Direction::Right), false, 101);
        let mut sent = Vec::new();
        for tick in 101..200 {
            sent.extend(step_among(&mut game, 3, &mut monster, &[], tick));
        }
        assert_eq!(sent.len(), 1, "{sent:?}");
        let (to, content) = sent.remove(0);
        assert_eq!(to, 8);

        let mut player = (
            520.0,
            400.0,
            game.spawn(520.0, 400.0, Bytes::new(), true, String::new()),
        );
        game.message(&mut player.2, content, false, 102);
        assert_eq!(player.2.exp, KILL_EXP);
        player.2.hp = DAMAGE;
        game.message(&mut player.2, damage(3, Direction::Right), false, 103);
        for tick in 103..=103 + RESPAWN_TICKS {
            step_among(&mut game, 8, &mut player, &[], tick);
        }
        assert_eq!(player.2.hp, MAX_HP);
        assert_eq!(player.2.exp, KILL_EXP);
    }

    #[test]
    fn a_monster_cannot_keep_a_roaming_npc_outside_its_home_range() {
        let mut game = Visualizer;
        let request = Player {
            npc: Some(Npc::default()),
            ..Default::default()
        };
        let mut npc = (
            509.0,
            400.0,
            game.spawn(
                500.0,
                400.0,
                request.encode_to_vec().into(),
                true,
                String::new(),
            ),
        );
        let nearby = [(3, 510.0, 400.0, monster(&mut game))];
        let sent = step_among(&mut game, 2, &mut npc, &nearby, 100);
        assert!(sent.is_empty());
        assert!(npc.0 < 509.0);
    }

    #[test]
    fn npc_approaches_the_nearest_living_monster_and_earns_the_last_hit() {
        let mut game = Visualizer;
        let request = Player {
            npc: Some(Npc::default()),
            ..Default::default()
        };
        let mut npc = (
            500.0,
            400.0,
            game.spawn(
                500.0,
                400.0,
                request.encode_to_vec().into(),
                true,
                String::new(),
            ),
        );
        let mut prey = (504.0, 400.0, monster(&mut game));
        let other = prey.2.clone();
        let dead = Player {
            hp: 0,
            ..other.clone()
        };
        game.message(&mut prey.2, damage(7, Direction::Right), false, 1);
        let mut hits = 0;
        for tick in 2..100 {
            let seen = [
                (8, 495.0, 400.0, other.clone()),
                (9, 499.0, 400.0, dead.clone()),
                (3, prey.0, prey.1, prey.2.clone()),
            ];
            for (target, hit) in step_among(&mut game, 2, &mut npc, &seen, tick) {
                assert_eq!(target, 3);
                assert!(npc.0 > 500.0 && prey.0 - npc.0 <= 2.0);
                assert_eq!(npc.2.facing(), Direction::Right);
                game.message(&mut prey.2, hit, false, tick + 1);
                hits += 1;
                let old_x = prey.0;
                let sent = step_among(
                    &mut game,
                    3,
                    &mut prey,
                    &[(2, npc.0, npc.1, npc.2.clone())],
                    tick + 1,
                );
                if hits == 1 {
                    assert_eq!(prey.2.monster.unwrap().target, Some(2));
                    assert!(prey.0 < old_x);
                } else {
                    assert_eq!(prey.2.hp, 0);
                    assert_eq!(sent, [(2, kill())]);
                    step(&mut game, &mut prey, tick + 1 + RESPAWN_TICKS);
                    let (x0, y0, x1, y1) = GROUNDS[0];
                    assert_eq!(prey.2.hp, MAX_HP);
                    assert!((x0..=x1).contains(&prey.0) && (y0..=y1).contains(&prey.1));
                    return;
                }
            }
        }
        panic!("NPC did not finish the fight");
    }

    #[test]
    fn a_lone_monster_can_hit_back_between_npc_attacks() {
        let mut game = Visualizer;
        let request = Player {
            npc: Some(Npc::default()),
            ..Default::default()
        };
        let mut npc = (
            500.0,
            400.0,
            game.spawn(
                500.0,
                400.0,
                request.encode_to_vec().into(),
                true,
                String::new(),
            ),
        );
        let mut prey = (501.0, 400.0, monster(&mut game));
        for tick in 1..60 {
            let seen = [
                (2, npc.0, npc.1, npc.2.clone()),
                (3, prey.0, prey.1, prey.2.clone()),
            ];
            let attacks = step_among(&mut game, 2, &mut npc, &seen, tick);
            let replies = step_among(&mut game, 3, &mut prey, &seen, tick);
            for (target, hit) in attacks {
                assert_eq!(target, 3);
                game.message(&mut prey.2, hit, false, tick + 1);
            }
            for (target, hit) in replies {
                assert_eq!(target, 2);
                game.message(&mut npc.2, hit, false, tick + 1);
            }
            if npc.2.hp < MAX_HP {
                return;
            }
        }
        panic!("monster never damaged its attacker");
    }

    #[test]
    fn a_dead_npc_respawns_on_open_ground_near_home_after_handoff() {
        let (hx, hy) = (506.5, 500.5);
        let request = Player {
            npc: Some(Npc::default()),
            ..Default::default()
        };
        let mut npc = (
            hx,
            hy,
            Visualizer.spawn(hx, hy, request.encode_to_vec().into(), true, String::new()),
        );
        for death in (100..).step_by(RESPAWN_TICKS as usize + 1).take(24) {
            for _ in 0..MAX_HP.div_ceil(DAMAGE) {
                Visualizer.message(&mut npc.2, damage(3, Direction::Right), false, death);
            }
            let corpse = (npc.0, npc.1);
            for tick in death..death + RESPAWN_TICKS {
                step(&mut Visualizer, &mut npc, tick);
                assert_eq!((npc.0, npc.1, npc.2.hp), (corpse.0, corpse.1, 0));
            }
            let state = npc.2.encode_to_vec();
            let mut copy = (npc.0, npc.1, Player::decode(&state[..]).unwrap());
            step(&mut Visualizer, &mut npc, death + RESPAWN_TICKS);
            step(&mut Visualizer, &mut copy, death + RESPAWN_TICKS);
            assert_eq!(copy, npc);
            assert_eq!(npc.2.hp, MAX_HP);
            assert!((npc.0 - hx).abs().max((npc.1 - hy).abs()) <= NPC_ROAM);
            assert!(!blocked(npc.0, npc.1));
            assert_ne!((npc.0, npc.1), corpse);
        }
    }

    /// 마을에서 걷는 NPC는 막힌 칸에 들어가지 않는다.
    #[test]
    fn village_npcs_roam_without_entering_blocked_tiles() {
        let mut game = Visualizer;
        for mut npc in spawned(|p| p.npc.is_some()) {
            let start = (npc.0, npc.1);
            let mut moved = false;
            for tick in 0..5000 {
                step(&mut game, &mut npc, tick);
                assert!(!blocked(npc.0, npc.1), "{start:?}, tick {tick}: {npc:?}");
                moved |= (npc.0, npc.1) != start;
            }
            assert!(moved, "{start:?}의 NPC가 움직이지 않았다");
        }
    }

    /// 맞지 않은 몬스터는 자기 사냥터 안에서만 돌아다닌다.
    #[test]
    fn unprovoked_monsters_never_leave_their_hunting_ground() {
        let mut game = Visualizer;
        let monsters = spawned(|p| p.monster.is_some());
        assert!(!monsters.is_empty());
        for mut monster in monsters {
            let (x0, y0, x1, y1) = GROUNDS[monster.2.monster.unwrap().ground as usize];
            let start = (monster.0, monster.1);
            let mut moved = false;
            for tick in 0..20000 {
                let (x, y) = (monster.0, monster.1);
                assert!(
                    (x0..=x1).contains(&x) && (y0..=y1).contains(&y),
                    "tick {tick}: ({x}, {y})가 사냥터 ({x0}, {y0})-({x1}, {y1}) 밖이다"
                );
                moved |= (x, y) != start;
                step(&mut game, &mut monster, tick);
            }
            assert!(moved, "{start:?}의 몬스터가 움직이지 않았다");
        }
    }

    /// 권한 node가 바뀌면 새 node는 Update로 받은 위치와 게임 상태에서 이어 간다. 죽은 몬스터는 같은 자리에서 되살아난다.
    #[test]
    fn monster_walk_continues_from_a_copied_game_state() {
        let mut old = Visualizer;
        let mut monster = spawned(|p| p.monster.is_some()).remove(0);
        for tick in 0..300 {
            step(&mut old, &mut monster, tick);
        }
        while monster.2.hp > 0 {
            old.message(&mut monster.2, damage(1, Direction::Right), false, 300);
        }
        let mut new = Visualizer;
        let state = monster.2.encode_to_vec();
        let mut copy = (monster.0, monster.1, Player::decode(&state[..]).unwrap());
        for tick in 300..3300 {
            step(&mut old, &mut monster, tick);
            step(&mut new, &mut copy, tick);
            assert_eq!(copy, monster);
        }
    }

    /// others가 서 있는 월드 뷰에서 id인 entity의 tick의 step. 보낸 entity 메시지를 돌려준다.
    fn step_among(
        game: &mut Visualizer,
        id: u32,
        (x, y, player): &mut (f32, f32, Player),
        others: &[(u32, f32, f32, Player)],
        tick: u64,
    ) -> Vec<(u32, Bytes)> {
        let mut world: HashMap<u32, Entity<Player>> = others
            .iter()
            .map(|&(id, x, y, ref p)| (id, Entity::new(x, y, p.clone())))
            .collect();
        world.insert(id, Entity::new(*x, *y, player.clone()));
        let mut out = StepOutput::default();
        game.step(id, x, y, player, &View::new(&world, tick), &mut out);
        out.messages
    }

    #[test]
    fn player_stops_at_a_dead_npc_but_can_walk_around_it_and_out_of_overlap() {
        let npc = Player {
            npc: Some(Npc::default()),
            ..Default::default()
        };
        let others = [(2, 501.0, 400.0, npc)];
        let mut player = (
            500.0,
            400.0,
            Player {
                hp: MAX_HP,
                ..Default::default()
            },
        );
        let mut tick = 0;
        let mut walk = |p: &mut (f32, f32, Player), direction, ticks| {
            p.2.direction = direction as i32;
            for _ in 0..ticks {
                tick += 1;
                step_among(&mut Visualizer, 1, p, &others, tick);
            }
        };
        walk(&mut player, Direction::Right, 2);
        assert_eq!(player.0, 500.0);
        walk(&mut player, Direction::Up, 4);
        walk(&mut player, Direction::Right, 8);
        walk(&mut player, Direction::Down, 4);
        assert_eq!((player.0, player.1), (502.0, 400.0));
        player.0 = 501.25;
        walk(&mut player, Direction::Right, 1);
        assert_eq!(player.0, 501.5);
    }

    #[test]
    fn npc_stops_at_a_stationary_player_even_if_dead() {
        let mut npc = (
            500.0,
            400.0,
            Player {
                hp: MAX_HP,
                direction: Direction::Right as i32,
                npc: Some(Npc {
                    home_x: 500.0,
                    home_y: 400.0,
                    ticks: 8,
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        for hp in [MAX_HP, 0] {
            let player = Player {
                hp,
                ..Default::default()
            };
            step_among(
                &mut Visualizer,
                1,
                &mut npc,
                &[(2, 501.0, 400.0, player)],
                1,
            );
            assert_eq!(npc.0, 500.0);
        }
    }

    fn step_npc_pair(pair: &mut [(f32, f32, Player); 2], tick: u64) {
        let world = pair
            .iter()
            .enumerate()
            .map(|(id, &(x, y, ref p))| (id as u32, Entity::new(x, y, p.clone())))
            .collect();
        let view = View::new(&world, tick);
        for (id, (x, y, p)) in pair.iter_mut().enumerate() {
            Visualizer.step(id as u32, x, y, p, &view, &mut StepOutput::default());
        }
    }

    #[test]
    fn npcs_spawned_together_walk_apart() {
        let request = Player {
            npc: Some(Npc::default()),
            ..Default::default()
        };
        let npc = Visualizer.spawn(
            500.0,
            400.0,
            request.encode_to_vec().into(),
            true,
            String::new(),
        );
        let mut pair = [(500.0, 400.0, npc.clone()), (500.0, 400.0, npc)];
        for tick in 1..=1000 {
            step_npc_pair(&mut pair, tick);
            if (pair[0].0 - pair[1].0).hypot(pair[0].1 - pair[1].1) >= 1.0 {
                return;
            }
        }
        panic!("NPCs never separated: {pair:?}");
    }

    #[test]
    fn approaching_npcs_stop_before_passing_each_other() {
        let npc = |x, direction| {
            (
                x,
                400.0,
                Player {
                    direction: direction as i32,
                    hp: MAX_HP,
                    npc: Some(Npc {
                        home_x: x,
                        home_y: 400.0,
                        ticks: 50,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            )
        };
        let mut pair = [npc(500.0, Direction::Right), npc(503.0, Direction::Left)];
        for tick in 1..=40 {
            step_npc_pair(&mut pair, tick);
        }
        let gap = pair[1].0 - pair[0].0;
        assert!((0.89..1.11).contains(&gap), "gap {gap}");

        let mut pair = [npc(500.0, Direction::Right), npc(500.04, Direction::Left)];
        step_npc_pair(&mut pair, 1);
        assert_eq!((pair[0].0, pair[1].0), (500.0, 500.04));
    }

    #[test]
    fn simultaneous_interrupts_push_in_the_lowest_attackers_direction() {
        let mut game = Visualizer;
        let target = (
            7,
            501.0,
            400.0,
            game.spawn(501.0, 400.0, Bytes::new(), true, String::new()),
        );
        let low = (2, Direction::Right);
        let high = (5, Direction::Left);
        for hits in [[low, high], [high, low]] {
            let mut prey = (500.0, 400.0, monster(&mut game));
            prey.2.monster.as_mut().unwrap().target = Some(7);
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 100);
            for (id, facing) in hits {
                game.message(&mut prey.2, damage(id, facing), false, 101);
            }
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 101);
            assert_eq!((prey.0, prey.1), (501.0, 400.0));
        }
    }

    #[test]
    fn a_wall_stops_knockback_but_does_not_restore_the_attack() {
        let mut game = Visualizer;
        let map = &*map::MAP;
        let (x, y) = (0..map.height)
            .flat_map(|y| (1..map.width).map(move |x| (x as f32, y as f32)))
            .find(|&(x, y)| !blocked(x, y) && blocked(x - 1.0, y))
            .unwrap();
        let mut prey = (x, y, monster(&mut game));
        let target = (
            7,
            x + 1.0,
            y,
            game.spawn(x + 1.0, y, Bytes::new(), true, String::new()),
        );
        game.message(&mut prey.2, damage(7, Direction::Left), false, 100);
        step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 100);
        game.message(&mut prey.2, damage(7, Direction::Left), false, 109);
        step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 109);
        assert_eq!((prey.0, prey.1), (x, y));
        assert_eq!(prey.2.attack_hit_at, None);
        assert!(step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 110).is_empty());
        assert!(prey.2.attack_hit_at.is_some_and(|hit| hit > 110));
    }

    #[test]
    fn lethal_damage_during_preparation_leaves_the_corpse_in_place() {
        let mut game = Visualizer;
        let mut prey = (500.0, 400.0, monster(&mut game));
        let target = (
            7,
            500.0,
            399.0,
            game.spawn(500.0, 399.0, Bytes::new(), true, String::new()),
        );
        game.message(&mut prey.2, damage(7, Direction::Up), false, 99);
        game.message(&mut prey.2, damage(7, Direction::Up), false, 100);
        step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 100);
        assert_eq!(prey.2.attack_hit_at, Some(110));
        game.message(&mut prey.2, damage(7, Direction::Up), false, 109);
        assert_eq!(
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 109),
            [(7, kill())]
        );
        assert_eq!((prey.0, prey.1), (500.0, 400.0));
    }

    #[test]
    fn player_and_npc_interrupt_a_monster_then_it_closes_the_gap_again() {
        let mut game = Visualizer;
        let edge = GROUNDS[0].2;
        for npc in [None, Some(Npc::default())] {
            let request = Player {
                npc,
                ..Default::default()
            };
            let mut attacker = (
                edge - 1.0,
                400.0,
                game.spawn(
                    edge - 1.0,
                    400.0,
                    request.encode_to_vec().into(),
                    true,
                    String::new(),
                ),
            );
            let mut prey = (edge, 400.0, monster(&mut game));
            game.message(&mut prey.2, damage(7, Direction::Right), false, 100);
            let target = (7, attacker.0, attacker.1, attacker.2.clone());
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 100);
            assert_eq!((prey.0, prey.1), (edge, 400.0));
            assert_eq!(prey.2.attack_hit_at, Some(110));
            if npc.is_none() {
                walk(&mut game, &mut attacker.2, Direction::Right);
                walk(&mut game, &mut attacker.2, Direction::None);
                game.message(&mut attacker.2, attack(), true, 108);
            }
            let sent = step_among(
                &mut game,
                7,
                &mut attacker,
                &[(3, prey.0, prey.1, prey.2.clone())],
                108,
            );
            let [(3, hit)] = sent.as_slice() else {
                panic!("expected a hit: {sent:?}")
            };
            game.message(&mut prey.2, hit.clone(), false, 109);
            step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), 109);
            assert_eq!((prey.0, prey.1), (edge + 1.0, 400.0));
            assert_eq!(prey.2.attack_hit_at, None);
            for tick in 110..150 {
                assert!(
                    step_among(&mut game, 3, &mut prey, std::slice::from_ref(&target), tick)
                        .is_empty()
                );
                if prey.2.attack_hit_at.is_some() {
                    break;
                }
            }
            assert_eq!(prey.0, edge);
            assert!(prey.2.attack_hit_at.is_some_and(|hit| hit > 110));
        }
    }

    #[test]
    fn monster_attacks_when_the_final_stride_rounds_to_its_current_position() {
        let mut game = Visualizer;
        let mut monster = (513.0, 400.0, monster(&mut game));
        let player = game.spawn(511.99997, 400.0, Bytes::new(), true, String::new());
        let target = (7, 511.99997, 400.0, player);
        game.message(&mut monster.2, damage(7, Direction::Right), false, 100);
        for tick in 100..110 {
            assert!(
                step_among(
                    &mut game,
                    3,
                    &mut monster,
                    std::slice::from_ref(&target),
                    tick
                )
                .is_empty()
            );
            assert_eq!((monster.0, monster.1), (513.0, 400.0));
        }
        assert_eq!(
            step_among(
                &mut game,
                3,
                &mut monster,
                std::slice::from_ref(&target),
                110
            ),
            vec![(7, damage(3, Direction::Left))]
        );
        assert_eq!((monster.0, monster.1), (513.0, 400.0));
        assert_eq!(monster.2.direction(), Direction::None);
    }

    #[test]
    fn a_hit_monster_walks_to_its_attacker_and_attacks_it() {
        let mut game = Visualizer;
        let player = (
            7,
            504.0,
            400.0,
            game.spawn(504.0, 400.0, Bytes::new(), true, String::new()),
        );
        let mut monster = (500.0, 400.0, monster(&mut game));
        game.message(&mut monster.2, damage(7, Direction::Left), false, 100);

        let mut hits = Vec::new();
        for tick in 100..200 {
            let out = step_among(
                &mut game,
                3,
                &mut monster,
                std::slice::from_ref(&player),
                tick,
            );
            if !out.is_empty() {
                assert_eq!(out, vec![(7, damage(3, Direction::Right))], "tick {tick}");
                assert_eq!((monster.0, monster.1), (503.0, 400.0), "tick {tick}");
                hits.push(tick);
            }
        }
        assert!(hits.len() >= 2, "{hits:?}");
        assert!(
            hits.windows(2)
                .all(|w| w[1] - w[0] == MONSTER_PREPARE_TICKS + ATTACK_TICKS),
            "{hits:?}"
        );
        assert_eq!(monster.2.facing(), Direction::Right);
    }

    #[test]
    fn a_monster_waits_for_its_attack_to_end_before_following_a_fleeing_target() {
        let mut game = Visualizer;
        let mut monster = (500.0, 400.0, monster(&mut game));
        let player = game.spawn(500.5, 400.0, Bytes::new(), true, String::new());
        game.message(&mut monster.2, damage(7, Direction::Left), false, 100);
        let nearby = (7, 500.5, 400.0, player.clone());
        assert!(step_among(&mut game, 3, &mut monster, &[nearby], 100).is_empty());
        assert_eq!((monster.0, monster.1), (500.0, 400.0));
        let fled = (7, 504.0, 400.0, player);
        let end = monster.2.attack_hit_at.unwrap() + ATTACK_TICKS;
        for tick in 101..end {
            assert!(
                step_among(
                    &mut game,
                    3,
                    &mut monster,
                    std::slice::from_ref(&fled),
                    tick
                )
                .is_empty()
            );
            assert_eq!((monster.0, monster.1), (500.0, 400.0), "tick {tick}");
        }
        assert!(
            step_among(&mut game, 3, &mut monster, std::slice::from_ref(&fled), end).is_empty()
        );
        assert!(monster.0 > 500.0);
    }

    #[test]
    fn monster_hits_only_a_living_target_strictly_in_front() {
        let mut game = Visualizer;
        let alive = game.spawn(501.0, 400.0, Bytes::new(), true, String::new());
        let dead = Player {
            hp: 0,
            ..alive.clone()
        };
        for (x, y, state) in [
            (501.0, 400.0, dead),
            (499.0, 400.0, alive.clone()),
            (500.0, 401.0, alive.clone()),
        ] {
            let mut monster = (500.0, 400.0, monster(&mut game));
            game.message(&mut monster.2, damage(7, Direction::Left), false, 100);
            step_among(
                &mut game,
                3,
                &mut monster,
                &[(7, 501.0, 400.0, alive.clone())],
                100,
            );
            assert!(step_among(&mut game, 3, &mut monster, &[(7, x, y, state)], 110).is_empty());
        }
    }

    /// 쫓기를 그만두고 돌아다니는 몬스터는 걷는 쪽을 본다. 쫓던 쪽을 계속 보면 클라이언트에서 한쪽을 보며 다른 쪽으로 걷는다.
    #[test]
    fn a_monster_roaming_after_a_chase_faces_where_it_walks() {
        let mut game = Visualizer;
        let mut monster = spawned(|p| p.monster.is_some()).remove(0);
        game.message(&mut monster.2, damage(7, Direction::Right), false, 100);
        let player = (
            7,
            monster.0 + 1.0,
            monster.1,
            game.spawn(0.0, 0.0, Bytes::new(), true, String::new()),
        );
        step_among(
            &mut game,
            3,
            &mut monster,
            std::slice::from_ref(&player),
            100,
        );
        let chased = monster.2.facing();

        let mut walked = Vec::new();
        for tick in 101..1000 {
            step_among(&mut game, 3, &mut monster, &[], tick);
            if monster.2.direction() != Direction::None {
                assert_eq!(monster.2.facing(), monster.2.direction(), "tick {tick}");
                walked.push(monster.2.direction());
            }
        }
        assert!(walked.iter().any(|&d| d != chased), "{walked:?}");
    }

    /// 때린 대상을 사냥터 밖까지 쫓다가, 대상이 죽거나 멀어지면 걸어서 돌아온다.
    #[test]
    fn a_chasing_monster_walks_outside_and_returns_when_its_target_is_lost() {
        let mut game = Visualizer;
        let edge = GROUNDS[0].2;
        let mut monster = (edge, 400.0, monster(&mut game));
        game.message(&mut monster.2, damage(7, Direction::Left), false, 100);
        let player = game.spawn(edge + 4.0, 400.0, Bytes::new(), true, String::new());
        let target = (7, edge + 4.0, 400.0, player.clone());
        for tick in 100..120 {
            step_among(
                &mut game,
                3,
                &mut monster,
                std::slice::from_ref(&target),
                tick,
            );
        }
        assert!(monster.0 > edge + 0.5);
        let dead = Player {
            hp: 0,
            ..player.clone()
        };
        for lost in [(7, edge + 20.0, 400.0, player), (7, target.1, 400.0, dead)] {
            let mut returning = monster.clone();
            step_among(
                &mut game,
                3,
                &mut returning,
                std::slice::from_ref(&lost),
                120,
            );
            assert_eq!(returning.2.monster.unwrap().target, None);
            assert!(edge < returning.0 && returning.0 < monster.0);
            for tick in 121..160 {
                step_among(
                    &mut game,
                    3,
                    &mut returning,
                    std::slice::from_ref(&lost),
                    tick,
                );
            }
            assert!(returning.0 <= edge);
        }
    }

    /// 맞지 않은 몬스터는 플레이어가 바로 옆에 있어도 아무도 없을 때처럼 돌아다니고 치지 않는다.
    #[test]
    fn a_monster_not_hit_ignores_players_next_to_it() {
        let mut game = Visualizer;
        let mut alone = spawned(|p| p.monster.is_some()).remove(0);
        let mut beside = alone.clone();
        let player = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        for tick in 0..2000 {
            step(&mut game, &mut alone, tick);
            let next_to = (7, beside.0 + 1.0, beside.1, player.clone());
            assert_eq!(
                step_among(&mut game, 3, &mut beside, &[next_to], tick),
                vec![]
            );
            assert_eq!(beside, alone, "tick {tick}");
        }
    }

    /// 플레이어는 피해로 HP를 잃고 0이면 죽는다. 죽은 동안 입력이 있어도 움직이지 않고, Space를 눌러도 공격하지 않으며,
    /// RESPAWN_TICKS 뒤에 맵의 시작 지점에서 HP가 찬 채로 되살아나 다시 걷는다.
    #[test]
    fn a_dead_player_stays_still_then_respawns_full_at_the_start() {
        let mut game = Visualizer;
        let mut player = (
            520.0,
            400.0,
            game.spawn(520.0, 400.0, Bytes::new(), true, String::new()),
        );
        player.2.hp = DAMAGE;
        game.message(&mut player.2, damage(3, Direction::Right), false, 100);
        assert_eq!(player.2.hp, 0);
        let right = PlayerInput {
            direction: Direction::Right as i32,
        };
        game.input(&mut player.2, right.encode_to_vec().into());
        game.message(&mut player.2, attack(), true, 101);
        let monster = (3, 521.0, 400.0, monster(&mut game));
        for tick in 101..100 + RESPAWN_TICKS {
            let out = step_among(
                &mut game,
                7,
                &mut player,
                std::slice::from_ref(&monster),
                tick,
            );
            assert_eq!(out, vec![], "tick {tick}");
            assert_eq!((player.0, player.1), (520.0, 400.0), "tick {tick}");
        }

        step_among(
            &mut game,
            7,
            &mut player,
            std::slice::from_ref(&monster),
            100 + RESPAWN_TICKS,
        );
        assert_eq!((player.0, player.1), (START.0 as f32, START.1 as f32));
        assert_eq!(player.2.hp, MAX_HP);
        step_among(&mut game, 7, &mut player, &[], 101 + RESPAWN_TICKS);
        assert!(player.0 > START.0 as f32);
    }

    /// 쫓던 플레이어가 죽거나 월드 뷰에서 보이지 않으면 치지 않고 쫓기를 그만둔다.
    #[test]
    fn a_monster_gives_up_on_a_dead_or_unseen_target() {
        let mut game = Visualizer;
        let mut dead = game.spawn(0.0, 0.0, Bytes::new(), true, String::new());
        dead.hp = 0;
        for others in [vec![(7, 501.0, 400.0, dead)], vec![]] {
            let mut monster = (500.0, 400.0, monster(&mut game));
            game.message(&mut monster.2, damage(7, Direction::Left), false, 100);
            assert_eq!(step_among(&mut game, 3, &mut monster, &others, 100), vec![]);
            assert_eq!(monster.2.monster.unwrap().target, None, "{others:?}");
        }
    }
}
