# 몬스터의 걸음과 전투 표시 (2026-12-07)

**다섯 요구 모두 게임 상태를 바꾸지 않고 시작할 수 있다.** 몬스터도 이미 네 방향을 보내고, 칼을 휘두르는 그림과 다친 entity의 HP 막대도 있다. 없는 것은 네 방향을 그리는 몬스터 그림, **맞은 쪽**의 반응, 내 HP를 계속 읽을 자리, 소리다. 단, 피해 **한 대마다** 빠짐없이 누구에게 맞았는지 보여 주려면 지금 받는 상태만으로는 안 된다(`visualizer.proto:15–24,48–68`, `X2Client.cs:599–629,681–735`).

아래에서 C# 파일은 `client/x2-visualizer/Assets/Scripts/`, `Assets/`, `Packages/`, `ProjectSettings/`는 `client/x2-visualizer/` 기준이다. `.proto` 원본은 `tools/protogen/proto/`에 있다. 서버·Unity 실행 없이 코드, 씬, 그림, 저자 배포본을 대조했다. 비용은 실측과 구분해 추정으로 적었다.

## 지금 한 번의 공격이 화면에 오기까지

1. **맵을 받고 내 id를 안다.** `game/src/map.rs::generate`는 서버의 sim tick, 공격 길이, 최대 HP를 `MapContent`에 쓴다. 현재는 50ms, 8 tick(0.4초), 30 HP다. gw가 접속 때 `Map`을 보내고 `X2Client.Update`가 `MapView`를 만든 뒤 내 플레이어를 요청한다. 첫 `Spawned.Id`가 `mine`이다. 게임이 정한 몬스터는 클라이언트가 아니라 hub의 spawn 목록에서 온다(`src/lib.rs:15`, `game/src/visualizer.rs:13–24,50–75`, `game/src/map.rs:60–70`, `MapView.cs:39–54`, `X2Client.cs:428–451,474–481`, [ADR 0017](../adr/0017-gw-sends-the-map-file-to-a-client-on-connect.md), [ADR 0021](../adr/0021-game-spawns-come-from-a-file-hub-reads-at-start.md)).
2. **걷기와 공격을 따로 보낸다.** WASD는 tick이 붙은 방향 상태이고, `RunLogicTicks`가 최근 입력을 겹쳐 Unreliable로 보낸다. Space 한 번은 `AttackKey` → `Prediction.Attack`이 허용하면 내 id를 대상으로 `EntityMessage{Attack}` 하나를 Unordered로 보낸다. 내 휘두르기는 그 로직 tick부터 예측한다. HP나 명중은 예측하지 않는다(`X2Client.cs::ReadKeys, RunLogicTicks, AttackKey`, `Prediction.cs:56–82`, [ADR 0014](../adr/0014-input-is-direction-state-sent-every-tick.md), [ADR 0018](../adr/0018-input-carries-its-tick-and-overlaps-recent-ticks.md)).
3. **권한 node가 명중을 정하고 맞은 entity가 자기 HP를 깎는다.** `Visualizer::message`는 살아 있고 이전 공격이 끝난 공격자에 `attack_until = tick + 8`을 적는다. `step`은 플레이어가 공격을 시작한 tick에 앞쪽 반경 2칸의 살아 있는 몬스터마다 `Damage{from}`을 보낸다. 맞은 몬스터도 대상을 쫓아 사거리 안에서 자기 `attack_until`을 정하고 그 플레이어에게 피해를 보낸다. 받는 쪽의 `message`만 HP를 10씩 깎는다. 0이면 60 tick 뒤 되살아나고, 죽은 몬스터는 마지막 공격자에게 `Kill{exp}`를 보낸다(`game/src/visualizer.rs:15–26,88–110,129–163,185–209`, `src/world.rs::run`:331–339,361–391). `Damage`는 관전 중인 클라이언트로 방송하는 명중 알림이 아니다([ADR 0013](../adr/0013-game-step-per-entity-writes-only-itself.md), [ADR 0023](../adr/0023-one-time-events-go-as-entity-messages-and-results-spread-in-game-state.md)).
4. **클라이언트가 받는 것은 결과다.** node의 `Update{id,tick,x,y,state}`에 hub의 `update`가 `zone`을 붙이고 gw의 `run`이 `EntityState`를 Unreliable로 전달한다. 월드 계층은 `state`를 풀지 않는다. `X2Client.Receive`가 그 bytes를 `Player`로 푼다. 별도 종류 번호 대신 `Monster`가 있으면 몬스터, `Npc`가 있으면 NPC, 둘 다 없으면 플레이어다. 게임 상태에는 `direction`(걷기/정지), `facing`(보는 쪽), `attack_until`, `hp`, `respawn_at`, `exp`가 있다. 피해 시각·횟수·공격자 목록은 없다. `Monster.target`은 추적 대상이지 명중 기록이 아니다(`x2.proto:6–19,103–113`, `visualizer.proto:15–40`, `src/bin/hub/entities.rs:270–280`, `src/bin/gw.rs:55–60`, [ADR 0009](../adr/0009-world-layer-and-game-layer.md)). 생성 코드도 같은 계약이다(`src/proto/x2.rs::Update, EntityState, EntityMessage`, `game/src/proto/x2.visualizer.rs::Player, MessageContent`, `Proto/Visualizer.cs:63–72`).
5. **하나의 id에 한 그림을 붙인다.** `X2Client.Start`가 씬의 텍스처를 한 번 잘라 공유한다. 첫 `Receive`가 본체·칼자국·HP 두 겹의 `SpriteRenderer`와 전체 맵 점을 만들고 id로 보관한다. 플레이어는 닌자 4종, NPC는 캐릭터 16종 중 `id % 개수`로 고른다. 몬스터는 `monsterPicture`의 `(0,0)` 한 칸을 한 번 붙인다. `EntityView.Receive`는 저장한 것보다 **작은** tick을 버리고(같은 tick은 통과), 받은 위치 사이를 한 sim tick 동안 이어 그린다. 되살아날 때는 새 위치로 바로 간다(`Assets/Scenes/SampleScene.unity:463–496`, `X2Client.cs:206–216,599–629`, `EntityView.cs:24–55`).
6. **렌더 frame이 걸음·칼자국·막대를 고른다.** `Draw`는 내 예측이 돌면 `Prediction.At/Direction/Attacked`, 아니면 `EntityView.At/Facing/Attacked`를 쓴다. `Facing.Face`는 정지해도 보던 방향을 남기고 서버가 보낸 `facing`이 있으면 그쪽을 본다. 사람은 Animator 없이 `walk[방향 열 × 4 + 걷기 프레임]`을 `SpriteRenderer.sprite`에 넣는다. 정지하면 0, 걸으면 `floor(Time.time × 8) % 4`다. 몬스터 분기는 이 선택을 **건너뛰고** 마지막 좌우 방향으로 `flipX`만 바꾼다. 위·아래로 걸어도 옆모습이 남는 이유다(`X2Client.cs:68,88,681–705`, `EntityView.cs:36–42,58–82`).

## 어떤 그림과 소리를 바로 쓸 수 있나

`README.md:32–33`의 출처는 둘이다. 타일·사람·칼자국은 Pixel-Boy와 AAA의 [Ninja Adventure][pack], 현재 `Assets/Creatures/Snake.png`는 Clint Bellanger의 [Tiny Creatures](https://opengameart.org/content/tiny-creatures)다. 후자의 저자도 16×16 정지 그림 위주의 팩으로 소개한다. 두 팩 모두 **CC0 1.0**: 수정·재배포·상업 이용 가능, 출처 표시 의무 없음([라이선스](https://creativecommons.org/publicdomain/zero/1.0/legalcode.en)). UI 글꼴 Galmuri11은 별도 OFL 1.1이다(`Theme.cs:5–9`, `Assets/UI/Galmuri/LICENSE.txt`).

**대조한 원본:** [저자 다운로드][download]의 `Ninja Adventure - Asset Pack.zip`(이 조사본 SHA-256 `ef3c0abcac9f3e124476a8d5ab0a525d69e59f6d2fdef5c621e8260f5c62d1eb`). [배포 페이지][pack]는 애니메이션 몬스터 30종 이상, 시각 효과 30종 이상, 효과음 100개 이상을 명시한다. 아래 경로는 ZIP의 최상위 폴더를 뺀 실제 이름이다. 방향은 파일 크기로 짐작하지 않고 그림을 확인했다.

- `Assets/Characters/*.png` 16장은 각각 원본 `Actor/Character/<이름>/SeparateAnim/Walk.png`와 바이트가 같다. 64×64에 여백 없는 16×16 네 열(왼쪽부터 **아래·위·왼쪽·오른쪽**) × 네 행(위에서 아래로 걸음 0–3). `Walk`는 `Cell(sheet, k/4, k%4)`로 자르고 `Cell`은 PNG 위쪽부터 행을 센다. 16 PPU라 한 칸이 월드 한 단위다(`X2Client.cs:36–44,88,329–336,370–374`, [원본][download]).
- `Assets/Tiles/` 7장도 원본과 바이트가 같다. `TilesetFloor/House/Nature/Water`의 PNG 헤더는 각각 352×417 / 528×368 / 384×336 / 448×272, `Plant/WaterRipples/FlagRed`는 각각 64×16이다. `Assets/Effects/SlashCurved.png`는 128×32, 현재 `Assets/Creatures/Snake.png`는 16×16 한 칸이다. 타일·사람·몬스터·칼자국 25장 모두 Sprite/Single, Point, 16 PPU, mipmap·Read/Write 끔, 기본 플랫폼 압축 없음이다. `.meta`에서 미리 여러 프레임으로 자른 것이 아니다(각 PNG의 IHDR 및 옆 `.png.meta:12,27,40,49,54,62,75–97`; `X2Client.cs::Start, Cell`; [원본][download]).

| 용도 | 확인한 후보(모두 [저자 배포본][download], [CC0][pack]) | 배치와 기존 코드 적합성 |
|---|---|---|
| 몬스터 걸음 | `Actor/Monster/Snake2/Snake2.png`(녹색), `Actor/Monster/Snake/Snake.png`(적색) | 각각 64×64. 16×16, **아래·위·왼쪽·오른쪽** 네 열 × 걸음 네 행. `Walk/Cell/columns` 그대로. 파일만 바꾸면 현 코드는 첫 칸만 그리므로 몬스터도 `walk` 경로로 보내야 한다. |
| 몬스터 대안 | `Actor/Monster/Bear/SpriteSheet.png` | 같은 64×64, 16×16 네 열 × 네 행이지만 **아래·왼쪽·위·오른쪽**. `Cell`은 맞고 기존 `columns`는 안 맞는다. 두 열을 바꾸거나 이 시트의 열 순서를 따로 둬야 한다. |
| 공격 | `FX/Attack/SlashCurved/SpriteSheet.png`(현재 PNG와 바이트 일치), `FX/Attack/Claw/SpriteSheet.png` | 각각 128×32, 왼쪽부터 32×32 정사각형 4장 한 줄. `Start`의 가로 띠 자르기 그대로. `Claw`는 몬스터 공격을 칼과 구별할 때 쓸 수 있다. |
| 피격 | `FX/Attack/CutX/SpriteSheet.png`; `Actor/CharacterAnimated/NinjaBlue/Separate/Hit.png` | 전자는 128×32, 가로 4장의 X자 흔적. 칼자국과 같은 방식으로 잘라도 위치는 **피해자 중심**이다. 후자는 128×64, 32×32 네 방향 열 × 두 자세 행으로 **파란 닌자 본체까지** 든다. 16px `Walk`나 한 줄 자르기의 대체재가 아니다. |
| 효과음 | `Audio/Sounds/Whoosh & Slash/Slash.wav`; `Audio/Sounds/Hit & Impact/Hit1.wav` | WAV 헤더: 둘 다 PCM 16-bit, stereo, 44.1kHz; 각각 0.335초, 0.340초. 시트가 아니라 한 번 재생할 클립이다. `Slash`는 빗나가도, `Hit1`은 확인한 피격에만 쓴다(제안). |

[pack]: https://pixel-boy.itch.io/ninja-adventure-asset-pack
[download]: https://pixel-boy.itch.io/ninja-adventure-asset-pack/purchase

## 요구별 빈자리와 권장안

### (a) 몬스터도 보는 쪽으로 걷기

**권장: 녹색 `Snake2` 한 장을 `Walk`로 잘라 모든 몬스터가 공유한다.** 색과 뱀이라는 구분을 살리고, 몬스터의 `flipX` 대신 플레이어와 같은 방향 열·프레임을 쓰면 된다. 정지 중에는 보는 쪽 첫 장을 둔다. 서버가 추적 중 정지해도 `facing`을 보내므로 종류나 방향 필드를 더할 필요가 없다. Animator로 개별 클립·전환을 만드는 쪽은 동작마다 서로 다른 타이밍이 필요해질 때의 선택이다(`game/src/visualizer.rs:197–209,224–229`, `X2Client.cs::Walk, Draw`, [두 뱀 시트][download]).

### (b) 공격: 이미 있는 칼자국을 유지

`DrawSlash`는 살아 있는 공격자의 앞 한 칸에 32px(두 칸 크기) 그림을 놓고 원래의 오른쪽을 보는 방향으로 회전한다. `floor(경과 tick / AttackTicks × 4)`로 4장을 그리다 끈다. 남의 공격 경과는 `받은 tick − (attack_until − AttackTicks) + 수신 뒤 지난 tick`이다. 따라서 8 tick 내내 공격 이벤트를 반복 소비하지 않고도 중간 프레임부터 그릴 수 있다(`X2Client.cs:211–215,681–705,724–735`, `EntityView.cs:52–55`, `MapView.cs:87–88`). **권장: 플레이어는 그대로, 시각 구분이 필요하면 몬스터만 같은 배치의 `Claw`로 바꾼다.** 칼자국을 명중 증거로 쓰지는 않는다. 빈 곳에 쳐도 공격은 성립한다(`game/src/visualizer.rs:96–101,154–163`).

### (c) 피격: 공격자가 아니라 피해자의 HP 변화를 본다

**권장: 피해자가 처음 보인 상태는 기준값으로만 두고, 이후 더 최신인 tick에서 `새 HP < 직전 HP`일 때 한 번 반응한다.** `EntityView.Receive`가 HP를 덮어쓰기 직전이 비교 지점이다. 같은 tick 재수신·낡은 tick·되살아나며 HP가 찬 때에는 새 반응을 만들지 않는다. 잠깐 본체 색만 바꾸면 새 그림이 필요 없지만, 본체가 곧바로 숨는 마지막 일격은 보이지 않는다. `CutX`를 피해 위치에 짧게 그리면 치명타에도 남길 수 있다. 권장 표시는 **살아 있을 때와 마지막 일격 모두 같은 짧은 X자**, 소리는 같은 판정에서 한 번이다(`EntityView.cs:26–43`, `X2Client.cs:695–705`, [CutX 원본][download]).

**한계:** `30→10`은 두 대여도 화면에는 한 번, 손실 사이에 죽었다 살아나 `30→30`이면 한 번도 안 보일 수 있다. 이것은 피해 계산 오류가 아니라 스냅샷의 한계다. 단순히 최근 피격 여부/시점만 필요하면 피해자의 게임 상태에 `last_hit_tick`을 더하는 대안이 있으나 같은 tick의 여러 대는 여전히 합쳐진다. 모든 대의 공격자·시각·순서를 보여야 한다면 서버가 식별 가능한 피격 기록을 클라이언트에 전달하고 중복·손실을 처리해야 한다. `Damage{from}` 자체를 화면에 똑같이 보내는 것은 기존 ADR의 전달 경로가 아니다. **판정은 현행 그대로 두고 표시의 정확도 요구부터 결정한다**(`visualizer.proto:15–24,48–63`, `x2.proto:15–19,103–113`, [ADR 0023](../adr/0023-one-time-events-go-as-entity-messages-and-results-spread-in-game-state.md)).

### (d) 내 HP: 머리 위 막대와 항상 보이는 HUD를 구분

지금도 `Receive`가 **모든** entity에 머리 위 바탕·채움 두 개를 만들고 `Draw`가 매 frame `hp/max_hp`로 채움 너비를 정한다. 보이는 조건은 `0 < hp < max_hp`라서 가득 차거나 죽으면 둘 다 꺼진다. 화면 왼쪽 위 `status`는 구역·경험치만, 전체 맵의 `ZoneView.Row`는 구역·node·entity 수만 적는다(`X2Client.cs:215–216,233–236,345–356,619–626,700–717`, `ZoneView.cs:43–49`).

- **내가 살아 있을 때 머리 위에만**이면 `id == mine`일 때만 가득 차도 켜는 것이 가장 작다. 기존 막대와 비율을 그대로 쓰지만, 전체 맵 덮개 뒤나 본체를 숨긴 동안에는 읽기 어렵다(`X2Client.cs:242–245,681–717`).
- **권장: ‘항상’이면 내 플레이어용 HUD 하나.** 기존 Screen Space–Camera 캔버스에 현재/최대 HP 막대 하나를 붙인다. 첫 내 상태가 오면 표시하고 `30/30 → 20/30 → 0/30 → 30/30`을 같은 자리에서 읽게 한다. 전체 맵에서도 보여야 한다면 덮개보다 앞이고 컨트롤 패널과 겹치지 않는 자리를 쓴다. `Theme`의 `Image`·9-slice·라벨을 쓸 수 있으나 HP 위젯은 아직 없다. 수신 값이 바뀔 때만 갱신하고 남의 막대는 다쳤을 때만 남긴다(`X2Client.cs:225–245,442–451,599–629`, `Theme.cs:5–18,26–46,116–123`, `Assets/UI/Theme.asset:15–27`, `Assets/UI/nine_path_panel.png.meta:49–55`, `Packages/manifest.json:11`).
- **부하 추정:** 1,000개면 이미 막대용 GameObject/renderer가 각각 2,000개고 `Draw`는 비활성 막대도 순회해 너비를 쓴다. 전부 상시 켜면 기존 객체 수는 그대로지만 화면 안에서 그릴 겹과 서로 가리는 막대가 늘어난다. 2,000 **draw call**이라는 뜻은 아니다. 내 HUD 하나는 entity 수에 비례하지 않는다. 원격 막대가 병목일 때만 피격 중인 화면 안 entity에 재사용하는 방법과 견줄 만하다. FPS·배칭 비용은 재지 않았다(`X2Client.cs:345–356,599–626,673–705`).

### (e) 소리: 재생 프레임이 아니라 시작 순간에 한 번

`SampleScene`에는 켜진 `AudioListener`가 Main Camera에 하나 있고 `AudioSource`는 없다. `Assets/`에는 음원 클립, 게임 스크립트에는 재생 호출이 없다. 오디오 모듈은 포함돼 있고 오디오는 켜져 있다. 설정은 전체 음량 1, 실제 동시 음성 32, 가상 음성 512다. 가상 512는 동시에 들리는 512개가 아니다(`Assets/Scenes/SampleScene.unity:122–149,435–513`, `X2Client.cs::Start, AttackKey, DrawSlash`, `Packages/manifest.json:18`, `ProjectSettings/AudioManager.asset:7–18`, [Unity 오디오 설정](https://docs.unity3d.com/6000.6/Documentation/Manual/class-AudioManager.html)).

**권장: 내 휘두르기와 내가 맞는 소리부터, 주변은 별도 예산으로 제한한다.** 내 `Prediction.Attack()` 성공에 `Slash.wav` 한 번, 피격에는 (c)의 서버 HP 감소에서 `Hit1.wav` 한 번. 내 예측을 서버의 `attack_until`로 다시 울리지 않는다. 주변 휘두르기를 넣으면 id별로 관찰한 `attack_until`이 새 값이면서 아직 공격 시간 안일 때만 재생하고, 접속 전·멀리서 끝난 공격은 뒤늦게 재생하지 않는다. `DrawSlash` 안에서 매 frame 울리거나 모든 entity에 `AudioSource`를 두지 않는다(`Prediction.cs:59–82`, `EntityView.cs:26–42,52–55`, `X2Client.cs::AttackKey, DrawSlash`).

자기 소리만이면 공유 2D `AudioSource`에서 짧은 클립을 재생하면 된다. [Unity `PlayOneShot`](https://docs.unity3d.com/6000.6/Documentation/ScriptReference/AudioSource.PlayOneShot.html)은 기존 소리를 끊지 않으므로 **source 한 개가 음성 한 개의 상한은 아니다**. 주변 소리도 원하면 거리·우선순위로 먼저 거르고 예를 들어 내 소리 2개, 가까운 효과 6개까지만 동시에 재생하는 고정 수의 재생기로 제한한다(제안값, 미측정). 밀집 시 먼 공격은 건너뛰고 내 피격이 묻히지 않게 한다. 수천 마리를 재생 요청한 뒤 엔진의 32개 선택에 맡기는 것과 다르다(`ProjectSettings/AudioManager.asset:13–18`, [Unity 오디오 설정](https://docs.unity3d.com/6000.6/Documentation/Manual/class-AudioManager.html)).

## 기존 테스트가 지키는 선

`Assets/Tests/EntityViewTests.cs:9–24`의 테스트는 하나다. tick 11에 `(5,5)`에서 오른쪽을 치고 선 상태가 온 뒤, tick 10의 왼쪽 걸음이 늦게 와도 위치 `(5,5)`, 보는 쪽 오른쪽, `Walking=false`, `Left=false`, 공격 경과 1.5 tick임을 확인한다. 테스트 맵은 0.1초/tick·공격 3 tick·최대 HP 100이므로 실제 8 tick·30 HP 값을 보장하는 테스트가 아니다(`Assets/Tests/TestMap.cs:5–7`). `PredictionTests.cs:48–78`은 죽은 동안 입력해도 제자리고 되살아난 자리에서 예측을 재개함을, 서버 `game/src/visualizer.rs:403–445,447–483,647–680`은 명중 범위·죽음과 회복·연타 간격·몬스터 반격을 고정한다. Unity의 그림 열과 방향, 칼자국 각도, HP 표시 조건, 피격 FX와 재생 횟수는 이 테스트들의 단언 대상이 아니다(`Assets/Tests/EntityViewTests.cs`, `Assets/Tests/PredictionTests.cs`, `X2Client.cs::Draw, DrawSlash`).

## 사용자가 정할 것

1. 몬스터의 모습만 움직이는 녹색 뱀으로 바꿀까, 몬스터의 공격도 발톱으로 구별할까? **권장:** 녹색 뱀부터. 플레이어 칼자국은 유지한다.
2. 피격 표시는 ‘방금 HP가 줄었다’면 충분한가, 한 대마다 공격자·횟수가 정확해야 하는가? **권장:** 전자. 마지막 일격에도 짧은 X자는 남긴다.
3. ‘항상 보이는 플레이어 HP’는 내 머리 위인가, 전체 맵·죽어 있는 동안에도 읽는 내 HUD인가? **권장:** 내 HUD 하나. 다른 플레이어와 몬스터까지 상시 표시하지 않는다.
4. 내 전투만 들을까, 근처의 다른 전투도 들을까? **권장:** 내 공격·피격을 우선하고 주변 소리는 필요할 때만 거리와 동시 재생 수를 정한다.
