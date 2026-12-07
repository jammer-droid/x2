# 게임이 정한 spawn은 hub가 시작할 때 목록 파일에서 읽는다

NPC는 클라이언트 없이 생긴다. 0012의 spawn은 클라이언트의 요청으로만 일어난다. 그래서 게임 crate의 생성 도구(`cargo run --bin map`)가 spawn 목록 파일 `config/spawns.bin`을 쓰고, hub가 시작할 때 읽어 요청한 클라이언트가 없는 spawn 요청으로 쥔다. 그 뒤는 0012 그대로다. 구역의 소유 node가 정해지면 id를 매겨 넘기고, 소유 node가 게임 상태를 만든다. hub는 하나이고 한 번 뜨므로 node를 교체하거나 구역을 나눠도 같은 NPC가 다시 생기지 않는다.

목록의 항목은 `Spawn`이고, 위치와 게임이 정한 내용(`content`)을 싣는다. hub는 내용을 풀지 않고 소유 node에 넘긴다(0013). 요청한 클라이언트가 없는 entity는 클라이언트나 gw가 끊겨도 despawn하지 않고, `Spawned`도 보내지 않는다.

클라이언트의 `Spawn`은 게임 상태를 정하지 못한다. hub는 요청한 클라이언트가 있으면 `from_client`를 켜서 넘기고(클라이언트가 적은 값은 덮어쓴다), 게임은 출처마다 받을 내용을 정한다. visualizer는 클라이언트의 요청이면 내용을 보지 않고 플레이어를 만든다. 0023의 `from_client`와 같은 까닭이다. 클라이언트가 경험치나 몬스터 여부를 적어 넣지 못한다.

## Considered Options

- node가 구역을 맡을 때 요청하기: node를 교체하면 같은 NPC를 또 만든다(0012가 버린 이유와 같다).
- 클라이언트처럼 gw에 붙는 프로세스가 요청하기: 프로세스가 하나 늘고, 그것이 끊기면 NPC가 모두 despawn된다.

## Consequences

- hub 설정에 `spawns`가 없으면 읽지 않는다. loadtest의 hub는 읽지 않는다.
- NPC를 바꾸면 생성 도구를 다시 돌려 `config/spawns.bin`을 함께 커밋한다. `ship.sh`가 그 파일을 호스트에 설치한다.
- hub를 다시 띄우면 NPC는 목록의 자리에서 다시 시작한다.
- 게임 도중에 일어나는 spawn과 despawn은 이 길로 하지 못한다. 죽은 몬스터는 despawn하지 않고 같은 entity가 사냥터 안에서 되살아나므로 그 길이 들지 않는다. node가 hub에 요청하는 길은 그것이 드는 기능이 생길 때 만든다.
