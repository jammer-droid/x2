---
{
  "id": "coyote-time",
  "type": "Concept",
  "title": "코요테 타임",
  "aliases": [
    "코요테 타임",
    "coyote time"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "platformer"
  ],
  "goals": [
    "발판 가장자리를 떠난 직후의 점프 입력을 짧게 허용한다."
  ],
  "applicable_when": [
    "발판 가장자리에서 의도한 점프가 한두 프레임 늦어 실패하는 경우",
    "화면에서 접지가 끝난 시점과 플레이어가 인식한 시점의 차이를 완화할 때"
  ],
  "avoid_when": [
    "발판 이탈 즉시 낙하가 시작되어야 하는 명시적 규칙과 충돌하는 경우",
    "이중 점프·벽 점프의 소비 규칙이 정해지지 않아 추가 점프로 악용될 수 있는 경우"
  ],
  "related": [
    {
      "type": "enhances",
      "target": "variable-jump"
    }
  ],
  "parameters": [
    {
      "id": "grace-duration",
      "unit": "s",
      "description": "접지 종료 뒤 점프 허용 시간. tick 기반 구현은 tick 간격으로 환산한다."
    }
  ],
  "validation": [
    "발판 이탈 직전, 직후, 허용 시간 밖에서 동일 입력을 재생한다. 한 번의 자격으로 두 번 점프할 수 없는지도 검사한다."
  ],
  "evidence": [
    "celeste-forgiveness",
    "celeste-forgiveness-review"
  ]
}
---

# 코요테 타임

발판 가장자리를 떠난 직후의 점프 입력을 짧게 허용한다.

## 원문에서 확인한 내용

Maddy Thorson의 Celeste & Forgiveness §1은 지면을 막 떠난 상황의 늦은 점프를 허용한다고 설명한다. 해당 글은 수치 기준을 지정하지 않는다.

## 적용과 해석

구현자는 마지막 접지 시각과 현재 시각의 차이를 검사하고 점프 성공 시 자격을 소비할 수 있다. 이 방식은 원리를 구현하는 설계안이다.

## 검증

발판 이탈 직전, 직후, 허용 시간 밖에서 동일 입력을 재생한다. 한 번의 자격으로 두 번 점프할 수 없는지도 검사한다.

## 적용 한계

벽 점프·대시·이중 점프와의 우선순위는 원문만으로 결정되지 않는다.

## 적용 사례와 예상 결과

접지→발판 이탈→유예→만료 흐름을 시간선으로 기록한다. 유예 중 점프하면 공중 상태로 옮기며 유예를 즉시 소비한다. 시험자는 경계 직전·직후 두 입력 기록을 준비하고 한 tick 차이로 결과가 바뀌는 지점을 확인한다.

## 근거



- [Celeste의 점프 관용 분석](../references/celeste-forgiveness.md)
