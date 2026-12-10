use x2::world::{View, WORLD_MAX};

use crate::map::blocked;
use crate::proto::{Direction, Player};

/// 플레이어를 놓을 자리를 찾는 칸 수. 놓을 자리에서 이만큼과 NPC_SPACING 안의 entity를 월드 뷰에서 읽으므로 halo의 폭보다 좁아야 한다(docs/adr/0022).
const PLACE_RANGE: u32 = 8;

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
        let blocks = p.is_npc() || (matches!(movement, Movement::Npc(_)) && p.is_player());
        if other == id || !blocks {
            return false;
        }
        let next = (nx - ox).powi(2) + (ny - oy).powi(2);
        next < NPC_SPACING * NPC_SPACING && dx * (ox - x) + dy * (oy - y) > 0.0
    });
    (!crowded).then_some((nx, ny))
}

/// 놓이는 중(`placing`)인 플레이어 id의 이번 tick 자리와, 다음 tick에도 놓이는 중인지.
/// 플레이어끼리는 서로 막지 않아, 한 점에 놓인 플레이어들은 겹친 채로 함께 걷는다. 그래서 (x, y)에서 가로세로로 정수 칸만큼 옮긴 자리 가운데,
/// 막히지 않고 살아 있는 다른 entity와 NPC_SPACING 안으로 겹치지 않는 가장 가까운 자리로 옮긴다. (x, y)가 비어 있으면 그대로 서고 놓기를 마친다.
/// 같은 tick에 옮기는 플레이어끼리는 서로의 새 자리를 보지 못해 같은 자리로 갈 수 있어, 옮겼으면 다음 tick에 다시 본다.
/// 놓이는 중인 둘이 겹치면 id가 작은 쪽이 서고 큰 쪽이 옮긴다. 같은 거리의 칸은 id가 정한 칸부터 봐서 함께 옮기는 플레이어끼리 엇갈리게 한다.
/// PLACE_RANGE 안에 빈 자리가 없으면 (x, y)에 서고 놓기를 마친다.
pub(crate) fn place(id: u32, (x, y): (f32, f32), view: &View<Player>) -> ((f32, f32), bool) {
    let free = |(px, py): (f32, f32)| {
        !blocked(px, py)
            && !view.near(px, py, NPC_SPACING).any(|(other, ox, oy, p)| {
                other != id
                    && p.hp > 0
                    && !(p.placing && other > id)
                    && (px - ox).powi(2) + (py - oy).powi(2) < NPC_SPACING * NPC_SPACING
            })
    };
    for d in 0..=PLACE_RANGE {
        let ring = (8 * d).max(1);
        for k in 0..ring {
            let (dx, dy) = ring_cell(d, (id % ring + k) % ring);
            let at = (
                (x + dx as f32).clamp(0.0, WORLD_MAX),
                (y + dy as f32).clamp(0.0, WORLD_MAX),
            );
            if free(at) {
                return (at, d != 0);
            }
        }
    }
    ((x, y), false)
}

/// 가운데에서 가로세로로 d칸 떨어진 정사각형 둘레의 i번째 칸. 둘레의 칸은 8d개이고, d가 0이면 가운데다.
fn ring_cell(d: u32, i: u32) -> (i32, i32) {
    let (d, i) = (d as i32, i as i32);
    let side = 2 * d;
    match i {
        _ if d == 0 => (0, 0),
        _ if i < side => (-d + i, -d),
        _ if i < 2 * side => (d, -d + i - side),
        _ if i < 3 * side => (d - (i - 2 * side), d),
        _ => (-d, d - (i - 3 * side)),
    }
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
