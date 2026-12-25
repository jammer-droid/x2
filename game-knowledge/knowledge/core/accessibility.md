---
{
  "id": "accessibility",
  "type": "Concept",
  "title": "접근성 검증",
  "aliases": [
    "접근성 검증",
    "accessibility"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [],
  "goals": [
    "게임의 조작과 정보 전달을 다양한 플레이 조건에서 확인한다."
  ],
  "applicable_when": [
    "조작·텍스트·색·효과가 핵심 플레이 완료를 방해하는 장벽을 찾을 때",
    "흔들림·플래시를 줄여도 필수 정보가 유지되는지 확인할 때"
  ],
  "avoid_when": [
    "체크리스트 점수만으로 실제 장애인 플레이어의 사용성을 확정하려는 경우",
    "게임에 없는 기능의 항목까지 기계적으로 구현해 핵심 흐름을 복잡하게 만드는 경우"
  ],
  "related": [],
  "parameters": [
    {
      "id": "text-size",
      "unit": "px",
      "description": "실제 화면의 자막 크기"
    },
    {
      "id": "contrast",
      "unit": "ratio",
      "description": "전경과 배경의 대비"
    },
    {
      "id": "motion-intensity",
      "unit": "ratio",
      "description": "흔들림·이동 효과의 강도"
    },
    {
      "id": "input-mode",
      "unit": "enum",
      "description": "사용 가능한 입력 방식"
    }
  ],
  "validation": [
    "효과를 줄인 설정과 다른 입력 방식에서 핵심 목표를 완료할 수 있는지 관찰한다."
  ],
  "evidence": [
    "accessibility-checklist"
  ]
}
---

# 접근성 검증

게임의 조작과 정보 전달을 다양한 플레이 조건에서 확인한다.

## 원문에서 확인한 내용

공식 체크리스트와 Why and how는 게임에 맞는 항목을 선택하고 기획 초기부터 장애인 플레이어와 시제품을 시험하는 접근을 설명한다.

## 적용과 해석

흔들림·플래시를 줄여도 타격 정보를 읽을 수 있도록 형태와 시간 변화 등 다른 단서를 함께 확인한다. 체크리스트 통과만으로 실제 사용성을 확정하지 않는다.

## 검증

효과를 줄인 설정과 다른 입력 방식에서 핵심 목표를 완료할 수 있는지 관찰한다.

## 적용 한계

모든 게임에 모든 항목이 같은 중요도로 적용되지는 않는다.

## 적용 사례와 예상 결과

색으로만 공격 가능 상태를 알리는 화면에서 색 표현을 제거해 본다. 형태나 텍스트 단서가 함께 남아 상태를 구별할 수 있어야 한다는 검증 목표를 세울 수 있다. 이 시험은 해당 화면의 한 장벽만 다루며 전체 접근성을 판정하지 않는다.

## 근거

- [Game Accessibility Guidelines checklist](../../originals/accessibility-checklist/GAG-checklist.xlsx) · [원문](https://gameaccessibilityguidelines.com/GAG-checklist.xlsx)
