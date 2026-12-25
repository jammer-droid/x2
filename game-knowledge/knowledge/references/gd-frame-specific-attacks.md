---
{
  "id": "gd-frame-specific-attacks-review",
  "type": "Reference",
  "source_id": "gd-frame-specific-attacks",
  "source": {
    "kind": "article",
    "title": "Frame-specific attacks in Unity",
    "author": "Nahuel Gladstein",
    "url": "https://www.gamedeveloper.com/design/frame-specific-attacks-in-unity",
    "locator": "§Explanation (why frame-specific); §Animation, Frames and Move Stages; §Move Stages; §Quick solutions"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.gamedeveloper.com/design/frame-specific-attacks-in-unity",
    "checked_at": "2026-12-24",
    "attribution": "Nahuel Gladstein",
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
    "원문은 공격을 Startup·Active·Recovery로 구분한다.",
    "Active 동안 공격 도형이 접촉을 검사한다."
  ],
  "hypotheses": [
    "애니메이션 사건을 받을 때 공격 인스턴스와 현재 단계를 검사하면 취소된 공격의 늦은 사건을 배제할 수 있다."
  ],
  "transferable_principles": [
    "공격 단계와 애니메이션 시간"
  ]
}
---

# 공격 단계와 애니메이션 시간

Nahuel Gladstein의 2019년 글은 Move Stages 절에서 준비·판정·회복 시간을 나눈다. Animation, Frames and Move Stages 절은 애니메이션 표시 빈도와 입력 감지 빈도를 구분한다. Quick solutions 절은 속성 애니메이션과 Animation Events를 소개하며, The problems 절은 애니메이션마다 수정해야 하는 비용을 지적한다.

Explanation 절은 콤보를 위해 중단 가능한 시점을 알아야 한다고 설명하지만 취소된 공격의 판정 정리 구현을 제공하지 않는다. 프로젝트는 표시 프레임과 sim tick의 대응을 명시해야 한다. 한 표시 프레임이 곧 한 판정 tick이라는 가정은 원문에서 따라오지 않는다.

검증자는 단계 경계 직전·직후에 입력을 넣고 허용 창을 기록할 수 있다. 취소 시 이미 예약된 사건이 새 공격을 오염시키는지도 별도 테스트한다.

[원문과 절 위치](https://www.gamedeveloper.com/design/frame-specific-attacks-in-unity)에서 해당 절을 대조한다. 원문 그림·동영상과 실행 결과는 이 분석에서 재현하지 않았다.
