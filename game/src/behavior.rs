use x2::SIM_TICK;
use x2::world::View;

use crate::combat::REACH;
use crate::map::ground_bounds;
use crate::movement::{
    BODY_SIZE, MONSTER_SPEED, Movement, NPC_SPEED, SPEED, WORLD, toward, try_step,
};
use crate::proto::{Direction, MonsterAttack, Player, player::Kind as EntityKind};
use crate::visualizer::{NPC_ROAM, xorshift};

/// NPC와 몬스터가 대상을 찾고 쫓는 거리. 월드 뷰를 읽는 반경이라 halo의 폭보다 좁다.
const CHASE_RANGE: f32 = 6.0;
/// 쫓는 몬스터는 플레이어와 가로세로 모두 이 칸 수 안이면 멈춘다.
const HOLD: f32 = 1.0;

pub(crate) enum Action {
    Step((f32, f32)),
    Strike { target: u32, direction: Direction },
    PrepareStrike,
}

pub(crate) fn decide(
    id: u32,
    from: (f32, f32),
    player: &mut Player,
    view: &View<Player>,
) -> Action {
    let (x, y) = from;
    let dt = SIM_TICK.as_secs_f32();
    let mut stride = SPEED * dt;
    let mut movement = Movement {
        id,
        size: BODY_SIZE,
        bounds: WORLD,
    };
    let walking = player.direction();
    if let Some(EntityKind::Npc(npc)) = &mut player.kind {
        stride = NPC_SPEED * dt;
        let open = |direction| try_step(from, direction, stride, movement, view).is_some();
        if let Some(patrol) = &mut npc.patrol {
            let path = &crate::map::ROUTES[patrol.route as usize];
            let mut next = patrol.next as usize;
            if (path.points[next].x, path.points[next].y) == from {
                next = (next + 1) % path.points.len();
                patrol.next = next as u32;
            }
            let point = path.points[next];
            let mut target = (point.x, point.y);
            if patrol.joining {
                let foot = path.foot(next, x, y);
                patrol.joining = foot != from;
                if patrol.joining {
                    target = foot;
                }
            }
            let (dx, dy) = (target.0 - x, target.1 - y);
            let direction = homeward(dx, dy, walking, open);
            let (mx, my) = toward(direction);
            let remaining = dx * mx + dy * my;
            if remaining > 0.0 {
                stride = stride.min(remaining);
            }
            player.direction = direction as i32;
            player.facing = player.direction;
            return Action::Step(try_step(from, direction, stride, movement, view).unwrap_or(from));
        }
        let nearest = nearest_living(view, x, y, CHASE_RANGE, Player::is_monster);
        if let Some((distance2, target, dx, dy)) = nearest {
            let direction = heading(dx, dy);
            let (hx, hy) = (npc.home_x - x, npc.home_y - y);
            npc.ticks = 0;
            if distance2 <= REACH * REACH && hx.abs().max(hy.abs()) <= NPC_ROAM {
                return Action::Strike { target, direction };
            }
            let (mx, my) = toward(direction);
            player.direction = if (hx - mx * stride).abs().max((hy - my * stride).abs()) > NPC_ROAM
            {
                homeward(hx, hy, walking, open)
            } else {
                direction
            } as i32;
        } else {
            let (hx, hy) = (npc.home_x - x, npc.home_y - y);
            if hx.abs().max(hy.abs()) > NPC_ROAM {
                npc.ticks = 0;
                player.direction = homeward(hx, hy, walking, open) as i32;
            } else {
                wander(&mut player.direction, &mut npc.ticks, &mut npc.seed, id);
            }
        }
    }
    let mut attack_if_stopped = false;
    let mut sidestep = None;
    if let Some(EntityKind::Monster(monster)) = &mut player.kind {
        movement.size = monster.species().spec().body_size;
        stride = MONSTER_SPEED * dt;
        let chased = match monster.target {
            Some(target) => view
                .near(x, y, CHASE_RANGE)
                .find(|&(id, _, _, other)| id == target && other.hp > 0)
                .map(|(id, tx, ty, _)| (id, tx - x, ty - y)),
            None => nearest_living(view, x, y, CHASE_RANGE, Player::is_player)
                .map(|(_, id, dx, dy)| (id, dx, dy)),
        };
        if let Some((target, dx, dy)) = chased {
            monster.target = Some(target);
            player.direction = heading(dx, dy) as i32;
            let spec = monster.species().spec();
            let in_range = dx * dx + dy * dy <= spec.radius * spec.radius;
            stride = if in_range && spec.attack() != MonsterAttack::Melee {
                0.
            } else if !in_range && spec.attack() == MonsterAttack::Melee && dx != 0. && dy != 0. {
                // 몸의 모서리에서 공격 거리 밖에 멈추지 않도록 가까운 축부터 맞춘다.
                let (ax, ay) = if dx.abs() < dy.abs() {
                    (dx, 0.)
                } else {
                    (0., dy)
                };
                if dx.abs().max(dy.abs()) < (movement.size + BODY_SIZE) * 0.5 + SPEED * dt {
                    sidestep = Some(heading(ax - dx, ay - dy));
                }
                player.direction = heading(ax, ay) as i32;
                stride.min(ax.abs() + ay.abs())
            } else {
                (dx.abs().max(dy.abs()) - HOLD).clamp(0.0, stride)
            };
            attack_if_stopped = in_range;
        } else {
            monster.target = None;
            let ground = ground_bounds(monster.ground);
            let (gx, gy) = (x.clamp(ground.0, ground.2), y.clamp(ground.1, ground.3));
            if (gx, gy) != (x, y) {
                player.direction = heading(gx - x, gy - y) as i32;
            } else {
                movement.bounds = ground;
                wander(
                    &mut player.direction,
                    &mut monster.ticks,
                    &mut monster.seed,
                    0,
                );
            }
        }
    }
    let mut to = try_step(from, player.direction(), stride, movement, view);
    if to.is_none()
        && let Some(direction) = sidestep
    {
        player.direction = direction as i32;
        to = try_step(from, direction, MONSTER_SPEED * dt, movement, view);
    }
    if player.direction != Direction::None as i32 {
        player.facing = player.direction;
    }
    let to = to.unwrap_or(from);
    if to == from && attack_if_stopped {
        player.direction = Direction::None as i32;
        return Action::PrepareStrike;
    }
    Action::Step(to)
}

pub(crate) fn nearest_living(
    view: &View<Player>,
    x: f32,
    y: f32,
    radius: f32,
    eligible: impl Fn(&Player) -> bool,
) -> Option<(f32, u32, f32, f32)> {
    view.near(x, y, radius)
        .filter(|(_, _, _, p)| p.hp > 0 && eligible(p))
        .map(|(id, tx, ty, _)| {
            let (dx, dy) = (tx - x, ty - y);
            (dx * dx + dy * dy, id, dx, dy)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
}

fn wander(direction: &mut i32, ticks: &mut u32, seed: &mut u32, salt: u32) {
    if *ticks == 0 {
        // 같은 자리에 spawn한 NPC도 id가 다르면 다른 걸음을 고른다.
        *seed = seed.wrapping_add(salt);
        xorshift(seed);
        (*direction, *ticks) = if *direction != Direction::None as i32 {
            (Direction::None as i32, 20 + *seed % 61)
        } else {
            (1 + (*seed >> 8) as i32 % 4, 20 + *seed % 41)
        };
    }
    *ticks -= 1;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::{Monster, Npc};
    use std::collections::HashMap;
    use x2::world::Entity;

    #[test]
    fn a_monster_cannot_keep_a_roaming_npc_outside_its_home_range() {
        let mut npc = Player {
            kind: Some(EntityKind::Npc(Npc {
                home_x: 500.,
                home_y: 400.,
                ..Default::default()
            })),
            ..Default::default()
        };
        let monster = Player {
            hp: 1,
            kind: Some(EntityKind::Monster(Monster::default())),
            ..Default::default()
        };
        let world = HashMap::from([(3, Entity::new(510., 400., monster))]);
        let action = decide(2, (509., 400.), &mut npc, &View::new(&world, 100));
        assert!(matches!(action, Action::Step((x, _)) if x < 509.));
    }
}
