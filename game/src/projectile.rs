use prost::Message;
use prost::bytes::Bytes;
use x2::SIM_TICK;
use x2::world::{StepOutput, View, WORLD_MAX};

use crate::combat::{DAMAGE, damage};
use crate::movement::toward;
use crate::proto::{Direction, Player, Projectile, player};

const STRIDE: f32 = 10.0 * SIM_TICK.as_secs_f32();
const RADIUS: f32 = 0.5;

pub(crate) fn launch(shooter: u32, facing: Direction, dx: f32, dy: f32) -> Bytes {
    let length = dx.hypot(dy);
    let (dx, dy) = if length == 0. {
        toward(facing)
    } else {
        (dx / length, dy / length)
    };
    Player {
        facing: facing as i32,
        kind: Some(player::Kind::Projectile(Projectile {
            shooter,
            dx,
            dy,
            ..Default::default()
        })),
        ..Default::default()
    }
    .encode_to_vec()
    .into()
}

pub(crate) fn step(
    shot: &mut Projectile,
    facing: Direction,
    x: &mut f32,
    y: &mut f32,
    view: &View<Player>,
    out: &mut StepOutput,
) {
    if shot.consumed {
        return;
    }
    // 이번 걸음이 플레이어 둘레의 원에 처음 들어가는 거리로 고른다. 같은 거리면 작은 id가 먼저다.
    let hit = view
        .near(*x, *y, STRIDE + RADIUS)
        .filter_map(|(id, px, py, p)| {
            if !p.is_player() || p.hp == 0 {
                return None;
            }
            let (rx, ry) = (px - *x, py - *y);
            let along = rx * shot.dx + ry * shot.dy;
            let across = rx * shot.dy - ry * shot.dx;
            let chord_sq = RADIUS * RADIUS - across * across;
            if chord_sq < 0. {
                return None;
            }
            let half = chord_sq.sqrt();
            let entry = (along - half).max(0.);
            (along + half >= 0. && entry <= STRIDE).then_some((entry, id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    if let Some((_, id)) = hit {
        out.messages
            .push((id, damage(shot.shooter, facing, DAMAGE)));
        shot.consumed = true;
        out.despawn = true;
        return;
    }
    *x += shot.dx * STRIDE;
    *y += shot.dy * STRIDE;
    shot.age += 1;
    out.despawn =
        shot.age >= 10 || !(0.0..=WORLD_MAX).contains(x) || !(0.0..=WORLD_MAX).contains(y);
    shot.consumed = out.despawn;
}
