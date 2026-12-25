---
{
  "id": "projectile",
  "type": "Concept",
  "title": "투사체 발사와 조준",
  "aliases": [
    "투사체",
    "발사체",
    "원거리 공격",
    "원거리 발사",
    "화살",
    "화살 발사",
    "활",
    "활쏘기",
    "총알",
    "사격",
    "조준",
    "연사",
    "포물선",
    "포물선 궤적",
    "유도 미사일",
    "projectile",
    "ranged attack",
    "arrow",
    "aiming",
    "rapid fire",
    "ballistic trajectory",
    "homing missile"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "사수의 조준·발사 시점과 발사체가 날아가 충돌하거나 사라지는 시점을 구분한다."
  ],
  "applicable_when": [
    "공격 뒤에도 날아가는 탄환이나 화살을 피할 시간이 필요할 때",
    "발사 간격과 동시에 날아갈 수 있는 탄환 수를 따로 조절할 때"
  ],
  "avoid_when": [
    "입력 순간 한 줄의 광선으로 적중까지 확정하는 공격일 때"
  ],
  "related": [
    {
      "type": "uses",
      "target": "hit-detection"
    },
    {
      "type": "uses",
      "target": "continuous-collision"
    },
    {
      "type": "uses",
      "target": "object-pool"
    },
    {
      "type": "uses",
      "target": "animation-cancel"
    }
  ],
  "parameters": [
    {
      "id": "fire_mode",
      "unit": "enum",
      "description": "한 번 누를 때 한 발 또는 누르는 동안 반복"
    },
    {
      "id": "shot_delay",
      "unit": "ms",
      "description": "두 발사 성공 사이의 최소 간격"
    },
    {
      "id": "capacity",
      "unit": "개",
      "description": "동시에 날아갈 수 있는 투사체 수"
    },
    {
      "id": "speed",
      "unit": "px/s",
      "description": "2D 발사 시 초기 속력"
    },
    {
      "id": "gravity",
      "unit": "px/s²",
      "description": "아래쪽을 양으로 둔 수직 가속도"
    },
    {
      "id": "lifetime",
      "unit": "ms",
      "description": "생성 시점부터 피해 판정을 허용할 최대 시간"
    }
  ],
  "validation": [
    "발사 간격과 빈 슬롯 유무를 독립적으로 바꿔 실제 생성 시각과 개수를 기록한다.",
    "벽·대상·수명 경계의 순서를 바꾸고 하나의 탄환에서 피해가 최대 한 번만 확정되는지 검사한다."
  ],
  "evidence": [
    "ex-bullet-01",
    "ex-bullet-02",
    "ex-bullet-03",
    "ex-bullet-04",
    "ex-bullet-05",
    "ex-missile-01",
    "rivals2-howto-attack-review",
    "unreal-implementing-projectiles-review",
    "godot-physicsdirectspacestate2d-casts"
  ]
}
---

# 투사체 발사와 조준

사수는 조준해 발사를 결정하고, 투사체는 생성된 뒤 자체 궤적과 수명에 따라 이동한다. 발사 전 취소와 비행 중 소멸을 구별하면 사수가 피격됐을 때 화살이 남는지 명세할 수 있다.

## 코드와 문서에서 확인한 동작

| 예제와 함수 | 관찰한 조건과 결과 |
| --- | --- |
| [Single shot](../../originals/ex-bullet-01/ex-bullet-01.js) · [Rapid fire](../../originals/ex-bullet-02/ex-bullet-02.js)의 `create`, `update`, `shootBullet` | 두 예제 모두 버튼을 누르는 동안 매 갱신에 발사를 시도한다. 두 코드가 설정한 간격은 100 ms, 속력은 500 px/s다. 첫 코드는 탄환 1개를, 둘째 코드는 20개를 재사용한다. 탄환은 월드 밖으로 나가면 반환된다. |
| [Aiming](../../originals/ex-bullet-03/ex-bullet-03.js)의 `update`, `shootBullet` | 총은 포인터를 향하고, 탄환은 발사 때 총의 각도를 복사해 초기 속도를 정한다. 이후 포인터가 움직여도 이 코드는 이미 날아가는 탄환을 다시 조준하지 않는다. |
| [Artillery](../../originals/ex-bullet-04/ex-bullet-04.js)의 `create`, `update` | 포는 발사 간격을 300 ms, 초기 속력을 800 px/s로 둔다. 월드의 아래쪽 중력은 980 px/s²다. 코드는 속도 방향에 맞춰 탄환을 회전시키며 지면 충돌에서 폭발을 표시하고 탄환을 회수한다. |
| [Display trajectory](../../originals/ex-bullet-05/ex-bullet-05.js)의 `drawTrajectory`, `update` | 점선은 속도 항에 0.99를 곱하고 0.03 s 간격으로 점을 찍는다. 코드는 그 갱신의 조준 각도를 새로 읽기 전에 점선을 그린다. 점선과 물리 판정이 일치한다는 보장은 없다. |
| [Basic missile](../../originals/ex-missile-01/ex-missile-01.js)의 `Missile.prototype.update` | 유도탄은 매 갱신에 포인터 방향을 다시 읽고 최대 5°/frame 회전한 뒤 속력을 250 px/s로 맞춘다. 초당 회전 한도는 갱신 빈도에 따라 달라진다. |

예제 01·02의 `shootBullet`은 마지막 시각을 처음에 0으로 두고 경과 시간이 100 ms 이상일 때만 빈 탄환을 찾는다. 함수가 탐색 전에 마지막 시각을 갱신하므로 풀 고갈로 실패한 시도도 다음 발사를 늦춘다. ‘Single shot’의 탄환 한 개 제한만으로 버튼을 다시 눌러야 하는 단발 입력을 구현할 수 없다.

[기존 Rivals 2 분석의 Adding a projectile to an attack 절](../references/rivals2-howto-attack.md)은 공격의 Active 0프레임에서 생성한 발사체가 자체 Active 60프레임 동안 15 cm/frame으로 전진한 뒤 Destroy 10프레임으로 전이하는 사례를 기록한다. 프레임 간격을 모르면 초당 속도로 환산할 수 없다.

[Epic Games의 투사체 예제](../references/unreal-implementing-projectiles.md)는 수명을 3초로 정하고 충돌 함수가 호출될 때도 투사체 제거를 요청한다. 이 함수는 상대가 물리 시뮬레이션 중인 다른 액터일 때만 충격량을 가하며 체력 피해를 계산하지 않는다.

[Godot의 PhysicsDirectSpaceState2D XML](../../originals/godot-physicsdirectspacestate2d-casts/godot-physicsdirectspacestate2d.xml) 15~21행에서 `cast_motion`은 이동 가능한 비율을 돌려주며 시작부터 겹친 도형을 무시한다. [연속 충돌 감지](continuous-collision.md)는 빠른 탄환이 얇은 벽을 건너뛰는 경우와 벽 안에서 생성된 경우를 나눠 검사한다.

## 조합 설계 가설

1. 사수는 이동 중에도 조준한다. 단발은 누른 순간만, 연사는 누르고 있는 매 tick에 발사를 요청한다. 발사 처리자는 같은 tick에 피격되거나 회피가 시작되면 요청을 취소한다. 조준 방향이 없거나 발사 간격이 남았거나 빈 슬롯이 없어도 발사하지 않는다. 첫 발은 즉시 허용하고 **생성에 성공할 때만** 다음 발사 시각을 갱신한다.
2. 발사체는 생성 때 사수 ID, 발사 위치와 방향을 기록한다. 사수가 이후에 회피하거나 조준을 바꿔도 이미 쏜 화살은 유지된다. 직선탄은 중력 0을, 포물선 화살은 양의 중력을 사용한다. 유도탄으로 바꿀 때만 비행 중 조준을 다시 계산한다.
3. 판정기는 사수를 제외하고 시작 겹침부터 검사한 뒤 이동 구간에서 가장 먼저 만난 벽이나 피해 가능한 대상을 선택한다. 동시 접촉은 벽을 우선한다. 비관통탄은 무적 대상을 통과하고, 벽에 닿거나 한 대상에게 피해를 주면 소멸한다. 판정은 생성 시각부터 수명 만료 시각 직전까지만 유효하다. 풀은 회수한 슬롯을 다시 쓸 때 이전 사수와 접촉 이력을 지운다.

## 실험 조건과 예상 결과

아래 조건은 비교용 설계값이며 실행 결과는 없다.

- 검증자는 1 ms마다 입력을 평가하고 발사 간격을 100 ms로 둔다. 사수는 0 ms에 발사한 채 버튼을 유지한다. 빈 슬롯이 있으면 연사는 99 ms에 대기하고 100 ms에 발사한다. 단발은 새 누름이 필요하다. 100 ms에 풀이 가득 차고 101 ms에 슬롯이 비면 설계안의 연사는 101 ms에 발사한다.
- 검증자는 단발 입력과 같은 tick, 그다음 tick에 각각 회피를 시작한다. 첫 시도에서는 화살이 생성되지 않고, 둘째 시도에서는 이미 생성한 화살이 계속 날아가야 한다.
- 검증자는 초기 속력 100 px/s로 수평 발사한 뒤 즉시 조준을 뒤집는다. 충돌 없는 연속 운동 모델에서 0.5 s 뒤 전방 변위는 50 px다. 검증자가 중력만 0에서 200 px/s²로 바꾸면 아래쪽 변위는 0에서 25 px로 바뀐다. 검증자는 실제 적분 방식에 따른 오차와 점선 오차를 따로 기록한다.
- 검증자는 같은 이동 구간에 얇은 벽과 적을 둔다. 벽이 앞이거나 두 대상에 동시에 닿으면 피해는 0회, 적이 앞이면 1회여야 한다. 접촉과 수명 만료가 겹치면 피해는 0회여야 한다.
