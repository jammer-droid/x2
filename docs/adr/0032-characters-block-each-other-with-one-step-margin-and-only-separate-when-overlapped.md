# 캐릭터는 상대의 한 걸음만큼 여유를 두고 서로 막고, 겹친 뒤에는 떨어지는 걸음만 걷는다

Status: amended by 0033

`step`은 tick 시작 월드 뷰만 읽으므로([0013](0013-game-step-per-entity-writes-only-itself.md)) 같은 tick에 이동하는 상대의 새 위치를 알지 못한다. 순회 순서 독립성과 겹침 방지를 함께 지키기 위해, 살아 있는 캐릭터는 상대 옛 위치에서 두 정사각형 몸의 비겹침 거리에 상대 한 걸음을 더한 여유를 두고 서로 막는다. spawn·되살아나기·경계 ghost 지연으로 이미 겹친 경우에는 상대에게서 멀어지는 걸음만 허용하며(동축 동좌표면 작은 id 우선), 클라이언트 예측도 같은 규칙을 적용한다.

되살아날 때 빈자리가 없는 경우의 처리는 [0033](0033-respawning-monsters-wait-dead-for-a-free-spot-and-players-respawn-spread-over-the-start-village.md)에서 보완됐다.

## Considered Options

- 같은 tick 걸음을 모아 중앙에서 충돌 해소: [0013](0013-game-step-per-entity-writes-only-itself.md)의 독립 `step` 모델이 깨지고 node 경계를 넘는 쌍을 한 node가 판정할 수 없다.
- 여유 없이 옛 위치로만 막기 / 겹친 뒤 밀어내기: 마주 걷는 쌍이 파고들거나 밀어내기 진동·예측 조정 튐이 생긴다.

## Consequences

- 마주 걷는 캐릭터는 몸 접촉 거리보다 상대 한 걸음만큼 먼저 멈추며, 겹친 채 둘 다 정지해 있으면 움직이기 전까지 겹침이 남는다.
