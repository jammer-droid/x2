---
{
  "id": "gd-hud-peripheral-review",
  "type": "Reference",
  "source_id": "gd-hud-peripheral",
  "source": {
    "kind": "article",
    "title": "Perceiving without looking: Designing HUDs for peripheral vision",
    "author": "Robert Tilford (Player Research)",
    "url": "https://www.gamedeveloper.com/design/perceiving-without-looking-designing-huds-for-peripheral-vision",
    "locator": "§TL;DR version; §Our less-than-perfect peripheral vision; §Use big, stark HUD elements, with variations in brightness; §Avoid clutter; §Don't use strings of text; §Make use of motion and transient events to capture attention; §Conclusion"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.gamedeveloper.com/design/perceiving-without-looking-designing-huds-for-peripheral-vision",
    "checked_at": "2026-12-24",
    "attribution": "Robert Tilford (Player Research)",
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
    "Robert Tilford는 시선 주변부에서 세부 형태·색·긴 문자열을 읽기 어렵고 인접 요소의 혼잡이 인식을 방해한다고 설명한다. 크게 구분되는 명암, 충분한 간격, 짧은 변화 신호가 주변부 정보에 유용할 수 있다."
  ],
  "hypotheses": [
    "플레이어가 조준을 유지한 상태에서 탄약 위험을 알아차리는지 확인한다. 크기와 간격을 하나씩 바꿔 반응 지연과 오인식을 비교한다. 이 실험은 적용 설계이며 시력·시청 거리별 검증이 필요하다."
  ],
  "transferable_principles": [
    "모든 HUD를 크게 만들라는 권고가 아니다. 저자는 학습된 UI와 숙련 플레이어에게 더 유용할 수 있음을 명시한다. 긴 텍스트를 주변시로 읽게 만드는 설계는 피하고 중심 시야의 과밀도 함께 고려한다."
  ]
}
---

# 주변시로 읽는 HUD

## 원문에서 확인한 내용

Robert Tilford는 시선 주변부에서 세부 형태·색·긴 문자열을 읽기 어렵고 인접 요소의 혼잡이 인식을 방해한다고 설명한다. 크게 구분되는 명암, 충분한 간격, 짧은 변화 신호가 주변부 정보에 유용할 수 있다.

## 범위와 한계

모든 HUD를 크게 만들라는 권고가 아니다. 저자는 학습된 UI와 숙련 플레이어에게 더 유용할 수 있음을 명시한다. 긴 텍스트를 주변시로 읽게 만드는 설계는 피하고 중심 시야의 과밀도 함께 고려한다.

## 적용과 검증

플레이어가 조준을 유지한 상태에서 탄약 위험을 알아차리는지 확인한다. 크기와 간격을 하나씩 바꿔 반응 지연과 오인식을 비교한다. 이 실험은 적용 설계이며 시력·시청 거리별 검증이 필요하다.

## 근거

[Perceiving without looking: Designing HUDs for peripheral vision](https://www.gamedeveloper.com/design/perceiving-without-looking-designing-huds-for-peripheral-vision)의 Our less-than-perfect peripheral vision; Use big, stark HUD elements; Avoid clutter; Don’t use strings of text 절을 확인했다. 2026-12-24 열람 기준이며 도판의 동작을 직접 실행해 검증하지는 않았다.
