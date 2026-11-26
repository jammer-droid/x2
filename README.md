# x2

## 구성

```mermaid
flowchart LR
    client([클라이언트]) <--> gw <--> hub
    hub <--> nodeA[node A]
    hub <--> nodeB[node B]
```

- `gw`: 클라이언트와 `hub` 사이에서 패킷만 중계한다. 게임 로직과 상태를 갖지 않고, `node`를 모른다.
- `hub`: entity 상태를 보관하고, 구독한 `node`와 클라이언트에게 상태를 복제한다. `entity` 마다 권한을 가진 `node`를 기록한다.
- `node`: `hub`에서 entity를 구독해 시뮬레이션하고, 권한을 가진 entity의 변경만 `hub`에 쓴다. `node`끼리는 직접 통신하지 않는다.