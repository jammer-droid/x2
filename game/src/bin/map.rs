//! visualizer 게임의 맵을 만들어 `config/map.bin`에 쓴다. gw가 그 파일을 읽어 클라이언트에 보낸다(docs/adr/0017).
//! 맵을 바꾸면 다시 돌려 파일을 함께 커밋한다.
//! 사용: cargo run --bin map

use prost::Message;

fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../config/map.bin");
    std::fs::write(path, x2_game::map::generate().encode_to_vec()).unwrap();
}
