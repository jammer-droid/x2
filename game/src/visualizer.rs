//! visualizer 게임: 플레이어가 입력이 가리킨 방향으로 걷고, NPC가 집 둘레를, 몬스터가 사냥터 안을 돌아다닌다.

use prost::Message;
use prost::bytes::Bytes;
use x2::world::{Game, WORLD_MAX};

use crate::proto::message_content::Kind;
use crate::proto::{Direction, MessageContent, Player, PlayerInput};

/// 걷는 속도. 1초에 가는 타일 수다. 맵 파일에 실어 클라이언트도 이 값으로 예측한다.
pub(crate) const SPEED: f32 = 5.0;
/// 공격이 이어지는 tick 수. 공격 사이의 시간이기도 하다. 맵 파일에 실어 클라이언트도 이 동안 그린다.
pub(crate) const ATTACK_TICKS: u64 = 8;
/// NPC가 걷는 속도
const NPC_SPEED: f32 = 2.0;
/// NPC는 집에서 가로나 세로로 이 칸 수를 넘게 벗어나면 집 쪽으로 돌아선다.
const NPC_ROAM: f32 = 8.0;
/// 몬스터가 걷는 속도
const MONSTER_SPEED: f32 = 1.5;
/// 사냥터들. (x0, y0, x1, y1)이고 몬스터는 x0 이상 x1 이하, y0 이상 y1 이하에 있다.
/// 마을과 겹치지 않는다. 처음 둘은 기본 구역 배치(2×2)의 경계 x = 500과 y = 500에 걸쳐, 몬스터가 구역을 넘나든다.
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

    /// 내용에 적힌 entity를 만든다. 내용이 비면 아래를 보고 서 있는 플레이어다.
    fn spawn(&mut self, _x: f32, _y: f32, content: Bytes) -> Player {
        if content.is_empty() {
            return Player {
                facing: Direction::Down as i32,
                ..Default::default()
            };
        }
        Player::decode(content).unwrap_or_default()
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

    /// 공격 메시지를 받으면 tick부터 ATTACK_TICKS 동안 공격한다. 공격이 끝나기 전에 닿은 것과 풀지 못한 내용은 버린다.
    fn message(&mut self, player: &mut Player, content: Bytes, tick: u64) {
        if let Ok(MessageContent {
            kind: Some(Kind::Attack(_)),
        }) = MessageContent::decode(content)
            && tick >= player.attack_until
        {
            player.attack_until = tick + ATTACK_TICKS;
        }
    }

    /// 적힌 방향으로 걷고 월드 끝(0, WORLD_MAX)에서 멈춘다. 몬스터는 자기 사냥터의 끝에서 멈춘다.
    /// NPC와 몬스터는 걸음이나 서 있기가 끝나면 다음 것을 고른다. 걸은 뒤에는 서고, 선 뒤에는 한 방향으로 걷는다.
    fn step(&mut self, x: &mut f32, y: &mut f32, player: &mut Player, dt: f32) {
        let mut speed = SPEED;
        if let Some(npc) = &mut player.npc {
            speed = NPC_SPEED;
            if npc.ticks == 0 {
                xorshift(&mut npc.seed);
                let (hx, hy) = (npc.home_x - *x, npc.home_y - *y);
                (player.direction, npc.ticks) = if player.direction != Direction::None as i32 {
                    (Direction::None as i32, 20 + npc.seed % 61)
                } else {
                    let direction = if hx.abs().max(hy.abs()) <= NPC_ROAM {
                        1 + (npc.seed >> 8) as i32 % 4
                    } else if hx.abs() > hy.abs() {
                        if hx > 0.0 {
                            Direction::Right as i32
                        } else {
                            Direction::Left as i32
                        }
                    } else if hy > 0.0 {
                        Direction::Up as i32
                    } else {
                        Direction::Down as i32
                    };
                    (direction, 20 + npc.seed % 41)
                };
            }
            npc.ticks -= 1;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (0.0, 0.0, WORLD_MAX, WORLD_MAX);
        if let Some(monster) = &mut player.monster {
            speed = MONSTER_SPEED;
            (x0, y0, x1, y1) = GROUNDS[monster.ground as usize];
            if monster.ticks == 0 {
                xorshift(&mut monster.seed);
                (player.direction, monster.ticks) = if player.direction != Direction::None as i32 {
                    (Direction::None as i32, 20 + monster.seed % 61)
                } else {
                    (1 + (monster.seed >> 8) as i32 % 4, 20 + monster.seed % 41)
                };
            }
            monster.ticks -= 1;
        }
        let (dx, dy) = match player.direction() {
            Direction::None => (0.0, 0.0),
            Direction::Up => (0.0, 1.0),
            Direction::Down => (0.0, -1.0),
            Direction::Left => (-1.0, 0.0),
            Direction::Right => (1.0, 0.0),
        };
        *x = (*x + dx * speed * dt).clamp(x0, x1);
        *y = (*y + dy * speed * dt).clamp(y0, y1);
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
    use crate::map;
    use crate::proto::{Attack, Npc};
    use x2::SIM_TICK;

    fn walk(game: &mut Visualizer, player: &mut Player, direction: Direction) {
        let input = PlayerInput {
            direction: direction as i32,
        };
        game.input(player, input.encode_to_vec().into());
        game.step(&mut 0.0, &mut 0.0, player, SIM_TICK.as_secs_f32());
    }

    /// 플레이어는 걷기 전에는 아래를 보고, 서면 마지막으로 걸은 쪽을 그대로 본다.
    #[test]
    fn a_standing_player_faces_where_it_last_walked() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new());
        assert_eq!(player.facing(), Direction::Down);

        walk(&mut game, &mut player, Direction::Left);
        walk(&mut game, &mut player, Direction::None);
        assert_eq!(player.direction(), Direction::None);
        assert_eq!(player.facing(), Direction::Left);
    }

    /// spawn 목록에서 content가 고른 entity들의 위치와 게임 상태
    fn spawned(pick: impl Fn(&Player) -> bool) -> Vec<(f32, f32, Player)> {
        map::spawns()
            .spawns
            .into_iter()
            .map(|s| (s.x, s.y, Visualizer.spawn(s.x, s.y, s.content)))
            .filter(|(_, _, p)| pick(p))
            .collect()
    }

    fn step(game: &mut Visualizer, (x, y, player): &mut (f32, f32, Player)) {
        game.step(x, y, player, SIM_TICK.as_secs_f32());
    }

    /// 클라이언트가 보내는 공격 메시지의 내용
    fn attack() -> Bytes {
        MessageContent {
            kind: Some(Kind::Attack(Attack {})),
        }
        .encode_to_vec()
        .into()
    }

    /// Space를 연달아 눌러도 공격이 끝나기 전에 닿은 공격은 무시하고, 끝난 tick부터 다시 공격한다.
    #[test]
    fn attack_messages_before_the_attack_ends_are_ignored() {
        let mut game = Visualizer;
        let mut player = game.spawn(0.0, 0.0, Bytes::new());

        game.message(&mut player, attack(), 100);
        assert_eq!(player.attack_until, 100 + ATTACK_TICKS);

        game.message(&mut player, attack(), 100 + ATTACK_TICKS - 1);
        assert_eq!(player.attack_until, 100 + ATTACK_TICKS);

        game.message(&mut player, attack(), 100 + ATTACK_TICKS);
        assert_eq!(player.attack_until, 100 + 2 * ATTACK_TICKS);
    }

    /// NPC의 걷는 규칙을 고정한다: 첫 마을의 NPC 셋이 5000 tick 걸은 뒤의 위치와 게임 상태.
    #[test]
    fn first_village_npcs_reach_fixed_states_after_5000_ticks() {
        let npc = |home_x, home_y, direction: Direction, ticks, seed| Player {
            direction: direction as i32,
            npc: Some(Npc {
                home_x,
                home_y,
                ticks,
                seed,
            }),
            ..Default::default()
        };
        let expected = [
            (
                498.5004,
                500.80035,
                npc(492.0, 495.0, Direction::Up, 18, 151009368),
            ),
            (
                490.29953,
                501.4004,
                npc(498.0, 495.0, Direction::None, 36, 782046555),
            ),
            (
                487.79956,
                490.59955,
                npc(495.0, 498.0, Direction::Down, 26, 3831769430),
            ),
        ];
        let mut game = Visualizer;
        let mut npcs = spawned(|p| p.npc.is_some());
        for npc in &mut npcs[..3] {
            for _ in 0..5000 {
                step(&mut game, npc);
            }
        }
        assert_eq!(npcs[..3], expected);
    }

    /// 어느 tick에도 몬스터는 자기 사냥터 안에 있고, 사냥터 안을 돌아다닌다.
    #[test]
    fn monsters_never_leave_their_hunting_ground() {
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
                step(&mut game, &mut monster);
            }
            assert!(moved, "{start:?}의 몬스터가 움직이지 않았다");
        }
    }

    /// 권한 node가 바뀌면 새 node는 Update로 받은 위치와 게임 상태에서 이어 간다.
    #[test]
    fn monster_walk_continues_from_a_copied_game_state() {
        let mut old = Visualizer;
        let mut monster = spawned(|p| p.monster.is_some()).remove(0);
        for _ in 0..300 {
            step(&mut old, &mut monster);
        }
        let mut new = Visualizer;
        let state = monster.2.encode_to_vec();
        let mut copy = (monster.0, monster.1, Player::decode(&state[..]).unwrap());
        for _ in 0..3000 {
            step(&mut old, &mut monster);
            step(&mut new, &mut copy);
            assert_eq!(copy, monster);
        }
    }
}
