# x2

## 구성

```mermaid
flowchart LR
    client([클라이언트]) <--> gw <--> hub
    hub <--> nodeA[node A]
    hub <--> nodeB[node B]
    prometheus[Prometheus] --> controller -->|운영자 입구| hub
```

### 서버(`src/`)

- `gw`: 클라이언트가 UDP로 붙는 맨 앞단이며, `hub`와 통신한다. 클라이언트의 메시지는 `FromClient`로 `hub`에 전달하고, `hub`가 보낸 메시지는 `ToClient`면 그 클라이언트에만, 나머지는 `gw`에서 관리하는 클라이언트 모두에게 받은 채널 그대로 전달한다.
- `hub`: entity 상태를 보관하고, 구독한 `node`와 클라이언트에게 상태를 복제한다.
- `node`: `hub`에 join해 특정 구역을 담당하며, 게임 로직을 처리한다. `node`는 자신이 담당한 구역에 있는 entity만 관리하며, 다른 node와 직접 통신하지 않고, `hub`를 통해 패킷을 주고 받는다. 바이너리는 게임 crate가 만든다.
- `controller`: 부하 시험에서 구역 배치와 Prometheus의 entity 수를 보고 hub의 운영자 입구로 분할·병합을 요청한다. 실행 방법은 [부하 시험 환경](loadtest/README.md)에 있다.
- 여러 호스트의 node 배치는 [Nomad 호스트 둘로 부하 시험하기](loadtest/README.md#nomad-호스트-둘로-부하-시험하기)에서 확인한다. hub는 필요한 node 수를 정하고, Nomad는 자리가 있는 호스트를 고른다.

### 게임(`game/`)

- `x2-game`: 게임 계층. `x2`의 `Game`을 구현하고, `node`를 실행한다.
- 맵은 `cargo run --bin map`을 호출해 `config/map.bin`으로 만든다. gw가 그 파일을 로드하고 클라이언트에게 보낸다.
- 같은 명령이 NPC와 몬스터의 spawn 목록을 `config/spawns.bin`으로 만든다. hub가 시작할 때 그 파일을 읽어 spawn한다.

### 클라이언트(`client/`)

- `x2-visualizer`: Unity 기반 entity 이동 시각화 프로젝트. `Assets/Scripts/X2Client.cs`가 네이티브 플러그인(`src/ffi.rs`)으로 gw에 붙는다. 플러그인은 `Cargo.toml`을 그대로 두고 따로 빌드해 복사한다. 네이티브 플러그인을 빌드하면, Unity 프로젝트에 새롭게 반영해주어야 한다.

```sh
cargo rustc --lib --release --crate-type cdylib && cp target/release/libx2.dylib client/x2-visualizer/Assets/Plugins/
```

- macOS 클라이언트 빌드: 위 명령으로 플러그인을 먼저 복사한 뒤, Unity Editor로  열어 둔 상태에서 아래 명령을 실행한다. 결과물은 `client/x2-visualizer/Build/x2.app`이다.

```sh
(cd client/x2-visualizer && unity command build run --output-path Build/x2.app --confirm)
unity command build status   # 빌드가 끝났는지 확인
```

- 로그인 화면에서 닉네임과 캐릭터 스프라이트를 고른다. HTTP로는 `POST /login?gw=127.0.0.1:9003&nickname=Spring&sprite=0`을 보낸다. 거절 이유 확인과 재시도는 [agent control API](docs/guide/agent-control-api.md)에 있다.

- 스프라이트(`Assets/Tiles`, `Assets/Characters`, `Assets/Creatures`, `Assets/Effects`)와 공격·피격 효과음(`Assets/Audio/Slash.wav`, `Assets/Audio/Hit1.wav`)은 Pixel-Boy와 AAA의 [Ninja Adventure pack](https://pixel-boy.itch.io/ninja-adventure-asset-pack)(CC0)을 사용한다.

### 툴(`tools/`)

- `tools/protogen`: 메시지 스키마(`proto/x2.proto`)를 바탕으로 패킷 코드를 생성한다. `cargo run -p protogen`으로 실행한다.

## 커밋

`.githooks/pre-commit`이 `cargo fmt --check`로 포매터를 한 번 확인한다.

```sh
git config core.hooksPath .githooks
```

## 로컬 실행

[process-compose](https://f1bonacc1.github.io/process-compose/)를 사용해 빌드하고 실행한다.

- `process-compose.yaml`에 작성된 절차대로 빌드 후에 hub, gw, node를 실행한다.
- 비정상으로 종료된 프로세스(종료 코드가 0이 아닌 경우)는 다시 실행한다.
- 클라이언트는 gw의 `127.0.0.1:9003`에 붙는다.
- 프로세스마다 `--config <path>`로 TOML 설정을 읽는다. 로컬은 `config/`의 `hub.toml`, `gw.toml`, `node-<replica>.toml`을, 서버는 `deploy/hosts/<호스트>/`의 TOML을 쓴다. replica를 늘리면 파일도 더한다. 파일이 없으면 `127.0.0.1` 기본 주소로 실행된다.
- hub와 gw는 `src/bin/`의, node는 `src/node.rs`의 `Config`에 있다.
- `cargo run --example gw_client`로 서버 쪽 경로 확인. 명령은 `examples/gw_client.rs`의 doc 주석에 있다.

```sh
process-compose up
```

## 서버

- 호스트 목록은 `deploy/hosts/<Tailscale 이름>/` 디렉터리들이다. 디렉터리마다 그 호스트의 `process-compose.yaml`과 프로세스 설정 TOML을 가지고 있다. x2는 hub·gw·node를, x2-gw(E2.1.Micro)는 gw만 실행한다.
- 호스트마다 systemd 유닛 `x2`가 process-compose를 헤드리스로 실행한다.
- `release` 브랜치에 push하면 GitHub Actions(`.github/workflows/deploy.yml`)가 aarch64와 x86_64로 빌드하고 tailnet을 거쳐 `deploy/ship.sh`로 모든 호스트에 배포한다.
- Actions 탭에서 수동 실행(`workflow_dispatch`)도 된다.
- 로그는 journald에 남는다. 명령은 `deploy/JOURNALD.md`에 있고, 배포하면 각 호스트의 `~/x2`에도 복사된다.

```sh
gh run download -n linux-aarch64 -D target/linux-aarch64   # CI가 빌드한 바이너리 받기(하루 보관)
gh run download -n linux-x86_64 -D target/linux-x86_64
deploy/ship.sh     # 호스트마다 바이너리·설정 설치, x2.service·alloy.service 재시작
deploy/attach.sh   # ssh 터널로 x2의 TUI에 붙기
deploy/grafana/push.sh   # 대시보드(deploy/grafana/*.json)를 x2.grafana.net에 올리기
```

### 모니터링

그라파나 클라우드(Grafana Cloud)에서 로그와 지표를 확인할 수 있다.(https://x2.grafana.net/)

- Alloy가 x2 서버의 로그와 지표를 수집해 Grafana Cloud에 보낸다.
- journald의 로그는 Loki로, 서버 호스트와 hub/gw/node 지표는 Prometheus로 보낸다.
