//! visualizer 게임: 플레이어가 입력이 가리킨 방향으로 걷고, NPC가 집 둘레를 돌아다닌다.

use prost::Message;
use prost::bytes::Bytes;
use x2::world::{Game, WORLD_MAX};

use crate::proto::{Direction, Player, PlayerInput};

/// 걷는 속도. 1초에 가는 타일 수다. 맵 파일에 실어 클라이언트도 이 값으로 예측한다.
pub(crate) const SPEED: f32 = 5.0;
/// NPC가 걷는 속도
const NPC_SPEED: f32 = 2.0;
/// NPC는 집에서 가로나 세로로 이 칸 수를 넘게 벗어나면 집 쪽으로 돌아선다.
const NPC_ROAM: f32 = 8.0;

pub struct Visualizer;

impl Game for Visualizer {
    type State = Player;

    /// 내용에 적힌 entity를 만든다. 내용이 비면 서 있는 플레이어다.
    fn spawn(&mut self, _x: f32, _y: f32, content: Bytes) -> Player {
        Player::decode(content).unwrap_or_default()
    }

    /// 입력의 방향을 플레이어에 적는다. 풀지 못한 입력은 버린다.
    fn input(&mut self, player: &mut Player, content: Bytes) {
        if let Ok(input) = PlayerInput::decode(content) {
            player.direction = input.direction;
        }
    }

    /// 적힌 방향으로 걷고 월드 끝(0, WORLD_MAX)에서 멈춘다.
    /// NPC는 걸음이나 서 있기가 끝나면 다음 것을 고른다. 걸은 뒤에는 서고, 선 뒤에는 한 방향으로 걷는다.
    fn step(&mut self, x: &mut f32, y: &mut f32, player: &mut Player, dt: f32) {
        let mut speed = SPEED;
        if let Some(npc) = &mut player.npc {
            speed = NPC_SPEED;
            if npc.ticks == 0 {
                npc.seed ^= npc.seed << 13;
                npc.seed ^= npc.seed >> 17;
                npc.seed ^= npc.seed << 5;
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
        let (dx, dy) = match player.direction() {
            Direction::None => (0.0, 0.0),
            Direction::Up => (0.0, 1.0),
            Direction::Down => (0.0, -1.0),
            Direction::Left => (-1.0, 0.0),
            Direction::Right => (1.0, 0.0),
        };
        *x = (*x + dx * speed * dt).clamp(0.0, WORLD_MAX);
        *y = (*y + dy * speed * dt).clamp(0.0, WORLD_MAX);
    }
}
