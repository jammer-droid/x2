# 입력은 tick 번호를 붙여 그 tick에 적용하고, 최근 tick들의 내용을 겹쳐 싣는다

Status: active

클라이언트 예측과 조정을 하려면 클라이언트가 예측한 걸음과 서버 `Update.tick`을 같은 tick 번호로 대조할 수 있어야 한다. [0014](0014-input-is-direction-state-sent-every-tick.md)의 최신 입력 1개 적용(`seq`) 방식을 대체해, 클라이언트는 hub 시계([0019](0019-client-syncs-to-hub-clock-through-gw.md))보다 몇 tick 앞선 로직 tick마다 그 번호를 붙인 입력을 Unreliable로 보내고 최근 몇 tick의 내용을 함께 겹쳐 싣는다. hub는 입력 tick 번호 시점의 권한 node로 넘기고, 권한 node는 미래 입력을 tick별로 보관했다가 해당 tick 시작에 적용한다(없으면 직전 방향 유지).

## Considered Options

- [0014](0014-input-is-direction-state-sent-every-tick.md)처럼 최신 입력 1개만 사용: 도착 지터로 tick당 0개·2개가 닿아 예측과 서버 걸음 수가 어긋난다.
- 누락 입력을 Ordered로 재전송: 재전송 도착 시점에는 이미 해당 tick이 지나 있다.
- 클라이언트가 위치·목표를 직접 전송: 순간이동·속도 조작이 가능해져 서버는 방향 입력만 받는다.

## Consequences

- `Input.seq`를 제거하고 tick 번호로 순서·중복·유효 범위를 가른다.
- 겹쳐 싣기는 손실 확률을 줄일 뿐이며, 남는 오차는 클라이언트 조정이 흡수한다. 앞서는 tick 수를 늘리면 도착 기회는 늘지만 타인 화면 반영이 늦어진다.
- 이양([0010](0010-zone-handoff-at-a-future-tick.md)) tick 이후 입력은 새 소유 node로 미리 전달돼 경계에서도 입력이 끊기지 않는다.
- 클라이언트는 서버의 걸음 규칙을 예측 코드로 공유하므로 서버 이동 규칙 변경 시 함께 맞춘다.
