# `step`은 entity마다 돌고, tick이 시작할 때의 월드를 읽어 자기 entity만 쓴다

Status: amended by 0014, 0023, 0030

월드 계층은 맡은 구역의 entity마다 `Game::step`을 호출하며, tick 시작 시점의 읽기 전용 월드 뷰(위치 기반 반경 조회 포함)를 넘긴다. `step`은 자기 entity만 수정하므로 권한 node만 entity를 쓴다는 규칙([0010](0010-zone-handoff-at-a-future-tick.md))과 순회 순서 독립성이 유지된다. spawn 요청 내용(`bytes`)과 entity 종류 역시 게임 상태 안에 두고 월드 계층은 풀지 않는다([0009](0009-world-layer-and-game-layer.md)).

클라이언트 입력 경로는 [0014](0014-input-is-direction-state-sent-every-tick.md)·[0018](0018-input-carries-its-tick-and-overlaps-recent-ticks.md)에서, 공격·피해 같은 1회성 상호작용은 [0023](0023-one-time-events-go-as-entity-messages-and-results-spread-in-game-state.md)의 entity 메시지로, 실행 중 spawn·자기 despawn 출력(`StepOutput`)은 [0030](0030-step-requests-spawn-and-self-despawn-through-the-hub.md)에서 보완됐다.

## Considered Options

- 구역 단위 `step`(전체 entity를 게임에 한꺼번에 전달): 게임마다 순회와 공간 조회를 중복 구현하게 된다.
- 전투·AI 공용 중간 계층 신설: 게임이 하나일 때 경계를 추측으로 나누면 불필요한 추상화가 된다.

## Consequences

- `step` 순회 순서가 시뮬레이션 결과를 바꾸지 않는다.
- 경계 너머 entity 상태는 ghost 전파([0022](0022-node-holds-its-zone-and-halo-and-hub-picks-the-receivers.md))만큼 지연되므로, 지속 효과는 월드 뷰 읽기로 처리하되 1회성 사건은 entity 메시지를 쓴다([0023](0023-one-time-events-go-as-entity-messages-and-results-spread-in-game-state.md)).
- `step` 비용은 구역 entity 수와 반경 조회 밀집도에 비례하므로 구역 분할이 sim tick 처리 시간을 줄인다.
