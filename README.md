# x2

## 구성

```mermaid
flowchart LR
    client([클라이언트]) <--> gw <--> hub
    hub <--> nodeA[node A]
    hub <--> nodeB[node B]
```

### 서버

`src/`의 `net`(UDP 연결과 채널) 위에서 도는 프로세스들이다.

- `gw`: 클라이언트와 `hub` 사이에서 패킷만 중계한다. 게임 로직과 상태를 갖지 않고, `node`를 모른다.
- `hub`: entity 상태를 보관하고, 구독한 `node`와 클라이언트에게 상태를 복제한다. `entity` 마다 권한을 가진 `node`를 기록한다.
- `node`: `hub`에서 entity를 구독해 시뮬레이션하고, 권한을 가진 entity의 변경만 `hub`에 쓴다. `node`끼리는 직접 통신하지 않는다.

### 클라이언트

- `client/x2-visualizer`: Unity 프로젝트. Rust `net`을 네이티브 플러그인으로 불러 `gw`에 붙고, entity를 화면에 그린다.

### 도구

- `tools/protogen`: 메시지 스키마(`proto/x2.proto`)를 두고, 거기서 서버(Rust)와 클라이언트(C#) 메시지 코드를 생성한다. 서버 빌드와 별개로 `cargo run -p protogen`으로 돌린다([ADR 0003](docs/adr/0003-protobuf-messages.md)).
