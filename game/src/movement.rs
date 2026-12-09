use x2::world::{View, WORLD_MAX};

use crate::map::blocked;
use crate::proto::{Direction, Player};

/// 걷는 속도. 1초에 가는 타일 수다. 맵 파일에 실어 클라이언트도 이 값으로 예측한다.
pub(crate) const SPEED: f32 = 5.0;
/// NPC와 플레이어, 또는 NPC끼리 겹치지 않고 설 수 있는 거리. 맵에 실어 예측도 같은 값을 쓴다.
pub(crate) const NPC_SPACING: f32 = 1.0;

pub(crate) const WORLD: (f32, f32, f32, f32) = (0.0, 0.0, WORLD_MAX, WORLD_MAX);

#[derive(Clone, Copy)]
pub(crate) enum Movement {
    Player(u32),
    Npc(u32),
    Monster((f32, f32, f32, f32)),
}

/// 막힌 칸이나 겹침이면 None. 월드나 사냥터 끝에서는 지금 자리가 도착 위치일 수 있다.
pub(crate) fn try_step(
    from: (f32, f32),
    direction: Direction,
    stride: f32,
    movement: Movement,
    view: &View<Player>,
) -> Option<(f32, f32)> {
    let (x0, y0, x1, y1) = match movement {
        Movement::Monster(bounds) => bounds,
        _ => WORLD,
    };
    let (x, y) = from;
    let (dx, dy) = toward(direction);
    let nx = (x + dx * stride).clamp(x0, x1);
    let ny = (y + dy * stride).clamp(y0, y1);
    if (nx, ny) == from && direction == Direction::None {
        return Some(from);
    }
    if blocked(nx, ny) {
        return None;
    }
    let id = match movement {
        Movement::Player(id) | Movement::Npc(id) => id,
        Movement::Monster(_) => return Some((nx, ny)),
    };
    let crowded = view.near(nx, ny, NPC_SPACING).any(|(other, ox, oy, p)| {
        if other == id
            || p.monster.is_some()
            || (matches!(movement, Movement::Player(_)) && p.npc.is_none())
        {
            return false;
        }
        let next = (nx - ox).powi(2) + (ny - oy).powi(2);
        next < NPC_SPACING * NPC_SPACING && dx * (ox - x) + dy * (oy - y) > 0.0
    });
    (!crowded).then_some((nx, ny))
}

/// direction 쪽으로 한 칸 가는 (x, y)의 변화. NONE이면 가지 않는다.
pub(crate) fn toward(direction: Direction) -> (f32, f32) {
    match direction {
        Direction::None => (0.0, 0.0),
        Direction::Up => (0.0, 1.0),
        Direction::Down => (0.0, -1.0),
        Direction::Left => (-1.0, 0.0),
        Direction::Right => (1.0, 0.0),
    }
}
