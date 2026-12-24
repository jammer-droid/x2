# 맵에서 걸을 수 있는 자리와 집 문 (2026-12-07)

맵은 이미 집·물·나무·꽃을 구분한다. 없는 것은 **그 종류가 어디까지 걸음을 막는지**다. 권고는 `map.bin`의 종류별 표에 막는 모양을 적고, 권한 node와 클라이언트가 같은 파일을 한 번 펼쳐 쓰는 것이다. 물과 나무에는 칸 단위 판정이면 되지만, 그림대로 집 문을 통과시키려면 한 칸보다 좁은 구멍이 필요하다(`game/src/map.rs:149–173,270–291`, `X2Client.cs:109–129,370–373`, 아래 문 실측).

아래에서 `Scripts/`, `Tests/`, `Tiles/`, `Scenes/`, `Plugins/`는 모두 `client/x2-visualizer/Assets/` 아래다. 코드·파일을 읽어 확인했다. 제안과 비용 추정은 실행 결과가 아니며 Unity·부하 시험은 실행하지 않았다.

## 현재 흐름

1. **생성 → 파일.** `game/src/bin/map.rs::main`(`cargo run --bin map`)은 그림이나 편집기 맵을 변환하지 않는다. `game/src/map.rs::generate`가 풀로 시작해 길·물(`ground`), 아홉 마을의 건물(`village`), 남은 땅의 나무·꽃(`nature`)을 좌표·상수·결정적 난수로 배치한다. `put`은 큰 그림이 차지할 모든 칸을 생성 중 `covered`에 표시하지만 파일에는 **왼쪽 아래 한 칸**에만 종류를 쓰고 나머지는 원래 바닥으로 남긴다. 같은 명령이 `spawns()`에서 별도의 NPC·몬스터 목록도 만든다(`game/src/bin/map.rs:1–16`, `game/src/map.rs:12–66,68–128,149–291,294–318`).
2. **파일 → gw → 클라이언트.** 로컬 gw는 `config/gw.toml:5`의 파일을 한 번 읽어 `Packet.Map.content`에 그대로 넣고, 접속마다 Large 채널로 보낸다. 클라이언트 `X2Client.Update`는 `MapContent`를 풀어 `MapView`를 만들고 시작점에 플레이어 spawn을 요청한다. hub는 맵을 풀지 않고, 별도의 `config/spawns.bin`을 `Spawns`로 읽어 소유 node가 생기면 spawn을 넘긴다(`src/bin/gw.rs:116–125,163–173`, `Scripts/X2Client.cs:428–448,476–479`, `src/bin/hub/main.rs:414–428`, `docs/specs/game/map.md`, `docs/specs/world/entity-lifecycle.md`).
3. **종류 → 화면.** `MapView.Kind`는 그 칸의 원본 바이트, `Ground`는 그 종류 밑의 바닥, `Visible`은 큰 그림이 덮는 칸까지 펼친 **전체 맵 표시용** 종류 배열이다. `X2Client.Fill`은 `Ground`와 `Decor` 두 렌더링 층을 만들지만, 파일에 두 타일 배열이 있는 것이 아니다. `FillAround`로 아직 그리지 않은 곳도 `MapContent`에는 있다(`Scripts/MapView.cs:111–118,151–165`, `Scripts/X2Client.cs:216–224,736–784`).
4. **입력 → 권한 node의 위치.** `game/src/main.rs::main`은 데이터 없는 `Visualizer`를 `node::run`에 넘긴다. node 설정에는 맵이 없다. `world::run`이 맡은 entity에 그 tick의 `Game::input`을 적용하고, 없으면 직전 방향을 유지한다. `Visualizer::input`은 방향을 적고, `Visualizer::step`의 **마지막 두 대입**이 `이전 위치 + 방향 × 속도 × dt`를 월드(몬스터는 사냥터) 양 끝으로만 제한한다. 바닥이나 건물은 읽지 않는다. `world::run`은 이 결과를 `Update`에 싣는다(`game/src/main.rs:3–5`, `src/node.rs:21–28,40–49,73–76`, `src/world.rs:325–330,349–386`, `game/src/visualizer.rs:48–52,78–87,183–190,223–230,266–275`; [시뮬레이션](../specs/world/simulation.md), [이동 입력](../specs/world/input.md)).
5. **같은 입력 → 클라이언트 예측 → 조정.** `X2Client.RunLogicTicks` → `Prediction.Run/LogicTick` → `MapView.Step`도 네 방향과 월드 끝만 본다. 시작·재시작은 `Walk`가 `Step`을 반복한다. 내 `EntityState`가 오면 `Prediction.Receive/Reconcile`이 같은 tick의 서버 위치와 비교하고, 걷는 중 오차 ≥ 0.5칸(양쪽 모두 멈췄으면 0이 아닌 오차)이면 서버 위치부터 후속 입력을 같은 `Step`으로 다시 걷는다. 다른 entity는 예측하지 않고 받은 위치 사이를 잇는다. **Unity 충돌체만 달거나 node만 막아서는 두 걸음이 같아지지 않는다**(`Scripts/X2Client.cs:598–628,655–664,675–695`, `Scripts/MapView.cs:69–96`, `Scripts/Prediction.cs:64–75,91–154`, `Scripts/EntityView.cs:24–49`; [이동 입력](../specs/world/input.md)).

### `map.bin`에 있는 것과 그림에만 있는 것

`config/map.bin`을 proto 정의에 따라 읽은 값이다. 파일 자체는 헤더나 바깥 `Packet` 없이 직렬화한 proto3 `x2.visualizer.MapContent` 하나다. 태그 1은 `repeated TileSpec` 16개(내부 태그 1=kind, 2=width, 3=height, 4=ground), 2는 `bytes tiles` 1,000,000바이트다. `(x,y)`는 `tiles[y × width + x]`의 **1바이트 `TileKind` 번호**다. 태그 3–6은 `uint32` 너비·높이·시작 x·y = `1000, 1000, 495, 495`, 7–8은 `float` 속도·tick초 = `5, 0.05`, 9–10은 `uint32` 공격 tick 수·최대 HP = `8, 30`. 총 **1,000,164바이트**다. 종류 번호 0–15는 순서대로 `Grass, Road, Water, Flower, Tuft, Bush, Rock, Tree, BigTree, House, Shop, Stall, Barrel, Flag, Statue, Gate`다. 시트 번호·그림 변형·문·충돌층은 필드가 아니다(`config/map.bin`의 `MapContent`, `tools/protogen/proto/visualizer.proto:70–117`, `game/src/proto/x2.visualizer.rs:110–153,195–213`, `game/src/map.rs:40–66`).

다음은 실제 시트의 **(왼쪽부터 열, 위부터 행), 0 기준**이다. `X2Client.Cell`은 16px 격자로 자르고, 여러 그림이면 `Fill`이 `Hash(x,y) % 그림 수`로 고른다. 시트 연결은 `Scenes/SampleScene.unity:466–472` ↔ 각 `Tiles/*.png.meta:2`다(`Scripts/X2Client.cs:370–396,400–415,748–762`, 종류별 크기 `game/src/map.rs:149–168`).

| 대상 | 맵의 번호·그림 크기(칸) | 시트·시작 칸 |
|---|---|---|
| 집 | `House` 9 · 4×3 | `TilesetHouse.png` (0,0), (4,0), (8,0), (12,0). 모두 남향. 별도 `Shop` 10 · 3×3은 (16,0)이다(`Scripts/X2Client.cs:121–125`, `game/src/map.rs:197–217`). |
| 집 문 | 번호 없음 | 위 집 그림의 **아랫줄 두 번째 칸**에 그려져 있다. `Gate` 15는 이 문이 아니라 마을 세로 길 양끝의 독립된 3×2 구조물, `TilesetHouse.png` (0,5)다(`Tiles/TilesetHouse.png` 맨 윗줄의 집 네 장, `game/src/map.rs:197–206`, `Scripts/X2Client.cs:123–129`). |
| 물 | `Water` 2 · 1×1 | `TilesetWater.png` (0,6) + `MapView.Edge(Neighbors)`의 열·행. 물이 둘러싼 칸 일부는 `WaterRipples.png` (0…3,0). 물인지는 가장자리 그림과 무관하다(`Scripts/X2Client.cs:220–224,382–397,765–776`, `Scripts/MapView.cs:11–25,120–141`). |
| 나무 | `Tree` 7 · 2×2 / `BigTree` 8 · 3×3 | `TilesetNature.png`의 (0,0), (2,0), (6,0), (16,0) / (3,18), (0,18), (9,18)(`Scripts/X2Client.cs:121–122`). |
| 꽃 | `Flower` 3 · 1×1 | `Plant.png` (0…3,0) 애니메이션 또는 `TilesetNature.png` (0,11), (1,11), (3,11). 모두 같은 종류다(`Scripts/X2Client.cs:115–117,382–386,400–414`). |

**문 실측.** 4×3칸 집 한 장은 64×48px다. 각 장의 왼쪽 위를 `(0,0)`으로 잡고 `Tiles/TilesetHouse.png`의 `y=40`을 읽으면 어두운 문 안쪽(RGBA `20,27,27,255`)은 첫째·셋째·넷째 장의 `x=17…30`, 둘째 장의 `16…29`다. 둘 다 **14px = 0.875칸**이고 `y=34`의 같은 색은 10px다. 투명한 통로나 게임 규칙이 아니라 아치를 그린 불투명 픽셀이다. 따라서 문 칸 `[16,32)` 전체를 열면 문설주도 통과하고, 모두 막으면 문도 못 지난다. 네 그림에 공통인 폭만 쓰거나, 그림별 1px 차이까지 맞출 수 있다(`Tiles/TilesetHouse.png`의 위 네 자르기, `Scripts/X2Client.cs:121–124,370–373`; `Tiles/TilesetHouse.png.meta:117–141`의 별도 물리 모양은 비어 있다).

**entity의 크기.** 한 칸은 서버 좌표 1, 화면 원본 16×16px다(`GLOSSARY.md:41–47`, `Scripts/X2Client.cs:329–334,370–373`, `Tiles/TilesetHouse.png.meta:49–54`). 플레이어·NPC의 걷는 프레임과 몬스터 한 장은 `Cell(...,1,1)` 크기로, 중심을 `(x,y)`에 그린다. 서버 `Entity`에는 위치 두 실수뿐이고 폭·반경·발 위치는 없으며 클라이언트 레이어도 `Tilemap`/`TilemapRenderer`뿐이다(`src/world.rs:54–86`, `Scripts/X2Client.cs:209–218,329–343,605–606,675–699`). **그림 한 장의 폭 1을 충돌 몸체로 채택하면 0.875칸 문에 들어가지 못한다.** 그림과 분리한 점이나 더 좁은 발 판정이 필요하다(위 실측에 따른 판단).

## 요구별 빈자리와 영향

| 요구 | 지금 빠진 것 / 잘못 붙이면 생기는 일 |
|---|---|
| 물·나무는 막고 꽃은 통과 | 물은 종류 한 번으로 구분할 수 있다. 그러나 나무의 오른쪽·위 칸은 바이트가 `Grass`다. 원본 한 칸만 보면 나무 안으로 들어가고, 반대로 장식 전체를 막으면 꽃에서 멈춘다. **생성기의 `covered`는 배치 중 겹침 금지이지 보행 표가 아니다.** 물 전체, `Tree`·`BigTree`의 정한 범위, 통과하는 `Flower`를 따로 정해야 한다(`game/src/map.rs:149–173,267–291`, `things_cover_only_their_ground_and_never_overlap`). |
| 집은 막고 문만 통과 | 현재 `House`는 그림 범위 하나뿐이다. 문 좌우·뒤·옆에서의 접근, 문턱을 넘은 다음 어디서 멈추는지, 내부 공간은 정의되지 않았다. 문 한 칸을 통째로 비우는 근사와 그림에 맞춘 판정은 다른 요구다(`tools/protogen/proto/visualizer.proto:70–117`, 위 문 실측). |
| 고정 spawn과 되살아나기 | `config/spawns.bin`은 1,563바이트, `Spawns.spawns[]`에 NPC 27·몬스터 30이다. **점 위치를 `floor`로 칸에 넣고 나무 그림 전체를 막는다고 가정**해 두 파일을 대조했다. 몬스터 **14/30**이 물 3·나무 11 위다. 예: `(470,370)`은 물, `(528,382)`는 원본이 풀이지만 나무가 덮는다. NPC는 길 18·조각상 아래 9여서 조각상도 막는다면 별도 조정이 필요하다. 플레이어 시작 `(495,495)`는 길이다. 현재 `spawns()`는 맵을 보지 않고 좌표를 고르며, `Visualizer::step`은 죽은 몬스터를 사냥터 난수 좌표에, 플레이어를 시작점에 놓고 바로 반환한다. **권고:** 생성 때와 되살아날 때 모두 같은 판정으로 유효한 위치만 선택한다(`config/{map,spawns}.bin`의 `MapContent`·`Spawns`, `tools/protogen/proto/x2.proto:69–82`, `game/src/map.rs:68–128,372–378`, `game/src/visualizer.rs:128–152`). |
| NPC·몬스터 이동 | 배회·귀가·추격이 각각 방향을 정해도 마지막 이동은 같은 `step`에 모인다. 플레이어/NPC/몬스터의 한 tick 거리는 각각 0.25/0.10/0.075칸이다. 같은 곳에서 막으면 모두 벽을 넘지 않지만, 목표를 향하는 방향만 되풀이하면 벽 앞에 계속 선다. 충돌과 길 찾기는 별개다. **권고:** 먼저 충돌만 공통 적용하고 배회는 막혔을 때 다른 방향을 고른다. 벽 너머 추격까지 필요할 때 별도로 경로를 구한다(`game/src/visualizer.rs:13–40,163–230`, `src/lib.rs:14–15`). |
| 패널 대량 spawn·부하 | `SpawnNpcs`는 반경 40에서 `MapView.Scatter`의 황금각 분포를 월드 안으로 접을 뿐, 지형을 읽지 않는다. hub가 요청 위치로 구역·id를 먼저 정하고 `Game::spawn(x,y,…)`은 **위치를 반환하거나 거절하지 못한다**. UI 필터만으로는 다른 클라이언트 요청을 막지 못한다. **권고:** 패널은 같은 반경의 통과할 서로 다른 후보로 N개를 채우고 부족하면 실제 수를 표시한다. 권한 쪽에도 같은 구역 안에서 유효 위치를 확정하거나 거절할 경로를 정한다. 수를 조용히 줄이거나 경계 반대편에 몰아 놓으면 분할 전후의 부하 자체가 바뀐다. CLI `batch_check`도 지형과 무관하게 두 줄에 spawn하고 `Spawned` 수를 기다리므로 거절 정책과 함께 다룬다(`Scripts/X2Client.cs:73–74,282–295,315–325`, `Scripts/MapView.cs:98–111`, `Tests/MapViewTests.cs:229–245`, `src/bin/hub/entities.rs:110–143`, `src/world.rs:41–46,271`, `examples/batch_check.rs:130–139,153–157`). |
| 구역 경계·halo·이양 | 구역은 반열린 사각형(월드 최댓값은 포함)이며 받은 ghost를 움직이지 않는다. 충돌이 결정한 **최종** 위치로만 원래 구역을 벗어났는지 보고 `Update`를 Ordered로 보낸다. 이양은 옛 node가 T−1, 새 node가 T부터 움직인다. **권고:** 모든 node가 join 전에 같은 전체 정적 맵을 읽게 한다. 그러면 경계 너머에 시작점이 있는 나무·집도 같은 결과이고, 벽 때문에 넘지 않은 걸음은 권한을 바꾸지 않는다. 맵은 entity나 ghost가 아니므로 `View.near`, halo 확대, 이양 메시지가 필요 없다. `x/y=1000`은 유효 위치지만 칸 번호 1000은 없으므로 끝에서 마지막 칸을 읽는 규칙을 양쪽에 명시한다(`src/world.rs:21–36,87–109,325–330,369–385`, `config/hub.toml:6–21`, [구역 이양](../specs/world/zone-handoff.md), [구역 배치](../specs/world/zones.md), [관심 범위](../specs/world/interest.md)). |

## 선택지와 권고

비교 기준은 **접속 때 단 한 번 보내는 크기**와 **움직이는 entity 한 개·한 tick의 조회**다. 현재 1,000,164바이트 파일을 감싼 `Packet{Map{content}}`는 필드 태그와 길이를 더해 1,000,173바이트(계산값), 1MiB까지 **48,403바이트** 남는다. 상한은 파일이 아니라 패킷에 걸리며 클라이언트 수신 버퍼도 1MiB다(`tools/protogen/proto/x2.proto:132–136,192`, `src/net.rs:15`, `game/src/map.rs:346–360`, `Scripts/X2Client.cs:165–166`). 아래 비용은 자료구조에 따른 추정이다.

| 자료의 원본 | 생성·전송 | 이동 한 번의 비용과 한계 |
|---|---|---|
| **A. 종류별 모양 표 — 권고** | 기존 `TileSpec`에 통과/전부 막힘/로컬 사각형 목록을 더한다. `spec(kind)`가 원본이므로 별도 월드 크기 층을 보내지 않는다. 물·나무는 나눌 필요 없는 칸으로, 집은 막힌 몸통과 문 양쪽으로, 꽃은 빈 모양으로 정한다(`game/src/map.rs:149–168,267–291`; [맵](../specs/game/map.md)). | 시작 때 원본 배열과 그림 범위를 한 번 펴 칸마다 통과/차단/부분 모양 및 로컬 위치를 찾는 인덱스를 만든다(겹치지 않으므로 맵 면적에 비례). 보통 칸은 인덱스 1회, 문 칸만 몇 개의 경계 비교. 펼치지 않으면 후보 칸의 왼쪽·아래에서 원점들을 다시 찾아야 한다. 종류가 같고 모양만 다른 개별 배치는 별도 표현이 필요하다(`game/src/map.rs:149–173,270–291`, `Scripts/MapView.cs::Visible`). |
| **B. 별도 충돌층** | `generate`가 각 칸을 직접 굽는다. 장소별 예외는 쉽지만 1비트/칸조차 **125,000바이트**여서 현 패킷에 안 들어간다. 1바이트/칸은 1MB 추가다. 압축·희소 예외의 실제 인코딩이 상한을 지키는지 확인하거나 전송 계약을 바꿔야 한다(`MapContent.tiles`, `src/net.rs:15`, `game/src/map.rs:346–360`). | 풀어 둔 비트맵은 칸마다 비트 조회 1회. 보통 문 칸 전체를 열 수밖에 없어 정확한 문에는 별도 부분 모양/더 촘촘한 격자가 든다. |
| **C. 외부에서 모양 저작** | 그림별 사각형/다각형을 저작하면 비대칭 나무나 서로 다른 문 위치를 그대로 잡을 수 있다. 현재 집 시트에는 집별 물리 모양이 없고, 생성기도 시트를 읽지 않는다. 별도 모양을 읽어 게임 맵에 결합하고 동일한 변형 선택을 보장해야 한다. Unity에만 collider를 두는 방식은 권한 node에서 쓸 수 없다(`Tiles/TilesetHouse.png.meta:117–141`, `game/src/bin/map.rs:9–16`, `Scripts/X2Client.cs:370–379,748–762`). | 칸별 후보 인덱스가 있으면 인접 모양 수와 각 모양의 변 수만큼 검사한다. 모든 배치 모양을 매번 순회하면 배치 수에 비례한다. 사각형으로 구워 두면 A와 같은 조회 비용이고, 차이는 저작·변환 비용이다. |

**걸음 규칙은 어디에 둘까.** A를 택해 `Visualizer`가 파일에서 만든 불변 인덱스를 소유하고 `step`의 좌표 확정 직전에 조회한다. `View`나 hub가 지형을 해석하지 않는다([계층과 메시지](../specs/architecture.md), `src/world.rs:41–62`, `game/src/visualizer.rs:48–52,223–230`). Unity는 같은 `MapContent`를 읽는 `MapView.Step`에 같은 규칙을 두면 평상시·재시작·조정 재생에 모두 적용된다. 네 방향이므로 출발점부터 후보점까지 **처음 만나는 막힌 경계**에서 멈추게 하면 한 걸음보다 얇은 벽도 건너뛰지 않는다. 정지 입력은 조회가 필요 없다. 점 판정과 현재 최대 0.25칸 보폭이면 한 축으로 두 칸 이내, 총비용은 움직이는 entity 수에 비례한다. 몸체를 쓰면 걸음 동안 몸체가 덮는 칸 수만큼 조회한다(`Scripts/MapView.cs:69–96`, `Scripts/Prediction.cs::Reconcile`, `game/src/visualizer.rs:13–36,223–230`).

**공유되는 것은 현재 맵이지 실행 코드가 아니다.** `Plugins/libx2.dylib`는 `src/ffi.rs`의 접속·시계·송수신·종료를 내보내고 `X2Client`도 그 다섯 함수만 가져온다. 루트 `x2`가 게임에 의존하는 것이 아니라 `x2-game`이 `x2`에 의존한다(`src/ffi.rs:1–3,99–100,152–158,178–179,205–206,231–232`, `Scripts/X2Client.cs:47–51`, `game/Cargo.toml:10–12`). **권고:** 이 정도의 조회는 C#에 같은 경계식으로 옮기고 동일한 작은 맵·입력열·기대 좌표를 Rust/C#에서 각각 확인한다. 한 구현으로 공유하면 불일치 위험은 줄지만, 게임 쪽 공통 모듈/플러그인 경계, 맵 인덱스의 초기화·해제, 이동·재생 시 native 호출과 바이너리 배포가 새로 든다. 맵을 매 걸음 FFI로 복사할 이유는 없다(`src/ffi.rs:46–54,227–241`, `Scripts/Prediction.cs:91–154`; [이동 입력](../specs/world/input.md)).

**판정·부하를 확인할 자리.** 기존 테스트는 그림이 덮은 칸, 월드 끝, 빈 맵에서의 재시작·조정은 보지만 문을 걷지 않는다. `TestMap.Create`에는 타일 바이트도 없다. 같은 예제로 물/꽃 경계, 나무의 원점 아닌 칸, 문 중앙·양 문설주에서 네 방향 접근, 얇은 벽, 월드 최댓값, 이양 직전 막힌 걸음과 조정 재생을 대조하는 것이 좋다(`game/src/map.rs:342–360,395–426`, `Tests/MapViewTests.cs:160–175,200–227`, `Tests/TestMap.cs:5–7`, `Tests/PredictionTests.cs:16–46`). 운영 배포는 이미 호스트에 맵을 설치하지만, 부하 환경에서는 gw에만 `/map.bin`이 마운트되어 있다. 기본 node와 분할로 띄울 node 모두 같은 파일을 받아야 한다(`deploy/ship.sh:30–37`, `loadtest/compose.yaml:3–13,20–61`, `loadtest/config/gw.toml:5`). **50ms 안에 든다는 실측값은 없다.** 같은 구역별 entity 수·이동 비율·위치 분포에서 패널 부하를 주고, 분할 전후 node별 `sim_tick_duration_seconds` p99를 50ms와 비교하자. spawn 실패나 벽 앞 정지로 움직이는 수가 줄었다면 개선으로 세지 않는다(`src/lib.rs:14–15`, `src/world.rs:394–399`, `monitoring/grafana/dashboards/x2-local.json:68–89`).

## 사용자가 정할 것

- **문턱을 넘으면 어디까지 가는가?** 권고는 남쪽에서만 들어가는 얕은 문간, 옆·뒤·집 나머지는 차단이다. 집 안을 걸어야 한다면 내부에서 걸을 면적과 출구까지 정해야 한다. 지금은 집 한 장뿐이다(`game/src/map.rs:149–168,197–217`, `Tiles/TilesetHouse.png`의 `House` 네 장).
- **무엇을 기준으로 문에 들어가는가?** 우선 서버 `(x,y)` 점과 네 그림에 공통인 문 폭을 권한다. 캐릭터 발 전체가 들어가야 한다면 발의 폭·중심 오프셋·문설주에 정확히 닿았을 때 허용 여부를 정한다. 16px 몸체를 그대로 쓰는 선택은 14px 문과 양립하지 않는다(`Scripts/X2Client.cs:329–334,370–373,675–699`, 위 문 실측).
- **나무와 집 이외의 구조물도 막는가?** 첫 범위는 두 종류 나무의 그림 범위 전체·물·집만 차단, 꽃은 통과로 권한다. 나무줄기만 막을지, `Shop`, `Stall`, `Gate`, `Statue`, 바위·덤불에 같은 규칙을 줄지는 별도 결정이다. 조각상을 막으면 현재 NPC 9자리도 옮겨야 한다(`game/src/map.rs:68–89,149–168,197–231`, 두 바이너리 대조 결과).
- **부하의 수와 분포 중 무엇을 보존하는가?** 권고는 요청 반경과 구역 분포를 우선하고, 유효 후보로 수를 채울 수 없으면 부족분을 명시하는 것이다. 정확히 N개가 우선이면 반경 확대나 같은 자리 허용 여부를 정해야 한다. 몬스터가 벽을 만나면 단순히 멈출지, 돌아서 추격해야 하는지도 별개다(`Scripts/MapView.cs::Scatter`, `Tests/MapViewTests.cs:229–245`, `game/src/visualizer.rs:183–223`).
