---
{
  "id": "hit-detection",
  "type": "Concept",
  "title": "히트박스와 피격 판정",
  "aliases": [
    "히트박스와 피격 판정",
    "hitbox",
    "hurtbox",
    "중복 피해",
    "히트 판정"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "공격 영역과 피격 영역의 접촉에서 유효한 피해 사건을 선택한다."
  ],
  "applicable_when": [
    "공격 도형이 여러 개이거나 한 대상과 여러 tick 접촉할 때"
  ],
  "avoid_when": [
    "렌더 이미지 경계를 피해·이동 충돌의 공통 도형으로 고정하는 경우"
  ],
  "related": [
    {
      "type": "uses",
      "target": "state-machine"
    }
  ],
  "parameters": [
    {
      "id": "hit_policy",
      "unit": "enum",
      "description": "대상별 한 번·지연 후 반복 등의 정책"
    },
    {
      "id": "rehit_delay",
      "unit": "s",
      "description": "같은 대상 재타격까지 간격"
    },
    {
      "id": "rank",
      "unit": "integer",
      "description": "동시 접촉 선택 우선순위"
    }
  ],
  "validation": [
    "본문의 경계 입력·중복 사건 사례를 독립적으로 재현한다."
  ],
  "evidence": [
    "gd-hitboxes",
    "gd-hitboxes-review",
    "ivxn-hitbox-hurtbox",
    "ivxn-hitbox-hurtbox-review",
    "quod-hitbox-rank-group",
    "quod-hitbox-rank-group-review",
    "saltmire-hitbox",
    "saltmire-hurtbox",
    "kelvarion-hitbox-2d",
    "kelvarion-hurtbox-2d"
  ]
}
---

# 히트박스와 피격 판정

공격 영역과 피격 영역의 접촉에서 유효한 피해 사건을 선택한다.

프로젝트는 활성 상태 확인→접촉 후보 수집→자기·아군·벽 차단 검사→동시 접촉 선택→피해 이력 검사→피해 확정 순서를 정의할 수 있다. 이 순서는 적용 설계이며 원문 프레임워크들의 공통 구현이라는 뜻은 아니다.

Quod 사례에서는 낮은 Rank가 우선하며 Group으로 같은 타격을 묶는다. 프로젝트가 대상별 한 번 정책을 선택했다면 공격 인스턴스와 그룹에 속한 대상 집합을 유지한다. 새 공격에서는 새 집합을 만들고, 도형 하나의 창이 종료되어도 같은 공격의 피해 이력을 성급히 비우지 않는다.

검증자는 같은 적의 여러 Hurtbox와 여러 공격 도형을 겹친다. 대상별 한 번 정책에서는 피해가 한 번이어야 한다. 새 공격은 다시 맞힐 수 있어야 하며, 지연 반복 정책은 시간 경계 전후로 따로 검사한다. 이력·이벤트 순서와 벽 차단은 프로젝트가 구현하고 검증할 조건이다.

## 시도한 접촉과 수락된 피해의 차이

두 공개 코드의 `_try_hit()`는 대상에게 피해를 요청하기 **전에** 이력을 기록한다. Saltmire는 Hurtbox 객체를 `_already_hit`에, Kelvarion은 Hurtbox의 instance ID를 `_struck`에 넣는다. 대상이 무적 또는 disabled 상태여서 수락을 거절해도 이력은 남는다. 따라서 기본 중복 정책은 성공한 피해 횟수보다 시도한 상대 도형을 제한한다. 두 예제를 캐릭터 단위 한 번 타격으로 일반화할 수도 없다. 같은 캐릭터의 여러 Hurtbox는 서로 다른 키다.

| 조건 | Saltmire | Kelvarion |
| --- | --- | --- |
| 아군 검사 | 같은 team을 항상 제외 | 같은 team은 friendly_fire가 false일 때 제외 |
| 다시 켜기 | activate가 매번 이력을 비움 | active가 false→true일 때만 이력을 비움 |
| 이전 겹침 | activate가 현재 겹침 목록을 즉시 순회 | 물리 갱신에서 active와 monitoring을 확인한 뒤 목록 순회 |
| 지속 타격 | one_shot=false가 기록 검사를 생략하지만 매 tick 순회는 없음 | rehit_interval마다 전체 이력을 비우고 매 물리 갱신 순회 |

Kelvarion의 재타격 간격은 대상별 마지막 명중 시각이 아니라 활성화 뒤의 공통 초기화 주기다. 경계 직전에 처음 맞은 대상은 곧 다음 초기화 뒤 다시 후보가 될 수 있다. Saltmire에서 무적이 끝났다는 사실만으로 재접촉 사건이 발생하지는 않는다. 겹침 목록도 물리 시스템이 갱신한 시점의 결과이므로 위치 이동 직후 최신이라고 가정하지 않는다.

검증 제안은 무적 상태의 적을 먼저 접촉시킨 뒤 이력을 초기화하지 않고 무적만 해제하는 경우, 같은 캐릭터의 두 Hurtbox, 아군, 이미 겹친 채 활성화, 재타격 주기 직전·직후를 각각 재현하는 것이다. 위 결과는 소스 읽기에서 도출했으며 엔진 실행 확인은 아니다.

[Saltmire Hitbox](../../originals/saltmire-hitbox/saltmire-hitbox.gd)의 activate·_try_hit·reset과 [Hurtbox](../../originals/saltmire-hurtbox/saltmire-hurtbox.gd)의 receive, [Kelvarion Hitbox](../../originals/kelvarion-hitbox-2d/kelvarion-hitbox-2d.gd)의 active setter·_physics_process·_try_hit 및 [Hurtbox](../../originals/kelvarion-hurtbox-2d/kelvarion-hurtbox-2d.gd)의 receive_hit을 대조한다.

## 근거

- [판정 도형의 역할 분리](../references/gd-hitboxes.md) · [원문](https://www.gamedeveloper.com/design/hitboxes-and-hurtboxes-in-unity)
- [고정 갱신과 공격 활성 구간](../references/ivxn-hitbox-hurtbox.md) · [원문](https://ivxn.dev/en/blog/hitbox-hurtbox-fighting-games)
- [중복 타격과 접촉 우선순위](../references/quod-hitbox-rank-group.md) · [원문](https://www.quodsoler.com/blog/hitbox-rank-and-group-sweetspots-without-scripting)
