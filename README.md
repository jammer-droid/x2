# x2

## 구성

```mermaid
flowchart LR
    client([클라이언트]) <--> gw <--> hub
    hub <--> nodeA[node A]
    hub <--> nodeB[node B]
```

### 서버(`src/`)

- `gw`: 클라이언트가 UDP로 붙는 맨 앞단이다. 클라이언트 메시지는 `FromClient`로 감싸 `hub`에 넘기고, `hub`가 보낸 메시지는 `ToClient`면 그 클라이언트에만, 나머지는 풀지 않고 붙어 있는 클라이언트 모두에게 받은 채널 그대로 넘긴다. 게임 로직과 연결 목록 외의 상태를 갖지 않고, `node`를 모른다.
- `hub`: entity 상태를 보관하고, 구독한 `node`와 클라이언트에게 상태를 복제한다. 설정의 구역 배치를 갖고, 구역마다 소유 `node`를 기록한다. 세 역할 중 부하가 가장 크다.
- `node`: 설정의 구역 번호로 `hub`에 join해 그 구역을 맡는다. 위치가 그 구역 안인 entity만 시뮬레이션해 `hub`에 쓴다. `node`끼리는 직접 통신하지 않는다.

### 클라이언트(`client/`)

- `x2-visualizer`: Unity 기반 entity 이동 시각화 프로젝트. `Assets/Scripts/X2Client.cs`가 네이티브 플러그인(`src/ffi.rs`)으로 gw에 붙는다. 플러그인은 `Cargo.toml`을 그대로 두고 따로 빌드해 복사한다. 에디터는 한 번 읽은 dylib를 붙잡으므로 바꾼 뒤에는 에디터를 다시 띄운다.

  ```sh
  cargo rustc --lib --release --crate-type cdylib && cp target/release/libx2.dylib client/x2-visualizer/Assets/Plugins/
  ```

### 툴(`tools/`)

- `tools/protogen`: 메시지 스키마(`proto/x2.proto`)를 바탕으로 패킷 코드를 생성한다. `cargo run -p protogen`으로 실행한다.

## 커밋

`.githooks/pre-commit`이 `cargo fmt --check`로 포맷이 어긋난 커밋을 막는다. clone한 뒤 한 번 켠다.

```sh
git config core.hooksPath .githooks
```

## 로컬 실행

[process-compose](https://f1bonacc1.github.io/process-compose/)를 사용해 빌드하고 실행한다.

- `process-compose.yaml`에 작성된 절차대로 빌드 후에 hub, gw, node를 실행한다.
- 비정상으로 종료된 프로세스(종료 코드가 0이 아닌 경우)는 다시 실행한다.
- 클라이언트는 gw의 `127.0.0.1:9003`에 붙는다.
- 프로세스마다 `--config <path>`로 TOML 설정을 읽는다. 로컬은 `config/`의 `hub.toml`, `gw.toml`, `node-<replica>.toml`을, 서버는 `deploy/hosts/<호스트>/`의 TOML을 쓴다. replica를 늘리면 파일도 더한다. 파일이 없으면 `127.0.0.1` 기본 주소로 돈다. 키는 각 `src/bin/*.rs`의 `Config`에 있다.
- `cargo run --example gw_client`로 간단한 연결 확인

```sh
process-compose up
```

## 서버

- 호스트 목록은 `deploy/hosts/<Tailscale 이름>/` 디렉터리들이다. 디렉터리마다 그 호스트의 `process-compose.yaml`과 프로세스 설정 TOML을 둔다. x2는 hub·gw·node를, x2-gw(E2.1.Micro)는 gw만 띄운다.
- 호스트마다 systemd 유닛 `x2`가 process-compose를 헤드리스로 실행한다.
- `release` 브랜치에 push하면 GitHub Actions(`.github/workflows/deploy.yml`)가 aarch64와 x86_64로 빌드하고 tailnet을 거쳐 `deploy/ship.sh`로 모든 호스트에 배포한다. 버전을 올리면 모든 프로세스를 다시 띄운다(ADR 0011). Actions 탭에서 수동 실행(`workflow_dispatch`)도 된다.
- node 증설: `deploy/attach.sh`로 x2의 TUI에 붙어 `node-spare`를 시작하면 구역 0을 이양받고 node-0은 스스로 끝난다. hub는 재시작하지 않는다.
- 로그는 journald에 남는다. 명령은 `deploy/JOURNALD.md`에 있고, 배포하면 각 호스트의 `~/x2`에도 복사된다.

```sh
gh run download -n linux-aarch64 -D target/linux-aarch64   # CI가 빌드한 바이너리 받기(하루 보관)
gh run download -n linux-x86_64 -D target/linux-x86_64
deploy/ship.sh     # 호스트마다 바이너리·설정 설치, x2.service·alloy.service 재시작
deploy/attach.sh   # ssh 터널로 x2의 TUI에 붙기
deploy/grafana/push.sh   # 대시보드(deploy/grafana/*.json)를 x2.grafana.net에 올리기
```

### 모니터링

그라파나 클라우드에서 로그와 지표를 확인할 수 있다.(https://x2.grafana.net/)

- Alloy가 x2 서버의 로그와 지표를 수집해 Grafana Cloud에 보낸다.
- journald의 로그는 Loki로, 서버 호스트와 hub/gw/node 지표는 Prometheus로 보낸다.
