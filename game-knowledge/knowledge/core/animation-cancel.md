---
{
  "id": "animation-cancel",
  "type": "Concept",
  "title": "공격 애니메이션 캔슬",
  "aliases": [
    "공격 애니메이션 캔슬",
    "animation cancel",
    "공격 취소",
    "취소 뒤 피해"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "허용된 시간과 입력 조건에서 현재 공격을 종료하고 다음 행동으로 전이한다."
  ],
  "applicable_when": [
    "콤보·회피 전이에서 현재 공격을 중단할 수 있는 시점을 제한할 때"
  ],
  "avoid_when": [
    "입력 예약만으로 취소된 공격의 판정과 사건까지 정리됐다고 가정하는 경우"
  ],
  "related": [
    {
      "type": "uses",
      "target": "state-machine"
    }
  ],
  "parameters": [
    {
      "id": "cancel_start",
      "unit": "tick",
      "description": "취소 허용 구간 시작"
    },
    {
      "id": "cancel_end",
      "unit": "tick",
      "description": "취소 허용 구간 끝"
    }
  ],
  "validation": [
    "본문의 경계 입력·중복 사건 사례를 독립적으로 재현한다."
  ],
  "evidence": [
    "gd-frame-specific-attacks",
    "gd-frame-specific-attacks-review",
    "quod-hitbox-rank-group",
    "quod-hitbox-rank-group-review",
    "aztez-sword",
    "aztez-sword-review",
    "gd-combat-canceled",
    "gd-combat-canceled-review",
    "saltmire-hitbox",
    "kelvarion-hitbox-2d"
  ]
}
---

# 공격 애니메이션 캔슬

허용된 시간과 입력 조건에서 현재 공격을 종료하고 다음 행동으로 전이한다.

Frame-specific attacks의 Explanation은 다음 공격을 연결할 중단 시점을 식별하는 필요를 설명한다. Quod 글은 공격 창 종료가 그 창의 도형을 제거한다고 설명하며, 취소 창의 상세 구현은 후속 주제로 남긴다. 두 글이 완성된 취소 처리기를 제공하는 것은 아니다.

적용 설계에서는 허용 입력과 취소 창을 검사한 뒤 현재 공격 ID를 무효화하고 해당 공격의 활성 도형과 예약 사건을 정리한다. 다음 행동은 새 ID를 사용한다. 이미 전달된 접촉 콜백은 현재 공격 ID와 맞는지 확인해 거부할 수 있다. 도형만 끄고 과거 사건을 계속 처리하면 취소 뒤 피해가 남을 수 있다.

검증자는 취소 창 직전·첫 tick·마지막 tick·종료 뒤 입력을 재생한다. 허용된 취소 후 이전 ID의 접촉 사건을 일부러 전달해 피해가 생기지 않는지 확인한다. 이미 확정된 피해를 되돌릴지와 같은 tick의 취소·접촉 우선순위는 별도로 정해야 한다.

## 비활성화와 재시작의 실제 코드 조건

Saltmire의 deactivate는 active를 false로 바꾼다. 이후 `_try_hit()`는 이 값으로 반환하지만 이미 적용한 피해를 되돌리지는 않는다. activate는 이력을 초기화하므로 같은 스윙에서 반복 호출하면 같은 대상을 다시 시도할 수 있다.

Kelvarion의 active=false는 monitoring 변경을 지연 요청하고 자동 종료 타이머를 해제한다. `_try_hit()`의 active 검사는 그 지연 사이의 콜백도 거른다. 다만 false 뒤 바로 새 true로 전환한 후 도착한 과거 사건을 구분할 공격 ID는 이 코드에 없다. 공격 ID 검증은 프로젝트의 추가 설계다.

Kelvarion의 swing을 이미 활성인 상태에서 다시 호출하면 종료 시간은 바뀌지만 setter의 false→true 초기화가 실행되지 않아 피해 이력이 유지된다. 자동 종료는 남은 시간이 0 미만일 때이므로 정확히 0인 경계에서는 활성 상태가 남는다. 같은 tick의 이벤트·물리 갱신 순서도 결과에 영향을 줄 수 있다.

검증자는 활성 중 재호출, 비활성 후 재시작, 종료 시간 정확히 0, 정리 뒤 지연 사건을 각각 검사해야 한다. 취소와 새 공격이 자동으로 분리되었다고 가정하지 않는다.

[Saltmire Hitbox](../../originals/saltmire-hitbox/saltmire-hitbox.gd)의 deactivate·activate·_try_hit과 [Kelvarion Hitbox](../../originals/kelvarion-hitbox-2d/kelvarion-hitbox-2d.gd)의 active·swing·_physics_process를 대조한다.

## 근거

- [공격 단계와 애니메이션 시간](../references/gd-frame-specific-attacks.md) · [원문](https://www.gamedeveloper.com/design/frame-specific-attacks-in-unity)
- [중복 타격과 접촉 우선순위](../references/quod-hitbox-rank-group.md) · [원문](https://www.quodsoler.com/blog/hitbox-rank-and-group-sweetspots-without-scripting)

[Aztez의 입력 수신·실행 창](../references/aztez-sword.md)과 [취소 유형 분석](../references/gd-combat-canceled.md)은 입력별 취소 정책의 실제 사례를 제공한다. 원문 사례가 취소 후 판정 정리 구현까지 보장하지는 않는다.
