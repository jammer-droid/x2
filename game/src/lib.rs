//! visualizer 게임. node 바이너리가 게임을, map 바이너리가 맵을 여기서 가져다 쓴다(docs/specs/architecture.md, docs/specs/game/map.md).

mod behavior;
mod combat;
pub mod map;
mod movement;
mod pickup;
mod projectile;
mod request;
pub mod visualizer;

/// tools/protogen이 생성한다. 손으로 고치지 않는다.
pub mod proto {
    include!("proto/x2.visualizer.rs");
}
