# ADR Index

탐색할 영역의 현행 ADR만 골라 읽는다. `amended by`가 있는 항목은 뒤의 ADR과 함께 보고, `planned`는 미구현 계획(연관 이슈에서 구현 예정), `deferred`는 현재 쓰지 않는 설계다.

| 번호 | 상태 | 현행 결정 요약 | 선행·연관 |
| -- | -- | -- | -- |
| [0001](0001-udp-only-game-links.md) | active | 게임 경로(클라이언트↔gw↔hub↔node)는 UDP만 쓰고 신뢰 계층을 직접 둔다 | — |
| [0002](0002-net-common-interface.md) | active | `net`은 공통 인터페이스(`Event`, `PeerSender`, `Channel`)와 TCP/UDP 구현으로 나눈다 | 0001, 0004, 0010 |
| [0003](0003-protobuf-messages.md) | active | 앱 메시지는 계층별 `.proto`로 정의하고 생성된 Rust·C# 코드를 커밋한다 | 0009, 0011 |
| [0004](0004-udp-links.md) | active | UDP 연결 하나를 `DataLink`·`LargeLink`·`FragmentLink` 세 파이프라인으로 나눈다 | 0002 |
| [0005](0005-stateless-handshake.md) | active | UDP 연결은 서버 상태 없는 challenge 4단계로 맺는다 | 0007, 0035 (planned) |
| [0006](0006-hub-clock-tick-sync.md) | amended by 0019 | node가 `TimeSync`로 hub 시계에 tick 번호와 위상을 맞춘다 | — |
| [0007](0007-vcn-game-links-gw-on-public-subnet.md) | active | hub·gw·node를 단일 호스트에 두고 loopback 격리·gw UDP 9003 단일 진입·Tailscale 사설 접속을 유지하며, 공개 경로는 0035 이후 앞단으로 연다 | 0008, 0031, 0035 (planned) |
| [0008](0008-scale-out-gw-behind-lb-hub-by-zone-sharding.md) | active | gw는 로드밸런서 뒤로 늘리고, hub는 구역 샤딩으로 늘린다 | 0009, 0010 |
| [0009](0009-world-layer-and-game-layer.md) | amended by 0015, 0016, 0022, 0027, 0031 | 월드 계층은 id·tick·위치(+닉네임 0027)만 알고 게임 상태는 `bytes`로 나른다 | — |
| [0010](0010-zone-handoff-at-a-future-tick.md) | amended by 0020, 0024 | 구역 이양은 미래 tick 번호에서 구역 단위로 한다 | 0002, 0006 |
| [0011](0011-all-processes-run-one-version.md) | active | 모든 프로세스와 클라이언트는 같은 버전으로 돌고 버전 호환을 두지 않는다 | 0003 |
| [0012](0012-client-spawn-hub-owns-id-and-client.md) | amended by 0021, 0030 | spawn은 hub가 id와 소유 클라이언트를 기록하고, gw는 payload를 풀지 않는다 | 0008, 0010 |
| [0013](0013-game-step-per-entity-writes-only-itself.md) | amended by 0014, 0023, 0030 | `step`은 entity마다 tick 시작 월드 뷰를 읽고 자기 entity만 쓴다 | 0009, 0022 |
| [0014](0014-input-is-direction-state-sent-every-tick.md) | amended by 0018 | 입력은 방향 상태이며 매 sim tick Unreliable로 보낸다 | 0012, 0023 |
| [0015](0015-game-layer-is-its-own-crate-and-owns-the-node-binary.md) | active | 게임 계층은 별도 crate(`x2-game`)이고 `node` 바이너리를 소유한다 | 0009 |
| [0016](0016-zones-are-rectangles-in-x-and-y.md) | active | 구역은 x·y 범위를 가진 직사각형이다 | 0009, 0020 |
| [0017](0017-gw-sends-the-map-file-to-a-client-on-connect.md) | amended by 0028 | 맵은 생성 파일이고, gw가 접속 시 클라이언트에 보낸다 | 0009, 0011 |
| [0018](0018-input-carries-its-tick-and-overlaps-recent-ticks.md) | active | 입력에 tick 번호를 붙여 그 tick에 적용하고 최근 tick 내용을 겹쳐 싣는다 | 0014, 0019 |
| [0019](0019-client-syncs-to-hub-clock-through-gw.md) | active | 클라이언트도 gw를 거쳐 hub 시계에 맞춘다 | 0006, 0018 |
| [0020](0020-zone-layout-changes-at-one-tick-and-new-zones-take-new-nodes.md) | amended by 0024 | 분할·병합·교체를 미래 tick 하나에서 새 node로 바꾸는 절차 하나로 통합한다 | 0010, 0016 |
| [0021](0021-game-spawns-come-from-a-file-hub-reads-at-start.md) | amended by 0027, 0030 | 게임 초기 spawn은 hub 시작 시 파일에서 읽고, 클라이언트 요청은 `from_client`로 가른다 | 0012 |
| [0022](0022-node-holds-its-zone-and-halo-and-hub-picks-the-receivers.md) | amended by 0031 | node는 맡은 구역+halo만 들고, 받을 node는 hub가 고른다 | 0009, 0013 |
| [0023](0023-one-time-events-go-as-entity-messages-and-results-spread-in-game-state.md) | active | 1회성 사건은 Unordered entity 메시지로 보내고 결과는 게임 상태로 퍼뜨린다 | 0006, 0013 |
| [0024](0024-zone-change-requests-use-a-private-tcp-entrance.md) | amended by 0025 | 구역 변경 요청은 hub 사설 TCP 입구에서만 받고, 대기 node에 구역을 배정한다 | 0010, 0020 |
| [0025](0025-hub-fills-standby-nodes-through-process-compose.md) | active | 대기 node는 hub가 process-compose(부하 시험은 Docker)로 채우고, 넘긴 node는 끝난다 | 0024, 0026 |
| [0026](0026-nomad-places-dispatched-nodes.md) | deferred | 여러 호스트의 대기 node는 Nomad batch job으로 배치한다(현재 미사용) | 0025 |
| [0027](0027-nicknames-are-known-to-the-world-layer-and-the-hub-checks-them.md) | active | 닉네임은 월드 계층이 알고 hub가 겹침과 길이를 검사한다 | 0009, 0021 |
| [0028](0028-map-data-has-one-source-list-in-the-map-generator.md) | active | 사냥터·순회 경로·몬스터 종류는 맵 생성 도구의 한 목록이 원본이다 | 0017 |
| [0029](0029-game-layer-splits-modules-by-capability-not-entity-kind.md) | active | 게임 계층은 entity 종류가 아니라 능력별 모듈(`movement`·`combat`·`behavior`)로 나눈다 | — |
| [0030](0030-step-requests-spawn-and-self-despawn-through-the-hub.md) | active | `step`은 hub에 실행 중 spawn과 자기 despawn을 요청한다 | 0012, 0013, 0021 |
| [0031](0031-clients-get-game-state-in-their-interest-range-and-hub-picks-the-receivers.md) | active | 클라이언트는 관심 범위와 자기가 spawn한 entity만 받고, 수신자는 hub가 고른다 | 0009, 0022, 0024 |
| [0032](0032-characters-block-each-other-with-one-step-margin-and-only-separate-when-overlapped.md) | amended by 0033 | 캐릭터는 상대 한 걸음 여유를 두고 서로 막고, 겹친 뒤에는 멀어지는 걸음만 걷는다 | 0013 |
| [0033](0033-respawning-monsters-wait-dead-for-a-free-spot-and-players-respawn-spread-over-the-start-village.md) | active | 되살아나는 몬스터는 빈자리까지 죽은 채 기다리고, 플레이어는 시작 마을에 흩어져 되살아난다 | 0022, 0032 |
| [0034](0034-dotnet-backend-with-supabase-auth.md) | planned (X2-285) | 백엔드는 같은 repo의 ASP.NET Core로 두고, 인증과 계정 저장은 Supabase를 쓴다 | 0011, 0027 |
| [0035](0035-unified-aead-and-stateless-connect-token-handshake.md) | planned (X2-285) | 모든 UDP 링크를 Connect Token 기반 AEAD 단일 경로로 통일하고 stateless challenge를 유지한다 | 0005, 0034 |
