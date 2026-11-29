# gw·hub·node 연결 계획

작성: 2026-11-29. Linear `X2-3`. `net` 위에 gw, hub, node 프로세스를 처음 올린다. node가 시뮬레이션한 entity를 hub와 gw를 거쳐 Unity 클라이언트 화면에서 보고, node 2개가 고정 경계로 월드를 나눠 entity가 경계를 넘으면 권한 node가 바뀌는 것(handoff)까지 간다. 프로세스의 역할은 [README](../../README.md)의 구성을 따른다.

## 범위

- 넣는 것: hub의 entity table, node의 tick 시뮬레이션, gw의 중계, Rust `net`을 Unity에서 부르는 네이티브 플러그인, Unity에서 entity를 그리기, 고정 경계 하나에서의 handoff.
- 뺀 것: 동적 분할·병합, 구역별 구독, 클라이언트 입력(의도), 프로세스 현황 모니터링, handoff 불변식을 검사하는 pass/fail 예제, 클라우드 배포. "이 뒤"에 적는다.

## 진행 방법

- 한 단계는 실행해서 확인할 수 있는 상태로 끝난다.
- 새 동작을 더하는 단계라 프로세스를 띄워 로그와 화면으로 확인한다. `cargo test`는 단계마다 그대로 통과해야 한다.
- hub의 entity table과 권한 처리, node의 tick, gw의 중계, FFI 경계는 직접 쓴다. 확인용 Rust 클라이언트(`chat_client` 변형), Unity의 그리기 스크립트와 카메라 배치는 새로 배울 것이 없어 위임할 수 있다.
- Unity 쪽 확인은 Unity CLI(`~/.unity/bin/unity`)로도 할 수 있다. 스크립트 재컴파일과 컴파일 에러 확인, play mode 시작과 정지, 콘솔 읽기, 화면 캡처가 된다.

## 지금

- `net`은 `Event`, `PeerSender::send(Channel, Bytes)`, `udp::serve`, `udp::connect`까지 있다([ADR 0002](../adr/0002-net-common-interface.md)). 채널은 `Ordered`, `Unordered`, `Unreliable`, `Large`, `Fragment`다.
- `net`을 쓰는 프로그램은 `examples/`의 채팅과 확인용 예제뿐이다. gw, hub, node 실행 파일이 없고, `net` 위의 메시지 형식도 없다(payload는 앱이 정한 바이트 그대로다).
- Unity 프로젝트는 `client/x2-visualizer`에 템플릿 씬만 있다(3D URP, 에디터 6000.6.11f1 arm64). 플러그인과 스크립트가 없다.

## 모양

끝났을 때의 프로세스와 연결이다. 화살표는 연결을 거는 방향이고, 메시지는 양쪽으로 흐른다.

```
Unity 클라이언트 --> gw --> hub <-- node A (x < 500)
                              <-- node B (x >= 500)
```

- hub는 소켓 둘을 연다. 하나는 node용, 하나는 gw용이다. gw는 클라이언트용 소켓 하나를 연다. 포트 값은 만들면서 정하고 진행 기록에 적는다.
- 모든 연결은 UDP다([ADR 0001](../adr/0001-udp-only-game-links.md)).

메시지는 payload 첫 바이트로 종류를 가른다. 정수와 실수는 기존 코덱처럼 big-endian이다.

```
Update     node→hub, hub→다른 node   Unreliable   [1 | id u32 | x f32 | y f32 | vx f32 | vy f32]   21B
Authority  hub→node                  Ordered      [2 | id u32 | node u8]                            6B
```

- hub→gw→클라이언트는 `Update` 뒤에 권한 node 1바이트를 붙인 22B를 `Unreliable`로 보낸다.
- 속도가 상태에 들어 있어서, 권한을 넘겨받은 node가 이어서 움직일 수 있다.

hub다. 이름은 쓰면서 바꿀 수 있다.

```rust
struct Entity { x: f32, y: f32, vx: f32, vy: f32, node: u8 }

// 두 udp::serve는 각각 tokio::spawn한다. 이 루프는 entity table을 혼자 소유한다.
let mut table: HashMap<u32, Entity> = HashMap::new();
loop {
    tokio::select! {
        Some(event) = node_events.recv() => { /* Update: 권한 확인, 저장, 다른 node와 gw로 전달, 경계 확인 */ }
        Some(event) = gw_events.recv()   => { /* Connected에서 gw의 tx 보관 */ }
    }
}
```

`Update`를 받았을 때의 규칙이다.

1. 처음 보는 id면 보낸 node를 권한 node로 기록한다.
2. 보낸 node가 권한 node가 아니면 버린다.
3. 저장하고 다른 node와 gw로 넘긴다.
4. `x`가 속한 구역이 권한 node와 다르면 권한을 바꾸고 `Authority`를 보낸다.

플러그인의 경계다. 클라이언트는 이 계획에서 보내는 것이 없어 송신 함수는 두지 않는다.

```rust
// src/ffi.rs
#[unsafe(no_mangle)] pub extern "C" fn x2_connect(addr: *const c_char) -> *mut Client  // 런타임과 udp::connect를 띄운다
#[unsafe(no_mangle)] pub extern "C" fn x2_poll(c: *mut Client, buf: *mut u8, cap: usize) -> i32  // 메시지 하나를 buf에 복사. 없으면 0, 끊겼으면 음수
#[unsafe(no_mangle)] pub extern "C" fn x2_close(c: *mut Client)  // 연결을 끊고 런타임을 정리한다
```

Unity는 `MonoBehaviour` 하나다. 시작할 때 `x2_connect`, 프레임마다 `x2_poll`을 빌 때까지 불러 id별 구의 위치와 색을 갱신하고, 끝날 때 `x2_close`를 부른다. 서버 좌표 `(x, y)`는 바닥 평면 `(x, 0, z)`에 놓는다.

## 단계

Linear `X2-3`의 1~4단계와 같다.

| 단계 | 만드는 것 | 확인 방법 |
|---|---|---|
| G1 | hub + node 1개 | hub 로그에서 entity 위치가 변한다 |
| G2 | gw + Rust 확인용 클라이언트 | 클라이언트 터미널에 같은 위치가 찍힌다 |
| G3 | 네이티브 플러그인 + Unity에서 그리기 | Unity 화면에서 구가 움직인다 |
| G4 | node 2개 + 경계(x=500) + 권한 변경 | 구가 경계를 넘으면 색이 바뀐다 |

순서를 이렇게 둔 이유

- gw 중계, 화면, handoff는 모두 hub의 entity table을 읽거나 고친다. 그래서 entity table이 먼저다(G1).
- G2의 Rust 클라이언트가 gw까지의 경로를 먼저 확인한다. G3에서 Unity 화면이 비었을 때 서버 문제인지 Unity 문제인지 가를 수 있다.
- handoff(G4)를 마지막에 둔다. 화면이 있어야 색으로 확인할 수 있다.

G1 hub + node 1개

- 작은 단계
  1. `src/bin/hub.rs`: node용 소켓에 `udp::serve`를 띄우고, `Update`를 풀어 entity table에 넣고 로그를 남긴다.
  2. `src/bin/node.rs`: hub에 `udp::connect`로 붙는다. 50ms tick마다 entity를 움직이고, 월드 끝(0, 1000)에서 튕기고, `Update`를 `Unreliable`로 보낸다.
  3. `Update`의 encode와 decode는 각 파일 안에 둔다. G4에서 한곳으로 옮긴다.
- 확인: 터미널 둘에서 hub와 node를 띄운다. hub 로그의 `x`가 0과 1000 사이를 오간다. node를 Ctrl-C로 끄면 로그가 멈춘다.

G2 gw + Rust 확인용 클라이언트

- 작은 단계
  1. hub에 gw용 소켓과 `udp::serve`를 더하고, 루프를 `select!`로 바꾼다. gw의 `Connected`에서 `tx`를 보관한다. `Update`를 받을 때마다 뒤에 권한 node 1바이트(이 단계에서는 항상 0)를 붙여 gw로 보낸다.
  2. `src/bin/gw.rs`: hub에 `udp::connect`로 붙고, 클라이언트용 소켓에 `udp::serve`를 띄운다. hub에서 온 메시지를 붙어 있는 모든 클라이언트에게 `Unreliable`로 그대로 넘긴다.
  3. `chat_client`를 바꿔 만든 확인용 클라이언트: gw에 붙어 받은 메시지를 풀어 출력한다.
- 확인: 터미널 넷(hub, node, gw, 클라이언트). 클라이언트에 hub 로그와 같은 위치가 찍힌다. 클라이언트를 하나 더 띄우면 둘 다 받는다.

G3 네이티브 플러그인 + Unity에서 그리기

- 작은 단계
  1. `Cargo.toml`에 `[lib] crate-type = ["rlib", "cdylib"]`를 넣고, `src/ffi.rs`에 위의 세 함수를 쓴다.
  2. `cargo build`로 나온 `target/debug/libx2.dylib`를 `client/x2-visualizer/Assets/Plugins/`에 복사한다. dylib는 `.gitignore`에 넣고 `.meta`만 커밋한다.
  3. C#에서 `[DllImport("x2")]`로 세 함수를 선언하고, `MonoBehaviour`가 id별 구를 만들어 위치를 갱신한다.
  4. 카메라를 위에서 내려다보게 둔다. 월드가 1000 단위라 구의 크기를 키운다.
- 확인: hub, node, gw를 띄우고 play mode를 시작한다. 구가 움직인다. 시간차를 두고 `capture game_view`를 두 번 찍어 위치가 다른지 본다. play mode를 멈췄다 다시 시작해도 연결된다.

G4 node 2개 + 경계 + 권한 변경

- 작은 단계
  1. 메시지의 encode와 decode를 `src/msg.rs`로 옮긴다. node도 `Update`를 읽고 `Authority`가 더해진다.
  2. hub: entity table에 권한 node를 기록하고 위의 규칙 넷을 넣는다. `Update`를 다른 node로도 넘긴다.
  3. node: 받은 `Update`는 저장만 한다. `Authority`를 받으면 소유를 바꾸고, 자기 권한인 entity만 움직여 `Update`를 보낸다.
  4. Unity: 권한 node 번호로 구의 색을 정한다.
- 확인: hub, node 둘, gw를 띄우고 play mode를 시작한다. 구가 x=500을 넘을 때 색이 바뀐다. node 하나를 끄면 그 색의 구만 멈춘다.

## 정한 것

- Unity는 Rust `net`을 네이티브 플러그인(`cdylib`)으로 불러 쓴다.
  - 프로토콜 구현이 하나로 남는다. 연결 폴리싱(Linear `X2-2`)으로 핸드셰이크가 바뀌어도 Unity 쪽을 따로 고치지 않는다.
  - C#로 포팅하면 네이티브 빌드가 없지만 구현이 둘이 된다. 클라이언트 구간만 TCP로 붙이면 가장 빠르지만 [ADR 0001](../adr/0001-udp-only-game-links.md)과 어긋난다.
  - 처음 빌드 대상은 aarch64 macOS 하나다. 내보내는 함수 이름에는 `x2_`를 붙인다.
- hub는 node용 소켓과 gw용 소켓을 따로 연다.
  - 어느 소켓으로 들어왔는지가 곧 역할이라, 역할을 알리는 메시지와 "연결됐지만 누군지 모르는 peer" 상태가 없다.
  - 소켓마다 `udp::serve`와 events 채널을 하나씩 두고, `timeout`과 `tick_interval`도 소켓마다 정한다. `Event`의 `PeerId`는 주소만 담아서, 채널을 섞으면 어느 소켓에서 왔는지 알 수 없다.
- entity table은 hub 루프 task 하나가 소유한다.
  - 루프가 이벤트를 하나씩 처리하므로 잠금이 없다. 패킷 수신, ack, 재전송, 송신은 `udp::serve`가 하고, 두 `udp::serve`는 각각 `tokio::spawn`해 병렬로 돈다.
  - node 쪽 처리와 gw 쪽 처리는 같은 entity table을 읽고 고친다. 루프를 둘로 나누면 잠금이 필요하다.
- Unity 프로젝트는 repo 안 `client/x2-visualizer`에 둔다. 메시지 레이아웃을 바꿀 때 Rust와 C#을 한 커밋에 묶는다.
- `Update`의 좌표는 둘로 둔다. 서버가 높이를 다루게 될 때 필드를 더하고, 그 값이 Unity의 Y가 된다.
- gw는 `client_id` 봉투 없이 중계한다. hub가 보낸 것을 모든 클라이언트가 받는다.
- node는 모든 entity를 구독한다. handoff 때 상태를 따로 보내지 않는 것은 이 때문이다.

## 정할 것

- node가 자기 번호를 아는 방법. G4 전에 정한다.
  - `Authority`를 모든 node에 같은 내용으로 보내려면 node가 자기 번호를 알아야 한다. hub는 접속 순서로 번호를 매기는데, node는 자기가 몇 번째로 붙었는지 모른다.
  - 방법 하나: hub가 접속 때 번호를 알려주는 메시지를 `Ordered`로 한 번 보낸다.
  - 방법 둘: `Authority`를 node마다 따로 보내 "네 것이다 / 아니다"만 알린다. node는 자기 번호를 몰라도 된다.
  - entity id가 node끼리 겹치지 않게 하는 방법도 여기에 걸린다.

## 알고 두는 것

이번에 고치지 않는다.

- `Unreliable`은 순서를 보장하지 않아 늦은 `Update`가 새 값을 덮을 수 있다. 손실 프록시를 끼울 때 tick 번호를 넣는다.
- 권한을 잃은 node는 `Authority`가 도착할 때까지 `Update`를 계속 보내고, hub가 버린다. 버린 횟수가 handoff 지연을 재는 숫자가 된다.
- 권한 node 번호가 클라이언트까지 내려간다. 실제 클라이언트에게 숨길지는 그때 정한다.
- `Event::Message`에는 채널이 없다. gw는 메시지가 어느 채널로 왔는지 모르고, 지금은 클라이언트로 가는 메시지가 모두 `Unreliable`이라 고정해서 넘긴다. 클라이언트로 가는 신뢰 메시지가 생기면 `Event::Message`에 채널을 싣거나 봉투에 넣는다.
- 채널(`mpsc`)이 모두 상한 없이 쌓인다. 받는 쪽이 느리면 메모리가 는다. gw에 클라이언트가 몰릴 때 먼저 드러난다.
- 에디터는 한 번 읽은 dylib를 붙잡는다. `net`을 고쳐 dylib를 바꾸려면 에디터를 다시 띄워야 할 수 있다.
- play mode를 끝낼 때 `x2_close`를 부르지 않으면 플러그인의 스레드가 에디터 안에 남는다.
- hub 루프가 코어 하나를 다 쓰는 것이 측정되면 채널로 이어 나눈다: node 쪽 task(entity table 소유) → `mpsc` → gw 쪽 task(gw sender 소유).

## 이 뒤

- OCI 배포: 이 계획이 끝나면 한다(Linear `X2-4`). 주소를 실행 인자로 받는 일이 거기에 있다.
- 클라이언트 입력(의도): 클라이언트가 gw로 보낸 것을 hub가 권한 node로 넘긴다. `client_id` 봉투와 플러그인의 송신 함수가 이때 생긴다.
- 구역별 구독: node가 자기 구역과 경계 근처의 entity만 받는다.
- 동적 분할·병합: node별 부하를 재고 구역을 다시 나눈다.
- handoff 불변식을 검사하는 pass/fail 예제: 권한 없는 쓰기가 반영되지 않는지, handoff 전후 위치가 튀지 않는지, 손실 아래에서도 `Authority`가 도착하는지.
- 프로세스 현황 모니터링.

## 진행 기록

| 단계 | 상태 | 코드 | 확인한 것 |
|---|---|---|---|
| 준비 | 완료 | `b67cf6f`, `4005385` | `GLOSSARY.md`에 entity table을 넣었다. Unity 프로젝트를 `client/x2-visualizer`에 넣고 템플릿 안내 파일을 지웠다. Unity CLI로 에디터 연결, 씬 읽기, 화면 캡처가 되는 것을 봤다. |
| G1 | 시작 전 | | |
| G2 | 시작 전 | | |
| G3 | 시작 전 | | |
| G4 | 시작 전 | | |
