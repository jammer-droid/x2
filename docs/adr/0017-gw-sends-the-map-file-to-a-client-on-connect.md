# 맵은 파일이고, gw가 붙는 클라이언트에 보낸다

Status: amended by 0028

클라이언트는 맵을 내장하지 않고 접속 시 서버에서 받는다. 게임 crate 생성 도구가 만든 맵 파일을 gw가 시작 시 읽어 두고, 클라이언트가 붙으면 `Map`(Large)으로 즉시 보낸다. 맵은 접속마다 동일한 정적 데이터이므로 hub를 거치지 않고 gw에서 바로 내려보낸다. 월드 계층(hub·gw)은 `Map.content`를 풀지 않는다([0009](0009-world-layer-and-game-layer.md)).

사냥터·순회 경로·몬스터 종류까지 생성 도구의 단일 목록을 원본으로 통합한 결정은 [0028](0028-map-data-has-one-source-list-in-the-map-generator.md)을 따른다.

## Considered Options

- hub가 맵 파일을 읽어 클라이언트 요청에 응답: 별도 요청 메시지가 늘고 접속마다 맵이 hub↔gw 구간을 지난다.
- node가 시작 시 생성해 hub로 업로드: node 접속 전에는 맵이 없고 전달 경로가 복잡해진다.

## Consequences

- 맵 파일 크기는 Large 채널 상한 안이어야 하며, 맵 변경 시 생성 파일(`config/map.bin`)을 함께 커밋·배포한다.
- 클라이언트 예측에 필요한 맵 크기·걸음 속도·sim tick·몸 크기도 맵에 함께 실어 클라이언트가 서버 상수를 중복 관리하지 않게 한다.
- node는 파일을 마운트하지 않고 시작 시 같은 생성 코드로 맵을 만들며, 단일 버전 규칙([0011](0011-all-processes-run-one-version.md))과 테스트로 파일과의 일치를 보장한다.
