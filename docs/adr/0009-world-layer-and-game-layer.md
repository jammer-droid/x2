# 월드 계층은 id, tick, 위치만 알고 게임 상태는 bytes로 나른다

Status: amended by 0015, 0016, 0022, 0027, 0031

구역·권한·tick 번호·전달을 맡는 월드 계층과, entity 정의와 sim tick 로직을 맡는 게임 계층을 분리한다. 월드 계층은 권한 판정에 필요한 `id`·`tick`·위치(+닉네임 [0027](0027-nicknames-are-known-to-the-world-layer-and-the-hub-checks-them.md))만 알고, 나머지 게임 상태는 풀지 않는 `bytes`로 나른다. 게임은 `Game` trait으로 꽂는다.

초기 결정 중 모듈 분리, x 전용 띠, 전체 브로드캐스트는 각각 crate 분리([0015](0015-game-layer-is-its-own-crate-and-owns-the-node-binary.md)), x·y 직사각형([0016](0016-zones-are-rectangles-in-x-and-y.md)), node halo 수신자 선택([0022](0022-node-holds-its-zone-and-halo-and-hub-picks-the-receivers.md)), 클라이언트 관심 범위([0031](0031-clients-get-game-state-in-their-interest-range-and-hub-picks-the-receivers.md))로 보완됐다.

## Considered Options

- 구역 수 N만 지정해 균등 분할: hub 샤딩 시 hub별 담당 구역 목록을 표현할 수 없다.

## Consequences

- `Update`는 월드 계층 엔벨로프(`id`, `tick`, `x`, `y`, `bytes state`)이고, 게임 상태 스키마는 게임별 `.proto`에 둔다([0003](0003-protobuf-messages.md)).
- entity id는 구역 정보를 담지 않으며, 권한 node는 위치가 속한 구역의 소유 node로 결정된다.
- 소유 node가 없는 구역의 entity는 멈추며, node가 구역을 맡으면 hub가 `Welcome`(Large)으로 스냅샷을 보내 이어서 실행한다.
