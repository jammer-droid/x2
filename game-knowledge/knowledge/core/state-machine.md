---
{
  "id": "state-machine",
  "type": "Concept",
  "title": "유한 상태 머신",
  "aliases": [
    "유한 상태 머신",
    "state machine"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [],
  "goals": [
    "현재 상태가 허용하는 입력과 전이를 명시한다."
  ],
  "applicable_when": [
    "현재 행동에 따라 허용 입력과 전이가 달라지고 조건 분기가 서로 얽힌 경우",
    "진입·종료 처리와 상태별 데이터의 수명을 명시해야 하는 경우"
  ],
  "avoid_when": [
    "독립적인 이동·무기·자세 축의 모든 조합을 하나의 상태 목록으로 펼쳐야 하는 경우",
    "단순한 조건 분기만으로 전이와 수명이 명확해 추가 상태 객체가 이익을 주지 않는 경우"
  ],
  "related": [
    {
      "type": "supported_by",
      "target": "gpp-html-state-html"
    }
  ],
  "parameters": [
    {
      "id": "transition-condition",
      "unit": "predicate",
      "description": "상태 전이 조건"
    },
    {
      "id": "entry-exit-actions",
      "unit": "action list",
      "description": "상태 진입·종료 때 실행할 처리"
    }
  ],
  "validation": [
    "각 상태에서 가능한 입력과 불가능한 입력을 재생하고 진입 효과가 한 번만 발생하는지 검사한다."
  ],
  "evidence": [
    "gpp-html-state-html"
  ]
}
---

# 유한 상태 머신

현재 상태가 허용하는 입력과 전이를 명시한다.

## 원문에서 확인한 내용

Game Programming Patterns의 State 장은 상태별 동작을 분리하고 상태 전이로 동작을 관리한다.

## 적용과 해석

이동과 공격처럼 독립된 축을 하나의 상태 조합으로 모두 펼치면 조합 수가 커진다. 실제로 함께 전이해야 하는 조건부터 상태 경계를 정한다.

## 검증

각 상태에서 가능한 입력과 불가능한 입력을 재생하고 진입 효과가 한 번만 발생하는지 검사한다.

## 적용 한계

단순한 조건 몇 개만으로 충분한 코드에는 상태 객체 계층이 불필요할 수 있다.

## 적용 사례와 예상 결과

대기 상태에서 공격 입력을 받으면 준비 상태, 준비가 끝나면 판정 상태, 이후 회복 상태로 전이할 수 있다. 이는 적용 예다. 회복 중 이동을 허용할지와 새 공격을 예약할지는 상태 이름만으로 결정되지 않으므로 명시적인 전이 조건을 둔다.

상태별 데이터도 수명에 맞춰 둔다. 예를 들어 공격 준비의 남은 시간은 공격 상태에 들어갈 때 초기화하고 나갈 때 더 이상 사용하지 않는다. 진입·종료 동작을 한 위치에서 관리하면 여러 전이 경로가 애니메이션 초기화나 효과 해제를 빠뜨릴 위험을 줄일 수 있다. 상태를 바꾸는 도중 같은 입력을 새 상태가 다시 소비하는지도 검사한다.

## 근거

- [State](../../originals/game-programming-patterns/html/state.html) · [원문](https://raw.githubusercontent.com/munificent/game-programming-patterns/898b1f2e1818c80d7eed5eba98e9903ec13b7771/html/state.html)
