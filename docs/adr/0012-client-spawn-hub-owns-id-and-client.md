# spawn은 클라이언트가 요청하고, hub가 id와 spawn한 클라이언트를 기록한다

Status: amended by 0021, 0030

entity는 node 접속 시점이 아니라 spawn 요청으로 생성한다. 클라이언트가 위치를 담아 요청하면 gw는 `FromClient`로 감싸 풀지 않고 넘기고, hub가 entity id와 요청 클라이언트(`gw`, `client`)를 기록한 뒤 해당 구역의 소유 node로 전달해 게임 상태를 만든다. 그 클라이언트나 gw가 끊기면 hub가 entity를 despawn한다. hub가 특정 클라이언트에 보내는 메시지는 `ToClient`로 감싸 gw가 연결 목록 외의 상태를 갖지 않게 한다([0008](0008-scale-out-gw-behind-lb-hub-by-zone-sharding.md)).

게임 초기 spawn 파일은 [0021](0021-game-spawns-come-from-a-file-hub-reads-at-start.md), 실행 중 `step`의 spawn/자기 despawn은 [0030](0030-step-requests-spawn-and-self-despawn-through-the-hub.md)에서 확장됐다.

## Considered Options

- node 접속 시 자기 구역에 spawn: entity가 이동한 뒤 node가 재시작하면 중복 생성된다.
- id에 구역 번호·node id 포함: entity가 구역에 묶이고 재시작한 node의 순번 충돌 위험이 생긴다.
- gw가 클라이언트별 entity 목록 보관: gw에 상태가 생겨 로드밸런서 뒤 수평 확장이 깨지고, gw 장애 시 정리 대상이 유실된다.

## Consequences

- hub는 entity table에 없는 id의 `Update`를 버려 despawn된 entity가 늦은 패킷으로 되살아나지 않게 한다.
- 소유 node가 없는 구역으로 온 spawn은 hub가 대기시켜 소유 node가 정해진 뒤 id를 매기고 넘긴다(hub는 게임 상태를 만들 수 없어 미리 entity table에 올리면 빈 게임 상태가 `Welcome` 스냅샷에 실린다). 이양이 예정된 구역의 spawn은 새 소유 node로 보낸다([0010](0010-zone-handoff-at-a-future-tick.md)).
- id 유일성은 단일 hub 범위이며, hub 샤딩 시 별도 규약을 정한다([0008](0008-scale-out-gw-behind-lb-hub-by-zone-sharding.md)).
