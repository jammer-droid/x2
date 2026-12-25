---
{
  "id": "invincibility",
  "type": "Concept",
  "title": "무적 시간",
  "aliases": [
    "무적 시간",
    "invincibility",
    "i-frame",
    "회피 무적",
    "피격 무적"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "피해 처리에서 정해진 시간 창 동안 대상의 피해 수용 여부를 판정한다."
  ],
  "applicable_when": [
    "회피 성공과 피해 허용의 경계를 명시해야 할 때"
  ],
  "avoid_when": [
    "무적 표시만 바꾸고 실제 피해 처리에서 판정하지 않는 경우"
  ],
  "parameters": [
    {
      "id": "duration",
      "unit": "s",
      "description": "피해 거부 창 길이"
    },
    {
      "id": "start_time",
      "unit": "s",
      "description": "피해 거부 창 시작 시각"
    }
  ],
  "evidence": [
    "godot-dash-dash2d",
    "saltmire-hitbox",
    "saltmire-hurtbox",
    "kelvarion-hitbox-2d",
    "kelvarion-hurtbox-2d"
  ],
  "related": [
    {
      "type": "uses",
      "target": "dash"
    }
  ],
  "validation": [
    "시작 시각을 0 s, 창을 0.25 s로 설정한 비교 테스트에서 0.125 s의 질의는 true, 0.25 s는 false여야 한다. 이 값들은 이진 부동소수점으로 정확히 표현된다. 실제 누적 시간에서는 반올림 때문에 경계 판정이 달라질 수 있으므로 경계 앞뒤의 값과 해당 tick을 기록한다.",
    "0.16 s의 대시 종료 뒤에도 0.2 s까지 피해가 거부되는지 피해 처리 경로에서 검사한다.",
    "무적 창 안에서 여러 충돌 콜백이 도착해도 피해가 생기지 않아야 한다. 창 종료 후의 새 공격은 정상 처리되어야 한다."
  ]
}
---

# 무적 시간

피해 처리에서 정해진 시간 창 동안 대상의 피해 수용 여부를 판정한다.

## 확인한 동작

Cobo 코드의 `is_invincible()`은 대시 시작 이력이 있고 시작 이후 시간이 `invincible_seconds`보다 작을 때 true를 반환한다. 코드의 기본 무적 창은 0.2 s이고 대시 지속은 0.16 s이므로 두 종료 시점이 다르다. 정확히 창의 끝에 도달하면 비교식은 false다. `advance()`는 창이 닫힌 변화를 `invincibility_ended` 신호로 알린다.

이 코드는 무적 여부를 질의할 수 있게 한다. 피해 처리자가 그 값을 검사하고 피해를 거부하는 연결은 호출 측에서 구현해야 한다. 대시 후 공격을 예약하는 `buffer_action()`은 입력 보존이며 공격 판정 취소를 구현하지 않는다.

## 적용 설계와 경계 검증

피해 처리자는 접촉 사건을 받으면 대상의 무적 여부와 사건의 유효성을 확인한 뒤 피해를 확정할 수 있다. 피격 직후의 반복 피해 방지에 같은 시간 창을 적용하는 것은 이 대시 사례에서 확장한 설계다. 피격 무적 시작 조건과 다중 공격 처리 순서는 프로젝트가 정한다.

- 시작 시각을 0 s, 창을 0.25 s로 설정한 비교 테스트에서 0.125 s의 질의는 true, 0.25 s는 false여야 한다. 이 값들은 이진 부동소수점으로 정확히 표현된다. 실제 누적 시간에서는 반올림 때문에 경계 판정이 달라질 수 있으므로 경계 앞뒤의 값과 해당 tick을 기록한다.
- 0.16 s의 대시 종료 뒤에도 0.2 s까지 피해가 거부되는지 피해 처리 경로에서 검사한다.
- 무적 창 안에서 여러 충돌 콜백이 도착해도 피해가 생기지 않아야 한다. 창 종료 후의 새 공격은 정상 처리되어야 한다.

## 피해 거부와 타격 이력의 상호작용

Saltmire Hurtbox의 receive는 이미 무적이면 false를 반환한다. 수락한 경우 hurt 신호를 먼저 보낸 뒤 양수 invincible_time이면 무적 상태를 설정하고 타이머 종료에 해제한다. 신호 수신자가 동기적으로 다시 receive를 호출한다면 무적 설정 전 재진입 가능성을 점검해야 한다. 이는 신호 순서에서 도출한 위험이며 재현 완료한 결함이라는 뜻은 아니다.

Kelvarion Hurtbox의 receive_hit은 enabled=false 또는 health.apply_hit의 거부를 확인한 뒤 hurt를 보낸다. 자체적인 무적 타이머는 없다. 두 Hitbox 모두 수락 이전에 타격 이력을 남기므로 무적을 해제해도 해당 공격의 같은 Hurtbox 시도는 계속 차단될 수 있다.

검증자는 같은 시간 창에 두 공격자가 접촉하는 경우와 무적 중 최초 접촉 후 무적만 끝나는 경우를 나눠 검사한다. 일회 타격 이력과 대상의 무적 상태는 각각 다른 시간에 초기화된다.

[Saltmire receive](../../originals/saltmire-hurtbox/saltmire-hurtbox.gd)와 [Hitbox _try_hit](../../originals/saltmire-hitbox/saltmire-hitbox.gd), [Kelvarion receive_hit](../../originals/kelvarion-hurtbox-2d/kelvarion-hurtbox-2d.gd)와 [Hitbox _try_hit](../../originals/kelvarion-hitbox-2d/kelvarion-hitbox-2d.gd)을 대조한다.

## 근거

[대시 코드](../../originals/godot-dash-dash2d/godot-dash-dash2d.gd)의 `is_invincible`, `advance`, `buffer_action`, `take_buffered`를 읽는다. 수치는 원문의 기본 설정이며 모든 게임의 권장값이 아니다.
