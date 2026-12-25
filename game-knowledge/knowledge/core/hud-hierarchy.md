---
{
  "id": "hud-hierarchy",
  "type": "Concept",
  "title": "HUD 정보 위계",
  "aliases": [
    "HUD 정보 위계",
    "체력 표시가 배경에 묻힌다",
    "정보 우선순위",
    "HUD hierarchy"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [],
  "goals": [
    "긴급한 플레이 정보를 조작을 방해하지 않고 전달한다."
  ],
  "applicable_when": [
    "전투 중 체력·탄약을 놓치거나 알림이 시야를 가리는 경우"
  ],
  "avoid_when": [
    "모든 정보를 같은 강도로 강조해 중요한 경고가 구별되지 않는 경우"
  ],
  "related": [
    {
      "type": "uses",
      "target": "accessibility"
    },
    {
      "type": "supported_by",
      "target": "godot-size-and-anchors"
    },
    {
      "type": "implemented_by",
      "target": "godot-gui-containers"
    }
  ],
  "parameters": [
    {
      "id": "cue_duration",
      "unit": "ms",
      "description": "중요 상태 변화의 표시 지속 시간"
    },
    {
      "id": "element_gap",
      "unit": "px",
      "description": "주변 요소 간 간격; 해상도와 배율을 함께 기록"
    },
    {
      "id": "contrast_ratio",
      "unit": "ratio",
      "description": "실제 배경 대비 전경 휘도비"
    }
  ],
  "validation": [
    "음소거·진동 없음·밝은 배경에서 중요한 정보의 인지와 오인식을 비교한다."
  ],
  "evidence": [
    "ps-returnal-ux",
    "gd-hud-peripheral",
    "gd-ui-information-presentation",
    "xag-102-contrast",
    "xag-103-additional-cues",
    "xag-109-objective-clarity",
    "ps-returnal-ux-review",
    "gd-hud-peripheral-review",
    "gd-ui-information-presentation-review",
    "xag-102-contrast-review",
    "xag-103-additional-cues-review",
    "xag-109-objective-clarity-review",
    "godot-size-and-anchors",
    "godot-gui-containers"
  ]
}
---

# HUD 정보 위계

HUD는 즉시 행동에 필요한 정보, 곧 확인할 정보, 나중에 읽을 정보를 구분해 표시한다.

## 설계 흐름

1. 설계자는 체력 위기·충전 완료·수집 로그의 긴급도를 정한다.
2. 설계자는 플레이어의 실제 시선과 행동에 맞춰 위치·간격·강도를 정한다.
3. 구현자는 앵커와 컨테이너로 다양한 화면에서 배치를 유지한다.
4. 검증자는 중요한 정보가 배경과 다른 알림에 묻히지 않는지 확인한다.

Returnal의 조준선 주변 배치는 해당 게임의 제작 사례다. 주변시 글은 세부·긴 텍스트·혼잡의 한계를 설명한다. 따라서 모든 정보를 중앙에 모으는 것이 기본 해법은 아니다. Godot 앵커는 위치 관계를, 컨테이너는 자식 배치를 담당하며 정보의 우선순위를 대신 결정하지 않는다.

## 적용 실험

같은 전투에서 체력 경고와 수집 알림이 동시에 발생하도록 한다. 플레이어가 회피를 계속하면서 위기를 알아차리는지, 수집 알림 때문에 표적을 놓치는지 관찰한다. 다음 실험에서는 수집 알림만 미루고 경고 인지와 조작 오류를 비교한다. 이 실험은 적용 제안이다.

색과 형태는 모두 시각 단서다. 비시각 채널의 필요성과 지원하지 않는 기기 조건을 별도로 점검한다. 대비 수치는 플랫폼·요소 크기·고대비 모드의 범위를 구분하고 실제 배경의 가장 불리한 부분에서 측정한다.

## 근거

- [Unpacking Returnal's UX design: Gameplay-first UI, retro-futuristic tech, and accessibility](../references/ps-returnal-ux.md)
- [Perceiving without looking: Designing HUDs for peripheral vision](../references/gd-hud-peripheral.md)
- [(UX Design) Balancing information and its expressiveness - Analysis of UI Information Presentation of Games](../references/gd-ui-information-presentation.md)
- [XAG 102: Contrast](../references/xag-102-contrast.md)
- [XAG 103: Additional cues](../references/xag-103-additional-cues.md)
- [XAG 109: Objective clarity](../references/xag-109-objective-clarity.md)
- [Godot 앵커 원본](../../originals/godot-size-and-anchors/godot-size-and-anchors.html)
- [Godot 컨테이너 원본](../../originals/godot-gui-containers/godot-gui-containers.html)
