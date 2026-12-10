//! visualizer 게임의 맵을 만든다. 바닥을 깔고, 마을을 놓고, 남은 풀밭에 자연을 놓는다. 사냥터 목록을 고치고 생성 도구를 다시 돌리면 맵 파일과 몬스터 spawn 목록이 함께 바뀐다.

use std::sync::LazyLock;

use prost::Message;
use x2::SIM_TICK;
use x2::proto::{Spawn, Spawns};
use x2::world::WORLD_MAX;

use crate::combat::ATTACK_TICKS;
use crate::movement::{BODY_SIZE, MONSTER_SPEED, NPC_SPEED, SPEED};
use crate::proto::TileKind::{self, *};
use crate::proto::{
    HuntingGround, MapContent, Monster, MonsterSpecies, Npc, Patrol, PatrolRoute, Player, TileSpec,
    Waypoint, player::Kind,
};
use crate::visualizer::{EXP_SEGMENT, MAX_HP};

/// 맵 한 변의 타일 수
const SIZE: i32 = WORLD_MAX as i32;
/// 시작 지점. 맵 파일에 실려 가고 클라이언트가 그 자리에 spawn한다. 죽은 플레이어도 여기서 되살아난다. 이곳을 지나는 가로세로 길이 월드를 가로지른다.
pub(crate) const START: (i32, i32) = (495, 495);
/// 마을 사이의 거리. 마을은 시작 지점과, 거기서 길을 따라 이 거리마다 있다.
const VILLAGE_GAP: i32 = 200;
/// 마을 한가운데들. 시작 지점과, 거기서 가로세로 길을 따라 VILLAGE_GAP마다 양쪽으로 둘씩이다.
const VILLAGES: [(i32, i32); 9] = {
    let ((x, y), d) = (START, VILLAGE_GAP);
    [
        (x, y),
        (x - 2 * d, y),
        (x - d, y),
        (x + d, y),
        (x + 2 * d, y),
        (x, y - 2 * d),
        (x, y - d),
        (x, y + d),
        (x, y + 2 * d),
    ]
};
/// 마을 한가운데에서 마을 끝까지의 칸 수. 이 안에는 물과 숲이 없다.
const VILLAGE: i32 = 26;
/// 마을 한가운데에서 광장 끝까지의 칸 수
const PLAZA: i32 = 6;
pub(crate) static ROUTES: LazyLock<Vec<PatrolRoute>> = LazyLock::new(|| {
    let mut routes = Vec::new();
    let point = |x: i32, y: i32| Waypoint {
        x: x as f32 + 0.5,
        y: y as f32 + 0.5,
    };
    for gap in -2..2 {
        let (x, y) = START;
        let left = x + gap * VILLAGE_GAP;
        routes.push(PatrolRoute {
            points: vec![point(left, y), point(left + VILLAGE_GAP, y)],
        });
        let bottom = y + gap * VILLAGE_GAP;
        // 광장 북쪽 조각상의 오른쪽을 지나 세로 길과 문의 가운데로 들어간다.
        let side = point(x + 1, bottom + PLAZA);
        let road = point(x, bottom + PLAZA);
        routes.push(PatrolRoute {
            points: vec![
                point(x + 1, bottom),
                side,
                road,
                point(x, bottom + VILLAGE_GAP),
                road,
                side,
            ],
        });
    }
    routes
});

impl PatrolRoute {
    // next로 향하는 가로 또는 세로 구간에서 (x, y)와 가장 가까운 자리.
    pub(crate) fn foot(&self, next: usize, x: f32, y: f32) -> (f32, f32) {
        let b = self.points[next];
        let a = self.points[if next == 0 {
            self.points.len() - 1
        } else {
            next - 1
        }];
        (
            x.clamp(a.x.min(b.x), a.x.max(b.x)),
            y.clamp(a.y.min(b.y), a.y.max(b.y)),
        )
    }
}

pub(crate) fn nearest_patrol(x: f32, y: f32) -> Patrol {
    ROUTES
        .iter()
        .enumerate()
        .flat_map(|(route, path)| {
            (1..=path.points.len()).map(move |i| {
                let next = i % path.points.len();
                let (px, py) = path.foot(next, x, y);
                (
                    (x - px).powi(2) + (y - py).powi(2),
                    Patrol {
                        route: route as u32,
                        next: next as u32,
                        joining: (x, y) != (px, py),
                    },
                )
            })
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap()
        .1
}

// 처음 둘은 구역 경계 x=500, y=500에 걸친다. id는 목록 순서와 독립이다.
const GROUNDS: [HuntingGround; 8] = [
    ground(0, (470., 370., 530., 420.), MonsterSpecies::Melee, 0, 6),
    ground(1, (560., 470., 640., 530.), MonsterSpecies::Melee, 0, 6),
    ground(2, (300., 300., 360., 360.), MonsterSpecies::Melee, 0, 6),
    ground(3, (630., 630., 690., 690.), MonsterSpecies::Melee, 0, 6),
    ground(4, (480., 524., 520., 560.), MonsterSpecies::Melee, 0, 6),
    ground(5, (528., 489., 548., 501.), MonsterSpecies::Ranged, 1, 6),
    ground(6, (442., 489., 462., 501.), MonsterSpecies::Area, 2, 6),
    ground(7, (492., 460., 498., 466.), MonsterSpecies::WorldBoss, 3, 1),
];

const fn ground(
    id: u32,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
    species: MonsterSpecies,
    sprite: u32,
    count: u32,
) -> HuntingGround {
    HuntingGround {
        id,
        x0,
        y0,
        x1,
        y1,
        species: species as i32,
        sprite,
        count,
    }
}

impl HuntingGround {
    fn bounds(&self) -> (f32, f32, f32, f32) {
        (self.x0, self.y0, self.x1, self.y1)
    }
}

pub(crate) fn ground_bounds(id: u32) -> (f32, f32, f32, f32) {
    GROUNDS
        .iter()
        .find(|g| g.id == id)
        .expect("unknown hunting ground")
        .bounds()
}

/// 맵 하나를 만든다. 같은 코드는 늘 같은 맵을 만든다.
pub fn generate() -> MapContent {
    generate_with(&GROUNDS)
}

fn generate_with(grounds: &[HuntingGround]) -> MapContent {
    let mut map = Map {
        grounds,
        tiles: vec![Grass as u8; (SIZE * SIZE) as usize],
        covered: vec![false; (SIZE * SIZE) as usize],
    };
    map.ground();
    for (cx, cy) in VILLAGES {
        map.village(cx, cy);
    }
    map.nature();
    MapContent {
        grounds: grounds.to_vec(),
        routes: ROUTES.clone(),
        kinds: (0..)
            .map_while(|i| TileKind::try_from(i).ok())
            .map(spec)
            .collect(),
        tiles: map.tiles.into(),
        width: SIZE as u32,
        height: SIZE as u32,
        start_x: START.0 as u32,
        start_y: START.1 as u32,
        speed: SPEED,
        npc_speed: NPC_SPEED,
        monster_speed: MONSTER_SPEED,
        sim_tick: SIM_TICK.as_secs_f32(),
        attack_ticks: ATTACK_TICKS as u32,
        monsters: (0..)
            .map_while(|i| MonsterSpecies::try_from(i).ok())
            .map(MonsterSpecies::spec)
            .collect(),
        max_hp: MAX_HP,
        exp_segment: EXP_SEGMENT,
        player_body_size: BODY_SIZE,
        npc_body_size: BODY_SIZE,
    }
}

/// 마을마다 한가운데 둘레에 NPC 셋을, 사냥터마다 데이터에 적힌 수만큼 몬스터를 흩어 두는 spawn 목록.
/// NPC는 spawn되는 자리가 집이다.
pub fn spawns() -> Spawns {
    spawns_for(&GROUNDS)
}

fn spawns_for(grounds: &[HuntingGround]) -> Spawns {
    let homes = VILLAGES
        .iter()
        .flat_map(|&(cx, cy)| [(-3, 0), (3, 0), (0, -3)].map(|(dx, dy)| (cx + dx, cy + dy)));
    spawns_at(homes, grounds)
}

/// 부하 시험은 마을마다 광장의 걸을 수 있는 칸 100개를 NPC의 집으로 쓴다.
pub fn crowd_spawns(map: &MapContent) -> Spawns {
    let blocked = blocked_cells(map);
    let homes = VILLAGES.iter().flat_map(|&(cx, cy)| {
        (cy - PLAZA..=cy + PLAZA)
            .flat_map(move |y| (cx - PLAZA..=cx + PLAZA).map(move |x| (x, y)))
            .filter(|&(x, y)| !blocked[(y * map.width as i32 + x) as usize])
            .take(100)
    });
    spawns_at(homes, &GROUNDS)
}

fn spawns_at(homes: impl Iterator<Item = (i32, i32)>, grounds: &[HuntingGround]) -> Spawns {
    let npcs = homes.enumerate().map(|(i, (x, y))| {
        let npc = Npc {
            home_x: x as f32,
            home_y: y as f32,
            ticks: 0,
            seed: hash(x, y) | 1,
            patrol: None,
        };
        let mut s = spawn(
            x,
            y,
            Player {
                kind: Some(Kind::Npc(npc)),
                ..Default::default()
            },
        );
        s.nickname = format!("주민{}", i + 1);
        s
    });
    let monsters = grounds.iter().flat_map(|g| {
        let (x0, y0, x1, y1) = g.bounds();
        (0..g.count).map(move |i| {
            let h = hash(g.id as i32, i as i32);
            let x = x0 as i32 + (h % (x1 - x0) as u32) as i32;
            let y = y0 as i32 + ((h >> 16) % (y1 - y0) as u32) as i32;
            let monster = Monster {
                ground: g.id,
                species: g.species,
                seed: h | 1,
                ..Default::default()
            };
            spawn(
                x,
                y,
                Player {
                    kind: Some(Kind::Monster(monster)),
                    sprite: g.sprite,
                    ..Default::default()
                },
            )
        })
    });
    Spawns {
        spawns: npcs.chain(monsters).collect(),
    }
}

/// (x, y)에 content로 만드는 spawn 요청. id는 hub가 매긴다.
fn spawn(x: i32, y: i32, content: Player) -> Spawn {
    Spawn {
        id: 0,
        x: x as f32,
        y: y as f32,
        content: content.encode_to_vec().into(),
        ..Default::default()
    }
}

fn in_village(x: i32, y: i32, reach: i32) -> bool {
    VILLAGES
        .iter()
        .any(|&(cx, cy)| (x - cx).abs() <= reach && (y - cy).abs() <= reach)
}

/// 사냥터 안이거나, 사냥터에서 왼쪽이나 아래로 reach칸 안인가. 큰 그림은 놓인 칸에서 오른쪽과 위로 뻗어, 그 칸에 놓은 것이 사냥터를 덮는다.
fn in_hunting_ground(grounds: &[HuntingGround], x: i32, y: i32, reach: i32) -> bool {
    grounds.iter().any(|g| {
        let (x0, y0, x1, y1) = g.bounds();
        (x0 as i32 - reach..=x1 as i32).contains(&x) && (y0 as i32 - reach..=y1 as i32).contains(&y)
    })
}

/// 월드를 가로지르는 길 한가운데에서 가로나 세로로 reach칸 안인가
fn by_road(x: i32, y: i32, reach: i32) -> bool {
    (x - START.0).abs() <= reach || (y - START.1).abs() <= reach
}

/// 마을 안의 길인가. 마을마다 한가운데를 지나는 가로세로 길이 마을 끝까지 나 있고, 한가운데는 광장으로 넓어진다.
fn street(x: i32, y: i32) -> bool {
    VILLAGES.iter().any(|&(cx, cy)| {
        let (dx, dy) = ((x - cx).abs(), (y - cy).abs());
        dx.max(dy) <= PLAZA || dx.max(dy) <= VILLAGE && dx.min(dy) <= 1
    })
}

/// kind가 맵에 놓이는 모양: 그림이 덮는 칸 수(가로, 세로)와 그 밑에 깔린 바닥, 걸음을 막는지.
/// 이 표가 원본이다. 맵 파일에 실어 클라이언트도 이것을 읽는다. 종류를 더하면 여기에 적어야 빌드된다.
fn spec(kind: TileKind) -> TileSpec {
    let (width, height, ground) = match kind {
        Grass | Flower | Tuft | Bush | Rock | Flag => (1, 1, Grass),
        Barrel => (1, 2, Grass),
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
        blocked_cells: match kind {
            Gate => 0b000_101,
            Water | Tree | BigTree | House | Shop | Barrel | Rock | Flag | Statue | Stall => {
                (1 << (width * height)) - 1
            }
            Grass | Road | Flower | Tuft | Bush => 0,
        },
    }
}

/// 막힌 칸들. (x, y) 칸이 y × SIZE + x번째다.
/// 맵을 만드는 데 debug 빌드로 1초쯤 들어, node가 시작할 때 한 번 펼친다. 클라이언트는 받은 맵에서 같은 것을 펼친다(MapView).
pub static BLOCKED: LazyLock<Vec<bool>> = LazyLock::new(|| blocked_cells(&generate()));

fn blocked_cells(map: &MapContent) -> Vec<bool> {
    let mut blocked = vec![false; map.tiles.len()];
    for (i, &kind) in map.tiles.iter().enumerate() {
        let spec = &map.kinds[kind as usize];
        let mut cells = spec.blocked_cells;
        while cells != 0 {
            let cell = cells.trailing_zeros();
            blocked[i + (cell / spec.width * map.width + cell % spec.width) as usize] = true;
            cells &= cells - 1;
        }
    }
    blocked
}

/// (x, y)가 막힌 칸 안인가. 월드 끝(WORLD_MAX)은 마지막 칸으로 본다.
pub(crate) fn blocked(x: f32, y: f32) -> bool {
    let cell = |v: f32| (v as i32).min(SIZE - 1);
    BLOCKED[(cell(y) * SIZE + cell(x)) as usize]
}

/// 몸 때문에 막힌 봇은 기다리고, 지형이 다음 걸음을 막을 때만 돌아간다.
pub fn terrain_blocks_player_step(x: f32, y: f32, direction: crate::proto::Direction) -> bool {
    let (dx, dy) = crate::movement::toward(direction);
    let stride = SPEED * SIM_TICK.as_secs_f32();
    blocked(x + dx * stride, y + dy * stride)
}

struct Map<'a> {
    grounds: &'a [HuntingGround],
    tiles: Vec<u8>,     // (x, y) 칸의 타일 종류가 y × SIZE + x번째다.
    covered: Vec<bool>, // 놓인 것의 그림이 덮은 칸. 그 위에는 다른 것을 놓지 않는다.
}

impl Map<'_> {
    /// 바닥을 깐다. 길은 3칸 폭이다. 물은 길과 마을과 사냥터에서 떨어진 곳에 고인다.
    fn ground(&mut self) {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let kind = if by_road(x, y, 1) || street(x, y) {
                    Road
                } else if !by_road(x, y, 4)
                    && !in_village(x, y, VILLAGE)
                    && !in_hunting_ground(self.grounds, x, y, 0)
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
        self.place(Statue, cx - 1, cy + 3);
        for (dx, dy) in [(-7, -7), (7, -7), (-7, 7), (7, 7)] {
            self.place(Flag, cx + dx, cy + dy);
        }
        self.place(Gate, cx - 1, cy + VILLAGE - 1);
        self.place(Gate, cx - 1, cy - VILLAGE);
        // 가로 길 북쪽에 길을 보고 늘어선 집과 가게, 그 사이의 통
        for dx in [-23, -18, 14, 19] {
            self.place(House, cx + dx, cy + 3);
        }
        self.place(Shop, cx - 13, cy + 3);
        self.place(Shop, cx + 9, cy + 3);
        for dx in [-14, -10, 12, 13] {
            self.place(Barrel, cx + dx, cy + 3);
        }
        // 가로 길 남쪽과 세로 길 양쪽의 집
        for dx in [-21, -15, 10, 16] {
            self.place(House, cx + dx, cy - 5);
        }
        for dy in [10, 15, 20, -12, -18] {
            self.place(House, cx + 3, cy + dy);
        }
        for dy in [12, 18, -11, -16, -21] {
            self.place(House, cx - 6, cy + dy);
        }
        // 광장 북동쪽의 장터
        self.place(Stall, cx + 8, cy + 8);
        self.place(Stall, cx + 13, cy + 8);
        self.place(Stall, cx + 10, cy + 12);
        for (dx, dy) in [(11, 8), (12, 8), (16, 8), (13, 12), (9, 12)] {
            self.place(Barrel, cx + dx, cy + dy);
        }
    }

    /// 남은 풀밭에 나무와 풀꽃을 놓는다. 숲에는 나무가 촘촘히 서고, 16칸 구획 넷 가운데 하나는 꽃밭이다.
    /// 놓을 수 없는 자리는 건너뛴다.
    fn nature(&mut self) {
        for y in 0..SIZE {
            for x in 0..SIZE {
                let h = hash(x, y);
                // 사냥터에는 나무를 두지 않는다. 몬스터가 사냥터 어디서든 되살아나 걷는다.
                let open = !by_road(x, y, 4) && !in_hunting_ground(self.grounds, x, y, 2);
                let wild = open && !in_village(x, y, VILLAGE);
                let wood = wild && 0.75 * noise(x, y, 48, 3) + 0.25 * noise(x, y, 12, 4) > 0.58;
                let kind = if wood && y % 2 == 0 && (x + y / 2) % 2 == 0 && !h.is_multiple_of(7) {
                    Tree
                } else if wild && h % 2500 == 3 {
                    BigTree
                } else if open && h % 300 == 4 {
                    Tree
                } else if hash(x >> 4, y >> 4).is_multiple_of(4) && h % 5 == 1 {
                    Flower
                } else if h % 23 == 2 {
                    Tuft
                } else if h % 97 == 5 {
                    Bush
                } else if h % 211 == 6 && !in_hunting_ground(self.grounds, x, y, 0) {
                    Rock
                } else {
                    continue;
                };
                self.put(kind, x, y);
            }
        }
    }

    /// 마을의 것을 놓는다. 마을의 자리는 사람이 적은 것이라, 놓을 수 없으면 조용히 빠지지 않고 생성이 실패한다.
    fn place(&mut self, kind: TileKind, x: i32, y: i32) {
        assert!(self.put(kind, x, y), "{kind:?}을 ({x}, {y})에 놓을 수 없다");
    }

    /// kind를 (x, y)에 놓고 놓았는지 돌려준다. 그림은 그 칸에서 오른쪽과 위로 뻗는다.
    /// 그림이 덮을 칸이 모두 월드 안이고, 덮이지 않았고, 바닥이 kind 밑에 깔리는 바닥일 때만 놓는다.
    fn put(&mut self, kind: TileKind, x: i32, y: i32) -> bool {
        let TileSpec {
            width,
            height,
            ground,
            ..
        } = spec(kind);
        let (w, h) = (width as i32, height as i32);
        if x < 0 || y < 0 || x + w > SIZE || y + h > SIZE {
            return false;
        }
        let cells =
            || (y..y + h).flat_map(move |cy| (x..x + w).map(move |cx| (cy * SIZE + cx) as usize));
        if cells().any(|i| self.covered[i] || self.tiles[i] != ground as u8) {
            return false;
        }
        for i in cells() {
            self.covered[i] = true;
        }
        self.tiles[(y * SIZE + x) as usize] = kind as u8;
        true
    }
}

/// 칸마다 정해진 난수. 같은 칸은 늘 같은 값이다.
pub(crate) fn hash(x: i32, y: i32) -> u32 {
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

/// 맵을 만드는 데 debug 빌드로 1초쯤 들어, 테스트들이 한 번 만든 것을 나눠 본다.
#[cfg(test)]
pub(crate) static MAP: LazyLock<MapContent> = LazyLock::new(generate);

#[cfg(test)]
mod tests {
    use super::*;
    use prost::Message;
    use std::collections::BTreeMap;
    use x2::net::MAX_LARGE_LEN;
    use x2::proto::packet::Body;
    use x2::proto::{Map, Packet};

    #[test]
    fn earlier_spawn_file_decodes_npc_and_monster_states() {
        // oneof 전 config/spawns.bin의 첫 NPC와 첫 몬스터 레코드.
        let bytes: &[u8] = &[
            0xa, 0x27, 0x15, 0x0, 0x0, 0xf6, 0x43, 0x1d, 0x0, 0x80, 0xf7, 0x43, 0x22, 0x12, 0x12,
            0x10, 0xd, 0x0, 0x0, 0xf6, 0x43, 0x15, 0x0, 0x80, 0xf7, 0x43, 0x20, 0x9d, 0xf3, 0x87,
            0x93, 0x1, 0x32, 0x7, 0xec, 0xa3, 0xbc, 0xeb, 0xaf, 0xbc, 0x31, 0xa, 0x10, 0x15, 0x0,
            0x0, 0xeb, 0x43, 0x1d, 0x0, 0x0, 0xb9, 0x43, 0x22, 0x4, 0x1a, 0x2, 0x18, 0x1,
        ];
        let old = Spawns::decode(bytes).unwrap();
        let states: Vec<_> = old
            .spawns
            .into_iter()
            .map(|s| Player::decode(s.content).unwrap())
            .collect();
        assert_eq!(
            states,
            [
                Player {
                    kind: Some(Kind::Npc(Npc {
                        home_x: 492.,
                        home_y: 495.,
                        ticks: 0,
                        seed: 308410781,
                        patrol: None,
                    })),
                    ..Default::default()
                },
                Player {
                    kind: Some(Kind::Monster(Monster {
                        seed: 1,
                        ..Default::default()
                    })),
                    ..Default::default()
                }
            ]
        );
    }

    #[test]
    fn adding_a_ground_updates_map_and_spawns_by_id() {
        let added = ground(72, (140., 170., 180., 190.), MonsterSpecies::Melee, 3, 2);
        let mut grounds = GROUNDS.to_vec();
        grounds.insert(0, added);
        let received =
            MapContent::decode(generate_with(&grounds).encode_to_vec().as_slice()).unwrap();
        assert_eq!(received.grounds.iter().find(|g| g.id == 72), Some(&added));
        let blocked = blocked_cells(&received);
        for y in added.y0 as usize..=added.y1 as usize {
            for x in added.x0 as usize..=added.x1 as usize {
                assert!(!blocked[y * received.width as usize + x]);
            }
        }
        let residents: Vec<_> = spawns_for(&grounds)
            .spawns
            .into_iter()
            .filter_map(|s| {
                let p = Player::decode(s.content).unwrap();
                match p.kind {
                    Some(Kind::Monster(m)) if m.ground == added.id => {
                        Some((s.x, s.y, p.sprite, m.species))
                    }
                    _ => None,
                }
            })
            .collect();
        assert_eq!(residents.len(), 2);
        for (x, y, sprite, species) in residents {
            assert!((added.x0..=added.x1).contains(&x) && (added.y0..=added.y1).contains(&y));
            assert_eq!((sprite, species), (added.sprite, added.species));
        }
    }

    fn at(x: i32, y: i32) -> u8 {
        MAP.tiles[(y * SIZE + x) as usize]
    }

    fn kind_spec(kind: u8) -> TileSpec {
        *MAP.kinds.iter().find(|s| s.kind == kind as i32).unwrap()
    }

    /// 마을 한가운데에서 VILLAGE칸 안의 칸들
    fn village_cells(cx: i32, cy: i32) -> impl Iterator<Item = (i32, i32)> {
        (cy - VILLAGE..=cy + VILLAGE)
            .flat_map(move |y| (cx - VILLAGE..=cx + VILLAGE).map(move |x| (x, y)))
    }

    #[test]
    fn size_matches_the_tiles_and_the_world_and_the_map_fits_one_large_message() {
        assert_eq!((MAP.width * MAP.height) as usize, MAP.tiles.len());
        assert_eq!(
            (MAP.width, MAP.height),
            (WORLD_MAX as u32, WORLD_MAX as u32)
        );
        let packet = Packet {
            body: Some(Body::Map(Map {
                content: MAP.encode_to_vec().into(),
            })),
        };
        assert!(packet.encoded_len() <= MAX_LARGE_LEN);
    }

    #[test]
    fn every_tile_kind_has_one_spec() {
        let mut kinds: Vec<i32> = MAP.kinds.iter().map(|s| s.kind).collect();
        kinds.sort();
        let all: Vec<i32> = (0..)
            .take_while(|&i| TileKind::try_from(i).is_ok())
            .collect();
        assert_eq!(kinds, all);
    }

    #[test]
    fn start_is_a_road_tile_inside_the_map() {
        let (x, y) = (MAP.start_x, MAP.start_y);
        assert!(x < MAP.width && y < MAP.height, "({x}, {y})가 맵 밖이다");
        assert_eq!(MAP.tiles[(y * MAP.width + x) as usize], Road as u8);
    }

    #[test]
    fn hunting_grounds_are_outside_villages() {
        for (x0, y0, x1, y1) in GROUNDS.iter().map(HuntingGround::bounds) {
            for (cx, cy) in VILLAGES {
                let (vx0, vy0) = ((cx - VILLAGE) as f32, (cy - VILLAGE) as f32);
                let (vx1, vy1) = ((cx + VILLAGE) as f32, (cy + VILLAGE) as f32);
                assert!(
                    x1 < vx0 || vx1 < x0 || y1 < vy0 || vy1 < y0,
                    "사냥터 ({x0}, {y0})-({x1}, {y1})가 ({cx}, {cy})의 마을과 겹친다"
                );
            }
        }
    }

    #[test]
    fn villages_have_no_water() {
        for (cx, cy) in VILLAGES {
            for (x, y) in village_cells(cx, cy) {
                assert_ne!(at(x, y), Water as u8, "({x}, {y})");
            }
        }
    }

    /// 놓인 것의 그림이 덮는 칸 가운데 그것이 적힌 칸 말고는 모두 그 밑에 깔리는 바닥이고, 두 그림이 한 칸을 덮지 않는다.
    #[test]
    fn things_cover_only_their_ground_and_never_overlap() {
        let mut covered = vec![false; MAP.tiles.len()];
        for y in 0..SIZE {
            for x in 0..SIZE {
                let spec = kind_spec(at(x, y));
                if spec.ground == spec.kind {
                    continue;
                }
                let (w, h) = (spec.width as i32, spec.height as i32);
                assert!(
                    x + w <= SIZE && y + h <= SIZE,
                    "({x}, {y})의 그림이 월드 밖으로 나간다"
                );
                for cy in y..y + h {
                    for cx in x..x + w {
                        let i = (cy * SIZE + cx) as usize;
                        assert!(!covered[i], "({cx}, {cy})를 두 그림이 덮는다");
                        covered[i] = true;
                        if (cx, cy) != (x, y) {
                            assert_eq!(
                                at(cx, cy) as i32,
                                spec.ground,
                                "({x}, {y})의 그림이 덮는 ({cx}, {cy})"
                            );
                        }
                    }
                }
            }
        }
    }

    /// 자연에 놓이지 않는 종류만 센다. 자연은 마을 안에도 풀꽃과 나무를 놓아 마을마다 다르다.
    #[test]
    fn every_village_has_the_same_things() {
        let village_kinds = [Statue, Flag, Gate, House, Shop, Barrel, Stall].map(|k| k as u8);
        let counts = |(cx, cy)| {
            let mut counts = BTreeMap::new();
            for (x, y) in village_cells(cx, cy) {
                if village_kinds.contains(&at(x, y)) {
                    *counts.entry(at(x, y)).or_insert(0) += 1;
                }
            }
            counts
        };
        let first = counts(VILLAGES[0]);
        assert_eq!(first.len(), village_kinds.len());
        for village in VILLAGES {
            assert_eq!(counts(village), first, "{village:?}");
        }
    }

    #[test]
    fn generating_twice_gives_the_same_map() {
        assert!(generate() == *MAP);
    }

    /// 사냥터 안에는 막힌 칸이 없다. 몬스터는 사냥터의 아무 데서나 생기고 되살아난다.
    #[test]
    fn hunting_grounds_have_no_blocked_tile() {
        for (x0, y0, x1, y1) in GROUNDS.iter().map(HuntingGround::bounds) {
            for y in y0 as i32..=y1 as i32 {
                for x in x0 as i32..=x1 as i32 {
                    assert!(!blocked(x as f32, y as f32), "({x}, {y})");
                }
            }
        }
    }

    #[test]
    fn crowd_spawns_have_100_distinct_walkable_residents_per_village() {
        let mut counts = [0; VILLAGES.len()];
        let mut tiles = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        let mut monsters = Vec::new();
        for s in crowd_spawns(&MAP).spawns {
            match Player::decode(s.content.clone()).unwrap().kind.unwrap() {
                Kind::Npc(_) => {
                    let (x, y) = (s.x as i32, s.y as i32);
                    let village = VILLAGES
                        .iter()
                        .position(|&(cx, cy)| {
                            (x - cx).abs() <= VILLAGE && (y - cy).abs() <= VILLAGE
                        })
                        .unwrap();
                    counts[village] += 1;
                    assert!(!blocked(s.x, s.y) && tiles.insert((x, y)));
                    assert!(s.nickname.starts_with("주민") && names.insert(s.nickname));
                }
                Kind::Monster(_) => monsters.push(s),
                _ => panic!("unexpected spawn kind"),
            }
        }
        assert_eq!(counts, [100; VILLAGES.len()]);
        assert!(
            monsters
                .into_iter()
                .eq(spawns().spawns.into_iter().filter(|s| matches!(
                    Player::decode(s.content.clone()).unwrap().kind,
                    Some(Kind::Monster(_))
                )))
        );
    }

    /// spawn 목록의 모든 자리는 막힌 칸이 아니다.
    #[test]
    fn nothing_spawns_on_a_blocked_tile() {
        for s in spawns().spawns {
            assert!(!blocked(s.x, s.y), "({}, {})", s.x, s.y);
        }
    }

    /// 걸음을 막는 그림이 덮는 칸만 막힌다. 꽃과 시작 지점에서는 걸을 수 있다.
    #[test]
    fn only_tiles_covered_by_blocking_pictures_are_blocked() {
        let mut blocking = 0;
        for y in 0..SIZE {
            for x in 0..SIZE {
                let kind = at(x, y);
                if kind == Flower as u8 {
                    assert!(!blocked(x as f32, y as f32), "꽃 ({x}, {y})");
                }
                if kind == Barrel as u8 {
                    assert!(blocked(x as f32, (y + 1) as f32), "통 위 ({x}, {})", y + 1);
                }
                let spec = kind_spec(kind);
                if spec.blocked_cells == 0 {
                    continue;
                }
                for cy in y..y + spec.height as i32 {
                    for cx in x..x + spec.width as i32 {
                        if kind == Gate as u8 && (cy != y || cx == x + 1) {
                            assert!(!blocked(cx as f32, cy as f32), "({cx}, {cy})");
                            continue;
                        }
                        assert!(blocked(cx as f32 + 0.5, cy as f32 + 0.5), "({cx}, {cy})");
                        blocking += 1;
                    }
                }
            }
        }
        assert_eq!(BLOCKED.iter().filter(|&&b| b).count(), blocking);
        assert!(!blocked(START.0 as f32, START.1 as f32));
    }

    #[test]
    fn committed_spawn_lists_are_generated() {
        assert_eq!(
            include_bytes!("../../config/spawns.bin").as_slice(),
            spawns().encode_to_vec()
        );
        assert!(
            include_bytes!("../../config/spawns-crowd.bin").as_slice()
                == crowd_spawns(&MAP).encode_to_vec()
        );
    }

    #[test]
    fn committed_map_file_is_the_generated_map() {
        let file =
            std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../config/map.bin")).unwrap();
        assert!(
            file == MAP.encode_to_vec(),
            "config/map.bin이 생성 코드가 만든 맵과 다르다. cargo run --bin map으로 다시 만든다."
        );
    }
}
