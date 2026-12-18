# 맵 데이터는 생성 도구의 한 목록이 원본이다

Status: active

사냥터 데이터, 순회 경로, 몬스터 종류를 게임 crate 생성 도구의 단일 목록에 두고, 여기서 `config/map.bin`과 `config/spawns.bin`을 함께 생성한다. node는 같은 목록을 코드로 직접 읽고([0017](0017-gw-sends-the-map-file-to-a-client-on-connect.md)), Unity와 봇은 gw가 보낸 맵 파일에서 읽는다. 단일 버전 운영([0011](0011-all-processes-run-one-version.md)) 아래 서버·클라이언트·봇의 맵 데이터가 어긋나지 않게 하기 위함이다.

## Considered Options

- 외부 데이터 파일을 node도 직접 읽기: node 설정과 대기 node 마운트 관리가 늘어난다([0017](0017-gw-sends-the-map-file-to-a-client-on-connect.md)).
- 사냥터를 서버 코드 상수로만 분리 유지: 사냥터 변경마다 Unity와 봇을 따로 수정해야 한다.

## Consequences

- 맵·사냥터 변경 시 생성 도구를 다시 돌려 `config/map.bin`과 `config/spawns.bin`을 함께 커밋한다.
- 몬스터는 사냥터를 목록 순서가 아닌 id로 참조하므로 목록 순서를 바꿔도 대상 사냥터가 바뀌지 않는다.
