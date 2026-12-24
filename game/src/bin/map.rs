//! visualizer 게임의 맵과 기본·부하 시험용 spawn 목록을 `config/`에 쓴다.
//! gw가 맵을 읽어 클라이언트에 보내고(docs/specs/game/map.md), hub가 spawn 목록을 읽어 spawn한다(docs/specs/world/entity-lifecycle.md).
//! 사냥터를 바꾸면 생성 도구를 다시 돌려 맵과 두 spawn 목록을 함께 커밋한다.
//! 사용: cargo run --bin map

use prost::Message;
use x2_game::map;

fn main() {
    let config = concat!(env!("CARGO_MANIFEST_DIR"), "/../config");
    let world = map::generate();
    std::fs::write(format!("{config}/map.bin"), world.encode_to_vec()).unwrap();
    std::fs::write(
        format!("{config}/spawns.bin"),
        map::spawns().encode_to_vec(),
    )
    .unwrap();
    std::fs::write(
        format!("{config}/spawns-crowd.bin"),
        map::crowd_spawns(&world).encode_to_vec(),
    )
    .unwrap();
}
