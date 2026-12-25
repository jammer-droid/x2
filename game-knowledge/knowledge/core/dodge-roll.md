---
{
  "id": "dodge-roll",
  "type": "Concept",
  "title": "회피 구르기와 무적 구간",
  "aliases": [
    "회피",
    "구르기",
    "회피 구르기",
    "회피기",
    "회피 무적",
    "무적 구간",
    "구르기 후딜",
    "돌진과 회피",
    "dodge roll",
    "dodge",
    "evasive roll",
    "roll i-frames",
    "invulnerability window"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "구르는 동안 이동할 수 있는 거리와 피해를 피할 수 있는 시간, 다시 행동할 수 있는 시점을 따로 정한다."
  ],
  "applicable_when": [
    "적의 공격에 맞춰 구르게 하고 무적이 끝난 뒤에는 빈틈을 남길 때"
  ],
  "avoid_when": [
    "이동 자체로 사거리만 벗어나면 충분할 때",
    "적에게 부딪혀 피해를 주는 돌진 공격이 목적일 때"
  ],
  "related": [
    {
      "type": "uses",
      "target": "dash"
    },
    {
      "type": "uses",
      "target": "invincibility"
    },
    {
      "type": "uses",
      "target": "hit-detection"
    },
    {
      "type": "conflicts_with",
      "target": "melee-attack"
    }
  ],
  "parameters": [
    {
      "id": "roll_speed",
      "unit": "px/s",
      "description": "2D 구르기 중의 목표 이동 속력"
    },
    {
      "id": "move_duration",
      "unit": "tick",
      "description": "입력 수락부터 구르기 이동을 허용하는 길이"
    },
    {
      "id": "invulnerable_start",
      "unit": "tick",
      "description": "수락 뒤 회피 무적이 처음 켜지는 시점"
    },
    {
      "id": "invulnerable_end",
      "unit": "tick",
      "description": "수락 뒤 회피 무적이 처음 꺼지는 시점"
    },
    {
      "id": "recovery",
      "unit": "tick",
      "description": "이동 구간 뒤 일반 행동을 제한하는 길이"
    }
  ],
  "validation": [
    "무적 시작 직전과 시작, 종료 직전과 종료에 각각 새 공격을 주고 피해·경직 횟수를 비교한다.",
    "벽에 막히거나 구르기가 취소될 때 실제 이동량과 무적 종료, 다음 공격의 허용 시각을 확인한다."
  ],
  "evidence": [
    "ps-gungeon-review",
    "godot-dash-dash2d",
    "saltmire-hitbox",
    "saltmire-hurtbox"
  ]
}
---

# 회피 구르기와 무적 구간

회피 구르기는 플레이어가 적의 공격을 피하기 위해 방향과 시점을 고르는 행동이다. 접근용 돌진과 회피는 같은 이동을 쓸 수 있다. 설계자는 돌진이 적에게 줄 피해와 구르기가 거부할 피해를 각각 정한다. 빠르게 이동한다는 사실만으로 어느 판정도 생기지 않는다.

## 사례별로 확인한 차이

- [The Gungeoneer’s Guide 분석의 dodge roll 문단](../references/ps-gungeon.md)은 개발자가 구르기 전반부에 총알을 통과하고 착지 후 다시 피해를 받는다고 설명했음을 기록한다. 이 분석으로 정확한 프레임 수, 취소 조건이나 모든 위험에 대한 면역을 정할 수는 없다.
- [Cobo의 Dash2D 코드](../../originals/godot-dash-dash2d/godot-dash-dash2d.gd)에서 `_start`는 방향과 시작·종료 시각을 기록한다. `is_dashing`과 `is_invincible`은 서로 다른 시각을 검사한다. 기본 이동은 0.16 s, 무적은 0.2 s라서 이동이 먼저 끝난다. 호출자가 피해 처리 때 무적을 조회해야 한다. 이 값은 위 구르기 사례의 수치가 아니다.
- [Saltmire Hitbox의 `_try_hit`](../../originals/saltmire-hitbox/saltmire-hitbox.gd)는 접촉 이력을 남긴 뒤 [Hurtbox의 `receive`](../../originals/saltmire-hurtbox/saltmire-hurtbox.gd)를 호출한다. 대상이 무적으로 거절해도 `one_shot`이 켜져 있으면 이력을 지우기 전까지 같은 피격 도형에 재시도하지 않는다. 이 코드의 피격 후 무적과 구르기 무적은 시작 조건이 다르다.

## 조합 설계 가설

1. 플레이어가 지상에서 걷거나 대기할 때 회피 버튼을 새로 누르면 캐릭터는 이동 방향을 고정한다. 방향 입력이 없으면 캐릭터는 바라보던 방향으로 구른다. 같은 tick의 새 공격과 회피는 회피를 우선한다. 이미 공격 중이거나 경직 중이면 회피 입력을 버린다.
2. 구르기는 걷기를 대체하고 공격 도형을 만들지 않는다. 벽은 실제 이동만 막는다. 캐릭터는 정해진 이동 시간이 지나면 회복에 들어가고 회복이 끝나야 걷기·공격·다음 구르기를 허용한다. 캐릭터는 구르기와 회복 중에 받은 새 행동을 예약하지 않는다.
3. 피해 처리자는 구르기 시작 후 경과 tick이 `[invulnerable_start, invulnerable_end)`이면 적의 탄환·근접 공격에 따른 피해와 경직을 거부한다. 거부된 접촉은 피해 이력에 넣지 않는다. 공격 영역이 계속 겹치면 무적 종료 때 다시 검사하되, 피해를 이미 준 공격은 같은 대상에게 중복 적용하지 않는다. 이 정책은 위 Saltmire의 접촉 이력 처리와 다르다.
4. 유효한 경직이나 사망은 즉시 구르기 이동과 회피 무적을 취소한다. 피해 처리자는 별도 피격 무적의 남은 시간을 보존한다. 그 외에는 정해진 종료 tick까지 회피 무적을 유지한다.

## 실험 조건과 예상 결과

검증자는 각 행에서 피격 무적을 끄고 tick 0에 구르기를 시작한다. 이동은 [0, 6), 무적은 [1, 4), 회복은 [6, 9)로 둔다. 첫 행에서 검증자는 앞선 경직이 다음 판정을 바꾸지 않도록 시점마다 초기 상태를 복원한다. 나머지 각 행은 한 번의 시도다. 이 수치는 실험용 가설이고 실제 게임에서 측정하지 않았다.

| 입력과 접촉 | 기대한 판정 |
| --- | --- |
| tick 0·1·3·4 중 한 시점에만 새 공격을 한 번 접촉시킴 | 피해 처리자는 0·4에 피해와 경직을 적용하고 1·3에는 둘 다 거부한다. |
| 한 공격이 tick 3~5에 계속 겹침 | 피해 처리자는 tick 4에 처음 피해를 확정하고 tick 5에는 피해를 추가하지 않는다. |
| 벽이 tick 2에 이동을 막음 | 캐릭터는 벽을 통과하지 않는다. 새 탄환은 tick 3에 캐릭터를 통과하고 tick 4부터 피해를 줄 수 있다. |
| 공격을 각각 tick 0·8·9에 누름 | 캐릭터는 0에 회피만 시작하고 8의 공격은 버리며 9의 새 공격은 허용한다. |
| tick 0에 경직을 받음 | 캐릭터는 구르기를 중단하고 1에 예정됐던 회피 무적을 열지 않는다. |
