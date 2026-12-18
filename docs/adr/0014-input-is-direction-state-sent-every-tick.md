# 입력은 방향 상태이고, 클라이언트가 sim tick 간격으로 권한 node에 보낸다

Status: amended by 0018

플레이어 이동 입력은 1회성 사건이 아니라 현재 누르고 있는 방향 상태다. 클라이언트는 멈춰 있을 때도 sim tick 간격으로 방향을 Unreliable로 보내고, gw는 풀지 않고 넘기며([0012](0012-client-spawn-hub-owns-id-and-client.md)), hub는 해당 플레이어를 spawn한 클라이언트의 입력만 권한 node로 전달한다. 방향은 플레이어의 게임 상태에 저장돼 구역 이동이나 이양([0010](0010-zone-handoff-at-a-future-tick.md)) 뒤에도 새 권한 node가 이어 걷는다.

초기 결정의 "`seq` 기반 최신 입력 1개 적용"은 클라이언트 예측·조정을 위해 [0018](0018-input-carries-its-tick-and-overlaps-recent-ticks.md)의 tick 번호 지정과 최근 tick 겹쳐 싣기로 대체됐다.

## Considered Options

- 방향 변경 시에만 Ordered로 전송: 구역 경계 이동 순간 옛 권한 node에 닿은 정지 입력이 버려지면 플레이어가 계속 걷게 된다.
- 클릭 이동(목표 지점 1회 전송): 서버는 단순하지만 직접 이동 조작감을 만족하지 못한다.

## Consequences

- 입력 손실이나 옛 권한 node 전달은 다음 sim tick 입력이 메우므로 재전송이나 hub 입력 보관이 없다.
- 공격처럼 한 번 누름이 정확히 한 번 일어나야 하는 조작은 입력이 아니라 entity 메시지로 보낸다([0023](0023-one-time-events-go-as-entity-messages-and-results-spread-in-game-state.md)).
