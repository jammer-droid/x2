//! visualizer 게임: 구역마다 공 하나가 월드 끝에서 튕기며 움직인다.

use crate::proto::visualizer::Ball;
use crate::world::{Game, WORLD_MAX};

pub struct Visualizer;

impl Game for Visualizer {
    type State = Ball;

    /// 구역 가운데에 공 하나를 만든다.
    fn spawn(&mut self, zone: u32) -> (f32, f32, Ball) {
        (250.0 + 500.0 * zone as f32, 500.0, Ball { vx: 200.0, vy: 0.0 })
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
