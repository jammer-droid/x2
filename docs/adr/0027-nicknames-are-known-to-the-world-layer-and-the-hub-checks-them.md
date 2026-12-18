# 닉네임은 월드 계층이 알고, hub가 겹침을 검사한다

Status: active

닉네임은 접속한 플레이어와 살아 있는 NPC 전체에서 중복되지 않아야 한다. 월드 전체 entity를 보는 곳은 hub뿐이므로(gw는 상태가 없고 [0008](0008-scale-out-gw-behind-lb-hub-by-zone-sharding.md), node는 구역+halo만 안다 [0022](0022-node-holds-its-zone-and-halo-and-hub-picks-the-receivers.md)), 닉네임을 게임 상태(`Spawn.content`)가 아닌 월드 계층 `Spawn.nickname`에 싣고 hub가 길이·공백·중복을 검사해 위반 시 `SpawnRejected`로 거절한다. 월드 계층이 entity에 대해 아는 필드에 닉네임이 추가된다([0009](0009-world-layer-and-game-layer.md)).

## Considered Options

- `Spawn.content` 안에만 보관: hub가 내용을 풀지 않고 node는 전역 시야가 없어 중복을 검사할 곳이 없다.
- 중복 허용: 화면에서 같은 닉네임의 플레이어를 구별할 수 없다.

## Consequences

- 초기 spawn 목록([0021](0021-game-spawns-come-from-a-file-hub-reads-at-start.md))의 NPC 닉네임도 hub 시작 시 등록하며, despawn 시 해제한다.
- 검사 통과 후 소유 node가 닉네임을 게임 상태에 실어 전파하므로 길이 상한이 매 tick 전송 크기를 제한한다.
- 클라이언트 `Spawn`에서 게임이 읽는 항목에 캐릭터 스프라이트 번호가 추가되며([0021](0021-game-spawns-come-from-a-file-hub-reads-at-start.md)), 클라이언트 그림 목록 순서라 게임은 값을 별도 검사하지 않는다.
