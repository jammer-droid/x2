---
{
  "id": "gd-dark-souls-anatomy-review",
  "type": "Reference",
  "source_id": "gd-dark-souls-anatomy",
  "source": {
    "kind": "article",
    "title": "Anatomy of an Enemy Attack in Dark Souls 3",
    "author": "Jerry Zhang",
    "url": "https://www.gamedeveloper.com/game-platforms/anatomy-of-an-enemy-attack-in-dark-souls-3",
    "locator": "§Phases of the Dark Souls 3 attack animation; §The Interaction Model; §The design behind the attack (Opening Pose, Attack Signal, Attack, End Pose, Return)"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.gamedeveloper.com/game-platforms/anatomy-of-an-enemy-attack-in-dark-souls-3",
    "checked_at": "2026-12-24",
    "attribution": "Jerry Zhang",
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
    "Jerry Zhang은 준비 자세와 실제 타격으로 넘어가는 신호를 나누어 분석한다."
  ],
  "hypotheses": [
    "설계자는 예고를 인식한 시점, 입력 시점, 회피 효력 시작과 피해 시점을 기록해 실패 원인을 구분할 수 있다."
  ],
  "transferable_principles": [
    "예고 자세와 공격 신호의 분리"
  ]
}
---

# 예고 자세와 공격 신호의 분리

Jerry Zhang은 준비 자세와 실제 타격으로 넘어가는 신호를 나누어 분석한다.

## 원문 설명

원문은 Opening Pose, Attack Signal, Attack, End Pose, Return을 나누고 앞부분에서 공격을 인식하고 대응하는 과정을 설명한다. 준비 자세는 공격 방향과 무게를 암시해야 하며 유사한 자세는 다른 단서로 구별되어야 한다.

## 적용과 검증

설계자는 예고를 인식한 시점, 입력 시점, 회피 효력 시작과 피해 시점을 기록해 실패 원인을 구분할 수 있다.

## 범위와 근거

이 글은 FromSoftware의 공식 설계서가 아니다. 반응 시간·히트박스 확대·활성 프레임의 수치는 저자의 추정과 분석이며 모든 플레이어의 최소 예고 시간으로 쓰지 않는다.

[원문](https://www.gamedeveloper.com/game-platforms/anatomy-of-an-enemy-attack-in-dark-souls-3)의 Phases of the Dark Souls 3 attack animation 및 The Interaction Model을 대조한다. 그림·영상의 움직임은 직접 재생 검증하지 않았다.
