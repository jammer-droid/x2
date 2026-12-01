# x2

## 구성

```mermaid
flowchart LR
    client([클라이언트]) <--> gw <--> hub
    hub <--> nodeA[node A]
    hub <--> nodeB[node B]
```

### 서버(`src/`)

- `gw`: 클라이언트가 UDP로 붙는 맨 앞단이다. `hub`가 보낸 메시지를 풀지 않고, 받은 채널 그대로 붙어 있는 클라이언트 모두에게 넘긴다. 게임 로직과 상태를 갖지 않고, `node`를 모른다.
- `hub`: entity 상태를 보관하고, 구독한 `node`와 클라이언트에게 상태를 복제한다. `entity` 마다 권한을 가진 `node`를 기록한다. 세 역할 중 부하가 가장 크다.
- `node`: `hub`에서 entity를 구독해 시뮬레이션하고, 권한을 가진 entity의 변경만 `hub`에 쓴다. `node`끼리는 직접 통신하지 않는다.

### 클라이언트(`client/`)

- `x2-visualizer`: Unity 기반 entity 이동 시각화 프로젝트. `Assets/Scripts/X2Client.cs`가 네이티브 플러그인(`src/ffi.rs`)으로 gw에 붙는다. 플러그인은 `Cargo.toml`을 그대로 두고 따로 빌드해 복사한다. 에디터는 한 번 읽은 dylib를 붙잡으므로 바꾼 뒤에는 에디터를 다시 띄운다.

  ```sh
  cargo rustc --lib --release --crate-type cdylib && cp target/release/libx2.dylib client/x2-visualizer/Assets/Plugins/
  ```

### 툴(`tools/`)

- `tools/protogen`: 메시지 스키마(`proto/x2.proto`)를 바탕으로 패킷 코드를 생성한다. `cargo run -p protogen`으로 실행한다.

## 로컬 실행

[process-compose](https://f1bonacc1.github.io/process-compose/)가 `process-compose.yaml`대로 서버를 빌드하고, hub가 `hub listening`을 찍으면 gw와 node 2개를 띄운다. 비정상으로 끝난 프로세스는 다시 띄운다.

```sh
brew install f1bonacc1/tap/process-compose
process-compose up
```

클라이언트는 `127.0.0.1:9003`의 gw에 붙는다(Unity 또는 `cargo run --example gw_client`). TUI에서 Stop으로 멈춘 프로세스는 다시 띄우지 않는다.
