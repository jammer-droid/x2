//! visualizer 게임의 맵을 만들어 `config/map.bin`에 쓴다. gw가 그 파일을 읽어 클라이언트에 보낸다(docs/adr/0017).
//! 맵을 바꾸면 다시 돌려 파일을 함께 커밋한다.
//! 사용: cargo run --bin map

use x2::world::WORLD_MAX;

/// tools/protogen이 생성한다. 손으로 고치지 않는다. 여기서는 `TileKind`만 쓴다.
#[allow(dead_code)]
mod proto {
    include!("../proto/x2.visualizer.rs");
}
use proto::TileKind;

/// 맵 한 변의 타일 수
const SIZE: i32 = WORLD_MAX as i32;
/// 시작 지점. 클라이언트가 여기에 spawn한다.
const START: (i32, i32) = (495, 495);

fn main() {
    let tiles: Vec<u8> = (0..SIZE * SIZE)
        .map(|i| tile(i % SIZE, i / SIZE) as u8)
        .collect();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../config/map.bin");
    std::fs::write(path, tiles).unwrap();
}

/// (x, y) 칸의 타일 종류. 시작 지점 둘레는 광장이고, 시작 지점을 지나는 가로세로 길이 있고, 나머지는 풀이다.
/// 풀에는 드문드문 풀포기와 버섯이 나고, 16칸 구획 넷 가운데 하나는 꽃밭이다.
fn tile(x: i32, y: i32) -> TileKind {
    let (dx, dy) = ((x - START.0).abs(), (y - START.1).abs());
    if dx <= 4 && dy <= 4 {
        return TileKind::Plaza;
    }
    if dx <= 1 || dy <= 1 {
        return TileKind::Road;
    }
    let h = hash(x, y);
    if hash(x >> 4, y >> 4).is_multiple_of(4) && h % 5 == 1 {
        TileKind::Flower
    } else if h % 61 != 2 {
        TileKind::Grass
    } else if (h / 61).is_multiple_of(3) {
        TileKind::Weed
    } else {
        TileKind::Mushroom
    }
}

/// 칸마다 정해진 난수. 같은 칸은 늘 같은 값이다.
fn hash(x: i32, y: i32) -> u32 {
    let h = (x as u32)
        .wrapping_mul(374761393)
        .wrapping_add((y as u32).wrapping_mul(668265263));
    let h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^ (h >> 16)
}
