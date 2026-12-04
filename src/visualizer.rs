//! visualizer 게임: 공이 월드 끝에서 튕기며 움직인다.

use crate::proto::visualizer::Ball;
use crate::world::{Game, WORLD_MAX};

pub struct Visualizer;

impl Game for Visualizer {
    type State = Ball;

    /// 오른쪽으로 가는 공 하나를 만든다.
    fn spawn(&mut self, _x: f32, _y: f32) -> Ball {
        Ball { vx: 200.0, vy: 0.0 }
    }

    fn step(&mut self, x: &mut f32, y: &mut f32, ball: &mut Ball, dt: f32) {
        advance(x, &mut ball.vx, dt);
        advance(y, &mut ball.vy, dt);
    }
}

/// 좌표 하나를 dt만큼 움직이고, 월드 끝(0, WORLD_MAX)을 넘으면 넘은 만큼 되돌려 튕긴다.
fn advance(p: &mut f32, v: &mut f32, dt: f32) {
    *p += *v * dt;
    if *p < 0.0 {
        *p = -*p;
        *v = -*v;
    } else if *p > WORLD_MAX {
        *p = 2.0 * WORLD_MAX - *p;
        *v = -*v;
    }
}
