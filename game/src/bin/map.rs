//! visualizer 게임의 맵을 `config/map.bin`에, NPC와 몬스터의 spawn 목록을 `config/spawns.bin`에 쓴다.
//! gw가 맵을 읽어 클라이언트에 보내고(docs/adr/0017), hub가 spawn 목록을 읽어 spawn한다(docs/adr/0021).
//! 사냥터를 늘릴 때는 맵 생성 도구의 사냥터 목록을 고치고 다시 돌려 두 파일을 함께 커밋한다.
//! 사용: cargo run --bin map

use prost::Message;
use x2_game::map;

fn main() {
    let config = concat!(env!("CARGO_MANIFEST_DIR"), "/../config");
    std::fs::write(format!("{config}/map.bin"), map::generate().encode_to_vec()).unwrap();
    std::fs::write(
        format!("{config}/spawns.bin"),
        map::spawns().encode_to_vec(),
    )
    .unwrap();
}
