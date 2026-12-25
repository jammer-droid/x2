---
{
  "id": "gd-combat-canceled-review",
  "type": "Reference",
  "source_id": "gd-combat-canceled",
  "source": {
    "kind": "article",
    "title": "Combat Canceled: God of War & Action Game Design",
    "author": "Eric Williams",
    "url": "https://www.gamedeveloper.com/game-platforms/combat-canceled-i-god-of-war-i-action-game-design",
    "locator": "§Birth Of The Cancel; §What Is It, Exactly?; §The Effects Of Implementation; §Getting Technical With Ninja Gaiden; §Devil May Cry In Style; §God Of War And Its Intended Audience"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.gamedeveloper.com/game-platforms/combat-canceled-i-god-of-war-i-action-game-design",
    "checked_at": "2026-12-24",
    "attribution": "Eric Williams",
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
    "Eric Williams는 특정 구간 취소와 전체 구간 취소를 구별한다."
  ],
  "hypotheses": [
    "설계자는 기본 공격과 고위험 특수기의 취소 창을 비교하고 취소가 피해·회복 비용을 어떻게 바꾸는지 검증할 수 있다."
  ],
  "transferable_principles": [
    "취소 유형과 입력 처리 방식"
  ]
}
---

# 취소 유형과 입력 처리 방식

Eric Williams는 특정 구간 취소와 전체 구간 취소를 구별한다.

## 원문 설명

원문은 타격 전후의 허용 창과 입력을 예약하거나 즉시 실행하는 방법을 별도로 설명한다. 예시 Square01에서 공격 버튼은 타격 뒤까지 예약될 수 있지만 방어 입력은 전체 구간에서 즉시 취소한다. 같은 동작도 입력 종류별 취소 정책이 다르다.

## 적용과 검증

설계자는 기본 공격과 고위험 특수기의 취소 창을 비교하고 취소가 피해·회복 비용을 어떻게 바꾸는지 검증할 수 있다.

## 범위와 근거

2008년의 개발자 설명과 예시 스크립트다. 취소 경계의 포함 규칙과 실제 엔진 구현을 프로젝트 계약에 명시해야 한다. 조작이 빠를수록 항상 더 좋다는 결론은 아니다.

[원문](https://www.gamedeveloper.com/game-platforms/combat-canceled-i-god-of-war-i-action-game-design)의 What Is It, Exactly? 및 God Of War And Its Intended Audience을 대조한다. 그림·영상의 움직임은 직접 재생 검증하지 않았다.
