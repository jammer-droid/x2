# x2

여러 node가 월드를 구역으로 나누어 처리하는 게임 서버 + Unity 클라이언트

## 구성

```mermaid
flowchart LR
    client([Unity 클라이언트]) <--> gw <--> hub
    hub <--> nodeA[node A]
    hub <--> nodeB[node B]
    subgraph loadtest[부하 테스트]
        prometheus[Prometheus] --> controller[컨트롤러]
        bots[봇 발생기]
    end
    bots <--> gw
    controller -->|관리자용 경로| hub
```

- `gw`: 클라이언트가 UDP로 연결되는 입구. 클라이언트와 hub 사이의 메시지를 전달한다.
- `hub`: entity table과 게임의 구역을 보관 및 관리한다. node가 보낸 게임 상태를 대상 node에게 보내고, gw를 통해 클라이언트에 복제한다.
- `node`: 구역 하나를 맡아 그 구역의 entity를 시뮬레이션 한다. 시뮬레이션을 위해 halo의 ghost까지 포함한다. 다른 node와 직접 통신하지 않고, hub를 거쳐 통신을 진행한다.
- 컨트롤러: 부하 테스트에서 사용한다. 구역 배치와 구역별 entity 수를 보고 hub의 관리자용 경로로 분할/병합을 요청한다.

| 디렉터리 | 내용 |
|---|---|
| `src/` | 월드 계층: gw·hub·컨트롤러 바이너리와 node가 쓰는 공통 부분 |
| `game/` | 게임 계층(`x2-game`): entity가 sim tick마다 할 일을 정하고, node 바이너리와 맵을 만든다 |
| `client/x2-visualizer/` | Unity 클라이언트 |
| `tools/protogen/` | 메시지 스키마와 Rust·C# 코드 생성기 |
| `config/`, `deploy/`, `loadtest/`, `monitoring/` | 로컬 설정, 배포, 부하 테스트, 로컬 지표 |

## 기술 스택

| 영역 | 사용 기술 |
|---|---|
| 서버(gw·hub·node·컨트롤러) | Rust 2024, tokio |
| 통신 | 자체 UDP 링크([ADR 0001](docs/adr/0001-udp-only-game-links.md)), Protobuf(prost, `tools/protogen`이 Rust·C# 코드 생성) |
| 클라이언트 | Unity 6(URP, Input System), Rust 네이티브 플러그인(`src/ffi.rs`)이 클라이언트 세션(`src/client.rs`) 사용 |
| 설정 | TOML |
| 실행·배포 | process-compose, systemd, GitHub Actions, Tailscale |
| 관측 | tracing, metrics(Prometheus exporter), Grafana Alloy → Grafana Cloud(Loki·Prometheus) |
| 부하 테스트 | Docker Compose, Python(`loadtest/lt.py`) |

## 배포 전 확인

`release` 브랜치에 push하면 `deploy/hosts/`의 모든 호스트에 서버가 배포되고 `x2`·`alloy` 서비스가 재시작된다. Unity 클라이언트는 배포되지 않는다.

모든 프로세스는 같은 버전으로 실행되어야 한다.([ADR 0011](docs/adr/0011-all-processes-run-one-version.md))

## 작업별 문서

| 문서 | 용도 |
|---|---|
| [로컬 실행](docs/guide/process-compose.md) | 처음 작업 환경을 준비할 때, 로컬에서 서버를 띄울 때 |
| [클라이언트 빌드](docs/guide/client-build.md) | 네이티브 플러그인을 바꿨을 때, macOS 앱을 만들 때 |
| [클라이언트 HTTP 조작](docs/guide/agent-control-api.md) | 화면 대신 요청으로 로그인·이동·상태 확인을 할 때 |
| [부하 테스트](loadtest/README.md) | 컨테이너로 분할/병합을 테스트할 때 |
| [벤치마크·트러블슈팅](docs/benchmarks/README.md) | 성능 개선 수치와 트러블슈팅 기록을 볼 때 |
| [배포](docs/guide/deploy.md) | 운영 호스트에 배포할 때, 운영 TUI에 붙을 때 |
| [모니터링](docs/guide/monitoring.md) | 운영 로그·지표를 볼 때, 로컬 지표 화면을 띄울 때 |
| [호스트 로그](deploy/JOURNALD.md) | 운영 호스트에서 서비스 로그를 직접 볼 때 |
| [메시지 스키마](docs/adr/0003-protobuf-messages.md) | 메시지를 더하거나 패킷 송신 코드를 바꿀 때 |
| [용어](GLOSSARY.md), [설계 결정](docs/adr/) | 용어의 뜻이나 설계를 택한 이유를 찾을 때 |
| [작업 규칙](AGENTS.md) | 에이전트의 작업 진행·검증·보고 규칙을 볼 때 |

## 사용한 에셋

- 스프라이트(`Assets/Tiles`, `Assets/Characters`, `Assets/Creatures`, `Assets/Effects`)와 공격·피격 효과음(`Assets/Audio/Slash.wav`, `Assets/Audio/Hit1.wav`): Pixel-Boy와 AAA의 [Ninja Adventure pack](https://pixel-boy.itch.io/ninja-adventure-asset-pack), CC0.
  - 몬스터 그림은 팩의 `Actor/Monster`에서 가져왔다. 근접은 Snake, 원거리는 Eye, 범위는 Bear다.
  - 월드 보스 그림은 팩의 `Actor/Boss/GiantFrog`에서 가져왔다.
- UI 글꼴 Galmuri11: [SIL OFL 1.1](client/x2-visualizer/Assets/UI/Galmuri/LICENSE.txt).
