---
{
  "id": "hylu-responsive-melee-review",
  "type": "Reference",
  "source_id": "hylu-responsive-melee",
  "source": {
    "kind": "article",
    "title": "Responsive Melee Combat",
    "author": "hylu (hylu blog)",
    "url": "https://hylu.dev/posts/2024/06/responsive-melee-combat/",
    "locator": "§Input Queuing; §Attack Interrupts; §Attack States (WIND_UP/ACTIVE/WIND_DOWN/INACTIVE); §IsInterruptable/InterruptAttack/code"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://hylu.dev/posts/2024/06/responsive-melee-combat/",
    "checked_at": "2026-12-24",
    "attribution": "hylu (hylu blog)",
    "permitted_uses": {
      "analysis": "allowed",
      "local_storage": "unknown",
      "generation_input": "unknown",
      "commercial_use": "unknown",
      "modification": "unknown",
      "redistribution": "unknown"
    }
  },
  "observations": [
    "원문은 짧은 입력 예약으로 공격 가능 시점 직전의 입력을 보존한다."
  ],
  "hypotheses": [
    "설계자는 중단 시 현재 공격 ID와 도형, 예약 사건, 콤보 상태를 함께 정리하는 정책을 검증할 수 있다."
  ],
  "transferable_principles": [
    "입력 예약과 공격 중단 질의"
  ]
}
---

# 입력 예약과 공격 중단 질의

원문은 짧은 입력 예약으로 공격 가능 시점 직전의 입력을 보존한다.

## 원문 설명

hylu는 준비·활성·회복·비활성 상태를 구별하고 중단 가능 여부의 질의와 중단 실행을 분리한다. 회복에서만 허용했던 대시 중단을 준비 구간에도 허용한 사례를 설명한다. 입력 예약 길이의 예시는 오래된 입력이 뒤늦게 실행되는 문제를 함께 고려한다.

## 적용과 검증

설계자는 중단 시 현재 공격 ID와 도형, 예약 사건, 콤보 상태를 함께 정리하는 정책을 검증할 수 있다.

## 범위와 근거

InterruptAttack의 애니메이션·콤보 초기화 설명은 완성된 히트박스 해제 코드가 아니다. 0.3초와 주변 범위는 저자의 예시이며 프로젝트 권장값으로 고정하지 않는다.

[원문](https://hylu.dev/posts/2024/06/responsive-melee-combat/)의 Input Queuing 및 Attack Interrupts / Attack States을 대조한다. 그림·영상의 움직임은 직접 재생 검증하지 않았다.
