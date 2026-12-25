---
{
  "id": "aztez-sword-review",
  "type": "Reference",
  "source_id": "aztez-sword",
  "source": {
    "kind": "article",
    "title": "Frame By Frame: The Sword's Basics",
    "author": "Ben Ruiz (Aztez)",
    "url": "https://aztez.com/blog/2014/09/08/frame-by-frame-the-swords-basics/",
    "locator": "§Sword Standing A1 timeline properties; §Highly Flexible Canceling; §Movement Canceling At The End Of All Moves; §Liberal Command Move Canceling; §Translation From The Very Start; §Deceleration Into Big Finish"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://aztez.com/blog/2014/09/08/frame-by-frame-the-swords-basics/",
    "checked_at": "2026-12-24",
    "attribution": "Ben Ruiz (Aztez)",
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
    "Aztez는 입력을 듣는 창과 다음 기술을 실행하는 창을 분리한다."
  ],
  "hypotheses": [
    "설계자는 피해 전 취소와 명중 후 취소를 나누고 각 입력의 소비 시점을 기록할 수 있다."
  ],
  "transferable_principles": [
    "입력 수신과 취소 실행 창"
  ]
}
---

# 입력 수신과 취소 실행 창

Aztez는 입력을 듣는 창과 다음 기술을 실행하는 창을 분리한다.

## 원문 설명

일찍 받은 다음 공격 입력은 실행 창 시작까지 보관되고 창 안에서 받은 입력은 다음 프레임에 실행된다. 서서 쓰는 검 A 연속기의 방어·대시·흡수 취소는 매우 넓지만 마지막 공격은 후속 공격 연결을 제한한다. 저자는 공격적인 적에 대응할 공격성을 목표로 설명한다.

## 적용과 검증

설계자는 피해 전 취소와 명중 후 취소를 나누고 각 입력의 소비 시점을 기록할 수 있다.

## 범위와 근거

GIF는 30fps이고 게임은 60fps라는 원문의 구분을 유지한다. 창 종류별 정책을 모든 공격의 무제한 취소로 일반화하지 않는다. 히트박스 정리 코드도 제공되지 않는다.

[원문](https://aztez.com/blog/2014/09/08/frame-by-frame-the-swords-basics/)의 Sword Standing A1 및 Highly Flexible Canceling을 대조한다. 그림·영상의 움직임은 직접 재생 검증하지 않았다.
