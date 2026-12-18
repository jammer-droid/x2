# 게임이 정한 spawn은 hub가 시작할 때 목록 파일에서 읽는다

Status: amended by 0027, 0030

클라이언트 요청 없이 월드가 시작할 때 존재해야 하는 NPC·몬스터를 만들기 위해, 게임 생성 도구가 쓴 spawn 목록 파일(`config/spawns.bin`)을 hub가 시작 시 읽어 요청 클라이언트 없는 `Spawn`으로 대기시킨다. 이후 id 부여와 소유 node 전달은 [0012](0012-client-spawn-hub-owns-id-and-client.md)와 같다. hub는 단일 시작점이므로 node 교체나 구역 분할이 일어나도 초기 NPC가 중복 생성되지 않는다.

클라이언트가 임의 게임 상태(경험치·몬스터 여부 등)를 주입하지 못하도록 hub는 클라이언트 출처 요청에 `from_client`를 강제 표시해 넘기고, 게임은 출처별로 허용 필드만 읽는다.

닉네임·스프라이트 필드는 [0027](0027-nicknames-are-known-to-the-world-layer-and-the-hub-checks-them.md)에서, 실행 중 `step`이 요청하는 spawn/자기 despawn은 [0030](0030-step-requests-spawn-and-self-despawn-through-the-hub.md)에서 확장됐다.

## Considered Options

- node가 구역을 맡을 때 초기 spawn 요청: node 교체 시 같은 NPC가 중복 생성된다([0012](0012-client-spawn-hub-owns-id-and-client.md)).
- 별도 봇 클라이언트 프로세스가 접속해 spawn: 프로세스가 늘고 연결이 끊기면 NPC가 전부 despawn된다.

## Consequences

- 요청 클라이언트가 없는 entity는 클라이언트·gw 연결 종료로 despawn되지 않는다.
- 초기 배치 변경 시 생성 도구를 다시 돌려 `config/spawns.bin`을 함께 커밋·배포하며, hub 재시작 시 목록 위치부터 다시 시작한다.
