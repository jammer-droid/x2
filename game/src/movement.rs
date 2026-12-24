use x2::world::{View, WORLD_MAX};

use crate::map::blocked;
use crate::proto::{Direction, Player, player::Kind};

/// 캐릭터를 놓을 자리를 찾는 칸 수. 몸까지 포함한 조회 범위가 halo보다 좁아야 한다(docs/specs/world/interest.md).
pub(crate) const PLACE_RANGE: u32 = 8;

/// 걷는 속도. 1초에 가는 타일 수다. 맵 파일에 실어 클라이언트도 이 값으로 예측한다.
pub(crate) const SPEED: f32 = 5.0;
pub(crate) const BODY_SIZE: f32 = 1.;
pub(crate) const BOSS_BODY_SIZE: f32 = 2.;
pub(crate) const NPC_SPEED: f32 = 2.;
pub(crate) const MONSTER_SPEED: f32 = 1.5;

pub(crate) const WORLD: (f32, f32, f32, f32) = (0.0, 0.0, WORLD_MAX, WORLD_MAX);

#[derive(Clone, Copy)]
pub(crate) struct Movement {
    pub id: u32,
    pub size: f32,
    pub bounds: (f32, f32, f32, f32),
}

/// 살아 있는 캐릭터의 몸 크기와 걷는 속도.
pub(crate) fn body(p: &Player) -> Option<(f32, f32)> {
    if p.hp == 0 {
        return None;
    }
    match &p.kind {
        None => Some((BODY_SIZE, SPEED)),
        Some(Kind::Npc(_)) => Some((BODY_SIZE, NPC_SPEED)),
        Some(Kind::Monster(m)) => Some((m.species().spec().body_size, MONSTER_SPEED)),
        _ => None,
    }
}

fn overlaps(a: (f32, f32), b: (f32, f32), separation: f32) -> bool {
    (a.0 - b.0).abs().max((a.1 - b.1).abs()) < separation
}

// View::near는 원을 조회하므로 가장 큰 상대의 몸과 여유를 포함한 정사각형의 꼭짓점까지 본다.
fn search_radius(size: f32, margin: f32) -> f32 {
    ((size + BOSS_BODY_SIZE) * 0.5 + margin) * std::f32::consts::SQRT_2
}

/// 막힌 칸이나 겹침이면 None. 월드나 사냥터 끝에서는 지금 자리가 도착 위치일 수 있다.
pub(crate) fn try_step(
    from: (f32, f32),
    direction: Direction,
    stride: f32,
    movement: Movement,
    view: &View<Player>,
) -> Option<(f32, f32)> {
    let (x0, y0, x1, y1) = movement.bounds;
    let (x, y) = from;
    let (dx, dy) = toward(direction);
    let nx = (x + dx * stride).clamp(x0, x1);
    let ny = (y + dy * stride).clamp(y0, y1);
    if (nx, ny) == from {
        return Some(from);
    }
    if blocked(nx, ny) {
        return None;
    }
    let dt = x2::SIM_TICK.as_secs_f32();
    let crowded = view
        .near(nx, ny, search_radius(movement.size, SPEED * dt))
        .any(|(other, ox, oy, p)| {
            if other == movement.id {
                return false;
            }
            let Some((size, speed)) = body(p) else {
                return false;
            };
            let separation = (movement.size + size) * 0.5;
            let approach = dx * (ox - x) + dy * (oy - y);
            if overlaps(from, (ox, oy), separation) {
                return approach > 0. || (approach == 0. && movement.id > other);
            }
            approach > 0. && overlaps((nx, ny), (ox, oy), separation + speed * dt)
        });
    (!crowded).then_some((nx, ny))
}

/// 넉백 도착 자리에는 상대가 같은 tick에 걷거나 밀려올 거리까지 비워 둔다.
pub(crate) fn free_at(
    (x, y): (f32, f32),
    size: f32,
    knockback: f32,
    view: &View<Player>,
    occupant: impl Fn(u32, &Player) -> Option<(f32, f32)>,
) -> bool {
    let stride_time = x2::SIM_TICK.as_secs_f32();
    !blocked(x, y)
        && !view
            .near(
                x,
                y,
                search_radius(size, (SPEED * stride_time).max(knockback)),
            )
            .any(|(other, ox, oy, p)| {
                occupant(other, p).is_some_and(|(other_size, speed)| {
                    let mut margin = speed * stride_time;
                    if p.hp > 0 && p.is_monster() {
                        margin = margin.max(knockback);
                    }
                    let separation = (size + other_size) * 0.5 + margin;
                    overlaps((x, y), (ox, oy), separation)
                })
            })
}

/// 같은 tick에 놓이는 캐릭터는 서로의 새 위치를 보지 못하므로 옮긴 뒤 다음 tick에 다시 본다.
/// 겹친 둘 중 작은 id가 서고 큰 id가 옮긴다. 같은 거리의 칸은 id가 정한 칸부터 본다.
pub(crate) fn place(
    id: u32,
    (x, y): (f32, f32),
    player: &Player,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
    view: &View<Player>,
) -> Option<(f32, f32)> {
    let size = player
        .monster()
        .map_or(BODY_SIZE, |m| m.species().spec().body_size);
    let knockback = if player.hp == 0 {
        crate::combat::KNOCKBACK_DISTANCE
    } else {
        0.
    };
    let free = |at| {
        free_at(at, size, knockback, view, |other, p| {
            if other == id || (player.hp > 0 && p.placing && other > id) {
                return None;
            }
            // 같은 tick에 되살아나려는 몬스터끼리는 작은 id가 먼저 선다.
            if player.hp == 0 && p.placing && p.hp == 0 && other < id && view.tick() >= p.respawn_at
            {
                return p.monster().map(|m| (m.species().spec().body_size, 0.));
            }
            body(p)
        })
    };
    for d in 0..=PLACE_RANGE {
        let ring = (8 * d).max(1);
        for k in 0..ring {
            let (dx, dy) = ring_cell(d, (id % ring + k) % ring);
            let at = (x + dx as f32, y + dy as f32);
            if (x0..=x1).contains(&at.0) && (y0..=y1).contains(&at.1) && free(at) {
                return Some(at);
            }
        }
    }
    None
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
