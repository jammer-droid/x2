//! visualizer 게임의 맵을 만들어 `config/map.bin`에 쓴다. gw가 그 파일을 읽어 클라이언트에 보낸다(docs/adr/0017).
//! 맵을 바꾸면 다시 돌려 파일을 함께 커밋한다.
//! 사용: cargo run --bin map

use prost::Message;
use x2::world::WORLD_MAX;

/// tools/protogen이 생성한다. 손으로 고치지 않는다. 여기서는 맵의 메시지만 쓴다.
#[allow(dead_code)]
mod proto {
    include!("../proto/x2.visualizer.rs");
}
use proto::TileKind::{self, *};
use proto::{MapContent, TileSpec};

/// 맵 한 변의 타일 수
const SIZE: i32 = WORLD_MAX as i32;
/// 시작 지점. 클라이언트가 여기에 spawn한다. 이곳을 지나는 가로세로 길이 월드를 가로지른다.
const START: (i32, i32) = (495, 495);
/// 마을 사이의 거리. 마을은 시작 지점과, 거기서 길을 따라 이 거리마다 있다.
const VILLAGE_GAP: i32 = 200;
/// 마을 한가운데에서 마을 끝까지의 칸 수. 이 안에는 물과 숲이 없다.
const VILLAGE: i32 = 26;
/// 마을 한가운데에서 광장 끝까지의 칸 수
const PLAZA: i32 = 6;

fn main() {
    let mut map = Map {
        tiles: vec![Grass as u8; (SIZE * SIZE) as usize],
        covered: vec![false; (SIZE * SIZE) as usize],
    };
    map.ground();
    for (cx, cy) in villages() {
        map.village(cx, cy);
    }
    map.nature();
    let content = MapContent {
        kinds: (0..)
            .map_while(|i| TileKind::try_from(i).ok())
            .map(spec)
            .collect(),
        tiles: map.tiles.into(),
    };
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../config/map.bin");
    std::fs::write(path, content.encode_to_vec()).unwrap();
}

/// 마을 한가운데들
fn villages() -> impl Iterator<Item = (i32, i32)> {
    (-2..=2).flat_map(|i| {
        let along = i * VILLAGE_GAP;
        [(START.0 + along, START.1), (START.0, START.1 + along)]
    })
}

fn in_village(x: i32, y: i32, reach: i32) -> bool {
    villages().any(|(cx, cy)| (x - cx).abs() <= reach && (y - cy).abs() <= reach)
}

/// 월드를 가로지르는 길 한가운데에서 가로나 세로로 reach칸 안인가
fn by_road(x: i32, y: i32, reach: i32) -> bool {
    (x - START.0).abs() <= reach || (y - START.1).abs() <= reach
}

/// 마을 안의 길인가. 마을마다 한가운데를 지나는 가로세로 길이 마을 끝까지 나 있고, 한가운데는 광장으로 넓어진다.
fn street(x: i32, y: i32) -> bool {
    villages().any(|(cx, cy)| {
        let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
        dx.max(dy) <= PLAZA || dx.max(dy) <= VILLAGE && dx.min(dy) <= 1
    })
}

/// kind가 맵에 놓이는 모양: 그림이 덮는 칸 수(가로, 세로)와 그 밑에 깔린 바닥.
/// 이 표가 원본이다. 맵 파일에 실어 클라이언트도 이것을 읽는다. 종류를 더하면 여기에 적어야 빌드된다.
fn spec(kind: TileKind) -> TileSpec {
    let (width, height, ground) = match kind {
        Grass | Flower | Tuft | Bush | Rock | Barrel | Flag => (1, 1, Grass),
        Road => (1, 1, Road),
        Water => (1, 1, Water),
        Tree => (2, 2, Grass),
        BigTree | Shop => (3, 3, Grass),
        House => (4, 3, Grass),
        Stall => (3, 2, Grass),
        Statue => (2, 3, Road),
        Gate => (3, 2, Road),
    };
    TileSpec {
        kind: kind as i32,
        width,
        height,
        ground: ground as i32,
    }
}

struct Map {
    tiles: Vec<u8>,     // (x, y) 칸의 타일 종류가 y × SIZE + x번째다.
    covered: Vec<bool>, // 놓인 것의 그림이 덮은 칸. 그 위에는 다른 것을 놓지 않는다.
}

impl Map {
    /// 바닥을 깐다. 길은 3칸 폭이다. 물은 길과 마을에서 떨어진 곳에 고인다.
    fn ground(&mut self) {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let kind = if by_road(x, y, 1) || street(x, y) {
                    Road
                } else if !by_road(x, y, 4)
                    && !in_village(x, y, VILLAGE)
                    && 0.7 * noise(x, y, 32, 1) + 0.3 * noise(x, y, 8, 2) > 0.72
                {
                    Water
                } else {
                    continue;
                };
                self.tiles[(y * SIZE + x) as usize] = kind as u8;
            }
        }
    }

    /// (cx, cy)가 한가운데인 마을을 놓는다. 집과 가게의 문은 아래를 본다.
    fn village(&mut self, cx: i32, cy: i32) {
        // 광장 북쪽의 조각상, 광장 네 모서리 밖의 깃발, 세로 길이 마을을 나서는 두 곳의 문
        self.put(Statue, cx - 1, cy + 3);
        for (dx, dy) in [(-7, -7), (7, -7), (-7, 7), (7, 7)] {
            self.put(Flag, cx + dx, cy + dy);
        }
        self.put(Gate, cx - 1, cy + VILLAGE - 1);
        self.put(Gate, cx - 1, cy - VILLAGE);
        // 가로 길 북쪽에 길을 보고 늘어선 집과 가게, 그 사이의 통
        for dx in [-23, -18, 14, 19] {
            self.put(House, cx + dx, cy + 3);
        }
        self.put(Shop, cx - 13, cy + 3);
        self.put(Shop, cx + 9, cy + 3);
        for dx in [-14, -10, 12, 13] {
            self.put(Barrel, cx + dx, cy + 3);
        }
        // 가로 길 남쪽과 세로 길 양쪽의 집
        for dx in [-21, -15, 10, 16] {
            self.put(House, cx + dx, cy - 5);
        }
        for dy in [10, 15, 20, -12, -18] {
            self.put(House, cx + 3, cy + dy);
        }
        for dy in [12, 18, -11, -16, -21] {
            self.put(House, cx - 6, cy + dy);
        }
        // 광장 북동쪽의 장터
        self.put(Stall, cx + 8, cy + 8);
        self.put(Stall, cx + 13, cy + 8);
        self.put(Stall, cx + 10, cy + 12);
        for (dx, dy) in [(11, 8), (12, 8), (16, 8), (13, 12), (9, 12)] {
            self.put(Barrel, cx + dx, cy + dy);
        }
    }

    /// 남은 풀밭에 나무와 풀꽃을 놓는다. 숲에는 나무가 촘촘히 서고, 16칸 구획 넷 가운데 하나는 꽃밭이다.
    fn nature(&mut self) {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let h = hash(x, y);
                let wild = !by_road(x, y, 4) && !in_village(x, y, VILLAGE);
                let wood = wild && 0.75 * noise(x, y, 48, 3) + 0.25 * noise(x, y, 12, 4) > 0.58;
                let kind = if wood && y % 2 == 0 && (x + y / 2) % 2 == 0 && !h.is_multiple_of(7) {
                    Tree
                } else if wild && h % 2500 == 3 {
                    BigTree
                } else if !by_road(x, y, 4) && h % 300 == 4 {
                    Tree
                } else if hash(x >> 4, y >> 4).is_multiple_of(4) && h % 5 == 1 {
                    Flower
                } else if h % 23 == 2 {
                    Tuft
                } else if h % 97 == 5 {
                    Bush
                } else if h % 211 == 6 {
                    Rock
                } else {
                    continue;
                };
                self.put(kind, x, y);
            }
        }
    }

    /// kind를 (x, y)에 놓는다. 그림은 그 칸에서 오른쪽과 위로 뻗는다.
    /// 그림이 덮을 칸이 모두 월드 안이고, 덮이지 않았고, 바닥이 kind 밑에 깔리는 바닥일 때만 놓는다.
    fn put(&mut self, kind: TileKind, x: i32, y: i32) {
        let TileSpec {
            width,
            height,
            ground,
            ..
        } = spec(kind);
        let (w, h) = (width as i32, height as i32);
        if x < 0 || y < 0 || x + w > SIZE || y + h > SIZE {
            return;
        }
        let cells =
            || (y..y + h).flat_map(move |cy| (x..x + w).map(move |cx| (cy * SIZE + cx) as usize));
        if cells().any(|i| self.covered[i] || self.tiles[i] != ground as u8) {
            return;
        }
        for i in cells() {
            self.covered[i] = true;
        }
        self.tiles[(y * SIZE + x) as usize] = kind as u8;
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

/// 가까운 칸끼리 값이 비슷한 난수(0~1). 한 변이 cell칸인 격자의 꼭짓점마다 난수를 두고 그 사이를 부드럽게 잇는다.
/// seed가 다르면 다른 무늬다.
fn noise(x: i32, y: i32, cell: i32, seed: i32) -> f32 {
    let corner =
        |i: i32, j: i32| (hash(x / cell + i + seed * 7919, y / cell + j) % 1024) as f32 / 1023.0;
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (
        smooth((x % cell) as f32 / cell as f32),
        smooth((y % cell) as f32 / cell as f32),
    );
    let (below, above) = (
        corner(0, 0) + (corner(1, 0) - corner(0, 0)) * fx,
        corner(0, 1) + (corner(1, 1) - corner(0, 1)) * fx,
    );
    below + (above - below) * fy
}
