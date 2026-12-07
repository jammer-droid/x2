//! visualizer 게임: 플레이어가 입력이 가리킨 방향으로 걷는다.

use prost::Message;
use prost::bytes::Bytes;
use x2::world::{Game, WORLD_MAX};

use crate::proto::{Direction, Player, PlayerInput};

/// 걷는 속도. 1초에 가는 타일 수다. 맵 파일에 실어 클라이언트도 이 값으로 예측한다.
pub(crate) const SPEED: f32 = 5.0;

pub struct Visualizer;

impl Game for Visualizer {
    type State = Player;

    /// 서 있는 플레이어 하나를 만든다.
    fn spawn(&mut self, _x: f32, _y: f32) -> Player {
        Player::default()
    }

    /// 입력의 방향을 플레이어에 적는다. 풀지 못한 입력은 버린다.
    fn input(&mut self, player: &mut Player, content: Bytes) {
        if let Ok(input) = PlayerInput::decode(content) {
            player.direction = input.direction;
        }
    }

    /// 적힌 방향으로 걷고 월드 끝(0, WORLD_MAX)에서 멈춘다.
    fn step(&mut self, x: &mut f32, y: &mut f32, player: &mut Player, dt: f32) {
        let (dx, dy) = match player.direction() {
            Direction::None => (0.0, 0.0),
            Direction::Up => (0.0, 1.0),
            Direction::Down => (0.0, -1.0),
            Direction::Left => (-1.0, 0.0),
            Direction::Right => (1.0, 0.0),
        };
        *x = (*x + dx * SPEED * dt).clamp(0.0, WORLD_MAX);
        *y = (*y + dy * SPEED * dt).clamp(0.0, WORLD_MAX);
    }
}
