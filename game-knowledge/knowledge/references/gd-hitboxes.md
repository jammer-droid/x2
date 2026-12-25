---
{
  "id": "gd-hitboxes-review",
  "type": "Reference",
  "source_id": "gd-hitboxes",
  "source": {
    "kind": "article",
    "title": "Hitboxes and Hurtboxes in Unity",
    "author": "Nahuel Gladstein",
    "url": "https://www.gamedeveloper.com/design/hitboxes-and-hurtboxes-in-unity",
    "locator": "§Explanation; §What we want; §Using Unity default components; §Problems"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.gamedeveloper.com/design/hitboxes-and-hurtboxes-in-unity",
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
    "공격 도형과 피해 수용 도형은 서로 다른 크기와 시간 조건을 가진다.",
    "원문은 Pushbox를 물리적 공간 분리용으로 구별한다."
  ],
  "hypotheses": [
    "피해 처리 진입점에서 공격의 활성 여부를 다시 검사하면 비활성 객체에 도착한 사건을 거를 수 있다."
  ],
  "transferable_principles": [
    "판정 도형의 역할 분리"
  ]
}
---

# 판정 도형의 역할 분리

Nahuel Gladstein의 2018년 글은 공격 범위, 피격 범위, 캐릭터가 차지한 물리 공간을 구분한다. Explanation과 What we want 절에서 이 세 역할의 상호작용을 정의한다. Using Unity default components 절은 레이어 조합과 Trigger를 이용한다. 부모 Rigidbody가 있다는 가정도 포함된다.

원문은 스크립트 비활성화만으로 Trigger 전달을 막을 수 없다고 경고한다. 콜라이더 또는 명시적인 판정 허용값을 제어하는 접근을 제시한다. 현재 프로젝트에 적용할 때는 엔진 버전과 콜백 순서를 별도로 검증해야 한다. 이 글은 공격 인스턴스별 중복 피해 제거를 설명하지 않는다.

검증자는 자기 자신·아군·상대의 도형을 동시에 겹치게 하고 허용된 상대만 후보가 되는지 확인할 수 있다. 이 검증은 원문의 역할 구분을 적용한 제안이다.

[원문과 절 위치](https://www.gamedeveloper.com/design/hitboxes-and-hurtboxes-in-unity)에서 해당 절을 대조한다. 원문 그림·동영상과 실행 결과는 이 분석에서 재현하지 않았다.
