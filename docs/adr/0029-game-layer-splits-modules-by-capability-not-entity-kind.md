# 게임 계층은 entity 종류가 아니라 능력별 모듈로 나눈다

`movement`는 한 걸음을 판정하고, `combat`은 공격부터 되살아나기까지를 처리하고, `behavior`는 이번 tick에 할 일을 고른다. NPC가 귀갓길을 고를 때와 실제로 걸을 때는 같은 한 걸음 판정이 필요하지만, 공격 대상을 고르는 규칙은 entity 종류마다 다르다. `Visualizer::step`은 죽음, 넉백, 진행 중인 공격, 행동, 걸음의 순서만 정한다.

이 ADR을 쓴 때 게임 crate에는 `combat`만 있고, `Visualizer::step`이 걸음, 행동, 되살아날 자리, 적중을 직접 계산한다. X2-206~208이 이 구조로 나눈다.

## Considered Options

- 플레이어, NPC, 몬스터마다 모듈을 둔다: 한 걸음 판정과 피해 처리가 세 곳에 복사된다.

## Consequences

- 새 entity 종류는 기존 능력을 조합해 더한다. 새 몬스터 종류의 적중 규칙은 `combat`에, 공격 대상을 고르는 규칙은 `behavior`에 둔다.
