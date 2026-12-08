# x2

여러 node가 월드를 구역으로 나누어 맡는 게임 서버와, 거기에 붙는 Unity 클라이언트.

## 구성

```mermaid
flowchart LR
    client([Unity 클라이언트]) <--> gw <--> hub
    hub <--> nodeA[node A]
    hub <--> nodeB[node B]
    subgraph loadtest[부하 시험]
        prometheus[Prometheus] --> controller[컨트롤러]
    end
    controller -->|운영자 입구| hub
```

- `gw`: 클라이언트가 UDP로 붙는 입구. 클라이언트와 hub 사이의 메시지를 전달한다.
- `hub`: entity table과 구역 배치를 보관하고, node가 보낸 상태를 받을 node를 골라 넘기고 gw를 거쳐 클라이언트에 복제한다.
- `node`: 구역 하나를 맡아 그 구역의 entity를 움직이고, halo의 ghost를 받아 둔다. 다른 node와는 hub를 거쳐서만 주고받는다.
- 컨트롤러: 부하 시험에서만 띄운다. 구역 배치와 구역별 entity 수를 보고 hub의 운영자 입구로 분할·병합을 요청한다.

| 디렉터리 | 내용 |
|---|---|
| `src/` | 월드 계층: gw·hub·컨트롤러 바이너리와 node가 쓰는 공통 부분 |
| `game/` | 게임 계층(`x2-game`): entity가 sim tick마다 할 일을 정하고, node 바이너리와 맵을 만든다 |
| `client/x2-visualizer/` | Unity 클라이언트 |
| `tools/protogen/` | 메시지 스키마와 Rust·C# 코드 생성기 |
| `config/`, `deploy/`, `loadtest/`, `monitoring/` | 로컬 설정, 운영 배포, 부하 시험, 로컬 지표 |

## 운영 배포 전 확인

`release` 브랜치에 push하면 `deploy/hosts/`의 모든 호스트에 서버가 배포되고 `x2`·`alloy` 서비스가 재시작된다. Unity 클라이언트는 배포되지 않는다. 모든 프로세스가 같은 버전으로 돌아야 하므로([ADR 0011](docs/adr/0011-all-processes-run-one-version.md)) 메시지를 바꿨다면 클라이언트도 새로 빌드한다.

## 작업별 문서

| 문서 | 언제 보는가 |
|---|---|
| [로컬 실행](docs/guide/process-compose.md) | 처음 작업 환경을 준비할 때, 로컬에서 서버를 띄울 때 |
| [클라이언트 빌드](docs/guide/client-build.md) | 네이티브 플러그인을 바꿨을 때, macOS 앱을 만들 때 |
| [클라이언트 HTTP 조작](docs/guide/agent-control-api.md) | 화면 대신 요청으로 로그인·이동·상태 확인을 할 때 |
| [부하 시험](loadtest/README.md) | 컨테이너로 분할·병합을 시험할 때, Nomad 배치를 확인할 때 |
| [운영 배포](docs/guide/deploy.md) | 운영 호스트에 배포할 때, 운영 TUI에 붙을 때 |
| [모니터링](docs/guide/monitoring.md), [운영 Grafana](https://x2.grafana.net/) | 운영 로그·지표를 볼 때, 로컬 지표 화면을 띄울 때 |
| [호스트 로그](deploy/JOURNALD.md) | 운영 호스트에서 서비스 로그를 직접 볼 때 |
| [메시지 스키마](docs/adr/0003-protobuf-messages.md), [코딩 기준](CODING_STANDARDS.md) | 메시지를 더하거나 패킷 송신 코드를 바꿀 때 |
| [용어](GLOSSARY.md), [설계 결정](docs/adr/) | 용어의 뜻이나 설계를 택한 이유를 찾을 때 |
| [작업 규칙](AGENTS.md) | 에이전트의 작업 진행·검증·보고 규칙을 볼 때 |

## 자산 고지

- 스프라이트(`Assets/Tiles`, `Assets/Characters`, `Assets/Creatures`, `Assets/Effects`)와 공격·피격 효과음(`Assets/Audio/Slash.wav`, `Assets/Audio/Hit1.wav`): Pixel-Boy와 AAA의 [Ninja Adventure pack](https://pixel-boy.itch.io/ninja-adventure-asset-pack), CC0.
- UI 글꼴 Galmuri11: [SIL OFL 1.1](client/x2-visualizer/Assets/UI/Galmuri/LICENSE.txt).
