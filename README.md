# x2

[![ci](https://github.com/jammer-droid/x2/actions/workflows/ci.yml/badge.svg)](https://github.com/jammer-droid/x2/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

여러 `node`가 하나의 월드를 직사각형 구역으로 나누어 시뮬레이션하고, 부하에 따라 미래 tick 번호에서 무중단으로 분할·병합하는 분산 게임 서버와 Unity 클라이언트다.

<!-- media-showcase:start -->
[![자동 구역 분할·병합 부하 테스트 시연](docs/media/auto-split-merge.gif)](https://g-log.pages.dev/posts/x2/loadtest-split-merge-results)

*구역 1개가 7개로 자동 분할된 뒤 다시 1개로 병합되는 장면이다. 이미지를 클릭하면 부하 테스트 상세 글로 이동한다.*
<!-- media-showcase:end -->

## 기록

프로젝트 관련 아티클은 [g-log의 x2 시리즈](https://g-log.pages.dev/series/x2/)에서 확인할 수 있다.

벤치마크 및 트러블슈팅 기록은 [벤치마크·트러블슈팅 요약](docs/benchmarks/README.md)에서 확인할 수 있다.

## 구조 및 핵심 시나리오

```mermaid
flowchart LR
    client(["Unity 클라이언트"]) <--> gw <--> hub
    hub <--> nodeA["node A"]
    hub <--> nodeB["node B"]
    subgraph loadtest["부하 테스트"]
        prometheus["Prometheus"] --> controller["컨트롤러"]
        bots["봇 발생기"]
    end
    bots <--> gw
    controller -->|"TCP (관리자용 경로)"| hub
```

- `gw`: 클라이언트가 UDP로 붙는 상태 없는 단일 진입점이며, 클라이언트와 `hub` 사이의 메시지를 중계한다.
- `hub`: entity table과 구역 배치를 보유하고, `node`의 `Update`를 대상 `node`와 관심 범위 안 클라이언트에 라우팅하며 분할·병합·이양을 조율한다.
- `node`: 직사각형 구역 하나를 맡아 50 ms sim tick마다 시뮬레이션을 진행하며, 다른 `node`와 직접 통신하지 않는다.
- 컨트롤러: 구역 배치와 구역별 entity 수를 모니터링해 `hub`의 TCP 경로로 분할·병합을 요청한다.

| 디렉터리 | 내용 |
| --- | --- |
| `src/` | 월드 계층: `gw`·`hub`·컨트롤러 바이너리와 `node`·클라이언트 공통 네트워크·시계·월드 뷰 모듈 |
| `game/` | 게임 계층(`x2-game`): sim tick 규칙, `node`·봇 바이너리, 맵 생성기 |
| `client/x2-visualizer/` | Unity 클라이언트 (`Prediction.cs`, Rust FFI 연동) |
| `tools/protogen/` | Protobuf 메시지 스키마와 Rust(`encode_head` 포함)·C# 코드 생성기 |
| `config/`, `deploy/`, `loadtest/`, `monitoring/` | 로컬 설정, 배포, 격리 부하 테스트, 로컬 지표 |

### 핵심 시나리오 1 · 무중단 구역 분할·이양

```mermaid
sequenceDiagram
    participant ctrl as 컨트롤러
    participant hub as hub
    participant old as 옛 소유 node
    participant standby as 대기 node 2개

    standby->>hub: Join (Ordered, 사전 접속 대기)
    ctrl->>hub: Split(zone) (TCP, 구역별 entity 수 기준 초과)
    Note over hub: entity 위치 분산 큰 축 중앙값으로 분할선 계산 · 생길 구역 배정
    hub->>standby: Welcome (Large, 새 구역 범위·halo 폭·초기 상태)
    standby-->>hub: Large 수신 완료 + Probe RTT 회신
    Note over hub: 최대 RTT 기준 미래 전환 tick 번호 T 확정
    hub->>old: ZoneOwner(from_tick = T, Ordered)
    hub->>standby: ZoneOwner(from_tick = T, Ordered)
    Note over old,standby: T-1까지 옛 소유 node 처리 후 종료<br/> T부터 새 소유 node 둘이 무중단 이양
```

### 핵심 시나리오 2 · 접속·시계 동기화·sim tick loop

```mermaid
sequenceDiagram
    participant client as 클라이언트
    participant gw as gw
    participant hub as hub
    participant node as 권한 node

    client->>gw: request / challenge / response / accept (UDP handshake)
    gw->>client: Map (Large, 맵·이동 규칙 즉시 전송)
    client->>gw: TimeSync (Unreliable)
    gw->>hub: FromClient(TimeSync)
    hub-->>gw: ToClient(TimeSyncReply)
    gw-->>client: TimeSyncReply (hub 시계 동기화 후 Spawn)
    loop 매 로직 tick / sim tick (50 ms)
        client->>gw: Input(tick) (Unreliable) + 로컬 클라이언트 예측
        gw->>hub: FromClient(Input)
        hub->>node: Input
        node->>hub: Update(tick, 위치, 게임 상태)
        Note over hub: entity table 갱신 · 격자 칸 색인으로 관심 범위 클라이언트 선별
        hub->>gw: ToClients(수신 목록, EntityState)
        gw->>client: EntityState (Unreliable)
        Note over client: 같은 tick 번호의 예측 위치와 비교해 오차 시 조정
    end
```

### 자체 UDP 링크

모든 게임 경로(클라이언트↔`gw`, `gw`↔`hub`, `hub`↔`node`)는 메시지 성격별로 전달 보장을 고르고 TCP head-of-line blocking을 피하기 위해 자체 UDP 링크를 쓴다. 상세 설계는 [자체 UDP 링크](docs/specs/udp-link/README.md)에, 실측 성능과 트러블슈팅 수치는 [벤치마크·트러블슈팅](docs/benchmarks/README.md)에 정리했다.

| 축 | 내용 |
| --- | --- |
| 무상태 4단계 handshake·검증 | `Request` → `Challenge` → `Response` → `Accept` 무상태 검증, 1,024 B 고정 패딩 증폭 방지, `PROTOCOL_ID` CRC32·`token` 검사, `gw`의 `max_peers` 상한 |
| 5채널 → 3개 독립 파이프라인 | `DataLink`(`Ordered`·`Unordered`·`Unreliable`), `LargeLink`(`Large`, 최대 1 MiB), `FragmentLink`(`Fragment`, 최대 4 KiB)로 `seq`·ACK 공간을 분리해 대용량 전송이 일반 신뢰 패킷의 ACK 창을 밀어내지 않게 함 |
| 송수신 경로 최적화 | 배치 flush·선택적 `flush`, 엔벨로프 헤드 분리(`encode_head`), `send_many` 일괄 전달, Linux `sendmmsg`·`recvmmsg`, 4 MiB 수신 버퍼 |

## 로컬 실행 및 테스트 환경

### 로컬 직접 실행

Rust 툴체인과 [process-compose](https://f1bonacc1.github.io/process-compose/)가 설치되어 있으면 Unity 없이 로컬에서 서버를 실행할 수 있다.

```sh
# 1. hub·gw·node 4개 빌드 및 실행 (TUI 빠져나오기는 F10, 종료는 process-compose down)
process-compose up

# 2. 다른 터미널에서 봇 8개를 4번 사냥터로 보내 이동·공격·경험치 획득 확인
cargo run -p x2-game --bin bots -- 127.0.0.1:9003 8 4

# (선택) 대화형 명령 검증 클라이언트 및 전체 테스트 실행
cargo run --example gw_client
cargo test --workspace
```

세부 설정은 [로컬 실행 가이드](docs/guide/process-compose.md)를, Unity 클라이언트 실행과 Rust 네이티브 플러그인 빌드는 [클라이언트 빌드 가이드](docs/guide/client-build.md)를 따른다.

### 성능 측정 및 부하 테스트 환경

- **로컬 격리 부하 테스트 ([loadtest/README.md](loadtest/README.md))**: Linux 컨테이너(Docker Compose)로 `hub`·`gw`·`node`별 CPU·메모리를 제한하고, Prometheus·Grafana와 `loadtest/lt.py`로 자동 분할·병합 및 최대 수량 시나리오를 판정한다(러너 단위 테스트: `python3 -m unittest discover -s loadtest/tests`).
- **실측 벤치마크·트러블슈팅 ([docs/benchmarks/README.md](docs/benchmarks/README.md))**: 로컬 측정 결과와 OCI 도쿄 인스턴스 UDP 실측 결과, 과부하·시계 드리프트 트러블슈팅 등을 기록한 문서이다.

## 기술 스택

| 구분 | 사용 기술 |
| --- | --- |
| 서버(`gw`·`hub`·`node`·컨트롤러) | Rust 2024, tokio |
| 네트워크 | 자체 UDP 링크, Protobuf(`prost`, `tools/protogen`이 Rust·C# 코드 생성) |
| 클라이언트 | Unity 6, Rust 네이티브 플러그인(`src/ffi.rs`)이 클라이언트 세션(`src/client.rs`) 공유 |
| 설정·실행·배포 | TOML, process-compose, systemd, GitHub Actions, Tailscale |
| 관측·부하 테스트 | tracing, metrics(Prometheus exporter), Grafana Alloy / Grafana, Docker Compose, Python(`loadtest/lt.py`) |

## 작업별 문서

| 문서 | 용도 |
| --- | --- |
| [로컬 실행](docs/guide/process-compose.md) | 처음 작업 환경을 준비할 때, 로컬에서 서버를 띄울 때 |
| [클라이언트 빌드](docs/guide/client-build.md) | 네이티브 플러그인을 바꿨을 때, macOS 앱을 만들 때 |
| [클라이언트 HTTP 조작](docs/guide/agent-control-api.md) | 화면 대신 요청으로 로그인·이동·상태 확인을 할 때 |
| [부하 테스트](loadtest/README.md) | 컨테이너로 분할/병합을 테스트할 때 |
| [벤치마크·트러블슈팅](docs/benchmarks/README.md) | 성능 개선 수치와 트러블슈팅 기록을 볼 때 |
| [배포](docs/guide/deploy.md) | 운영 호스트에 배포할 때, 운영 TUI에 붙을 때 |
| [모니터링](docs/guide/monitoring.md) | 운영 로그·지표를 볼 때, 로컬 지표 화면을 띄울 때 |
| [호스트 로그](deploy/JOURNALD.md) | 운영 호스트에서 서비스 로그를 직접 볼 때 |
| [자체 UDP 링크](docs/specs/udp-link/README.md) | UDP 링크 구조·파이프라인·와이어 포맷·지표를 볼 때 |
| [메시지 스키마](docs/adr/0003-protobuf-messages.md) | 메시지를 더하거나 패킷 송신 코드를 바꿀 때 |
| [용어](GLOSSARY.md), [설계 결정](docs/adr/) | 용어의 뜻이나 설계를 택한 이유를 찾을 때 |
| [작업 규칙](AGENTS.md) | 에이전트의 작업 진행·검증·보고 규칙을 볼 때 |

## 사용한 에셋

- 스프라이트(`Assets/Tiles`, `Assets/Characters`, `Assets/Creatures`, `Assets/Effects`)와 공격·피격 효과음(`Assets/Audio/Slash.wav`, `Assets/Audio/Hit1.wav`): Pixel-Boy와 AAA의 [Ninja Adventure pack](https://pixel-boy.itch.io/ninja-adventure-asset-pack), CC0.
  - 몬스터 그림은 팩의 `Actor/Monster`에서 가져왔다. 근접은 Snake, 원거리는 Eye, 범위는 Bear다.
  - 월드 보스 그림은 팩의 `Actor/Boss/GiantFrog`에서 가져왔다.
- UI 글꼴 Galmuri11: [SIL OFL 1.1](client/x2-visualizer/Assets/UI/Galmuri/LICENSE.txt).

## 라이선스

MIT 라이선스([LICENSE](LICENSE))를 따른다.
