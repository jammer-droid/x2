# 구역은 x와 y 범위를 가진 직사각형이다

Status: active

[0009](0009-world-layer-and-game-layer.md)의 x축 세로 띠 구역을 x·y 범위를 모두 가진 직사각형으로 확장한다. 상하좌우로 이동하는 2D 오픈월드에서 어느 방향으로 걸어도 구역을 넘나들고, 분할·병합([0020](0020-zone-layout-changes-at-one-tick-and-new-zones-take-new-nodes.md)) 시 축을 골라 나눌 수 있게 하기 위함이다. hub는 시작 시 구역들이 겹침과 빈틈 없이 월드를 덮는지 검사한다.

## Considered Options

- 격자의 행·열 수만 설정: 설정은 짧지만 불균등 크기나 단일 구역 분할 배치를 표현할 수 없다.

## Consequences

- 경계 판정은 반열린 구간(`[a, b)`, 단 월드 끝 포함) 규칙을 hub와 node가 공유한다.
- 2×2 이상 격자 배치에서는 네 구역이 한 점에서 만나 짧은 이동에서도 경계 통과가 잦아진다.
