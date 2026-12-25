---
{
  "id": "mda",
  "type": "Concept",
  "title": "MDA로 게임 경험 연결",
  "aliases": [
    "MDA로 게임 경험 연결",
    "mda"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [],
  "goals": [
    "규칙이 만드는 시간에 따른 행동과 원하는 플레이 경험을 연결한다."
  ],
  "applicable_when": [
    "규칙 변경이 원하는 플레이 경험으로 이어지는 경로를 설명하거나 검증할 때",
    "수치 변경의 성공을 단순 성능 개선과 구별해야 할 때"
  ],
  "avoid_when": [
    "원문의 경험 분류를 모든 게임에 적용하는 고정 점수표로 사용하려는 경우",
    "실제 플레이 관찰 없이 규칙만 보고 경험이 개선되었다고 확정하려는 경우"
  ],
  "related": [],
  "parameters": [
    {
      "id": "rule-change",
      "unit": "design description",
      "description": "검증할 규칙 변경"
    },
    {
      "id": "behavior-metric",
      "unit": "metric definition",
      "description": "관측할 행동의 측정 정의"
    },
    {
      "id": "experience-question",
      "unit": "question",
      "description": "사람이 평가할 경험 질문"
    }
  ],
  "validation": [
    "변경한 규칙, 관측된 행동, 플레이어의 평가를 각각 기록해 가설의 연결을 확인한다."
  ],
  "evidence": [
    "mda-paper"
  ]
}
---

# MDA로 게임 경험 연결

규칙이 만드는 시간에 따른 행동과 원하는 플레이 경험을 연결한다.

## 원문에서 확인한 내용

MDA PDF 2쪽은 Mechanics, Dynamics, Aesthetics를 구별한다. 설계자는 규칙에서 경험으로, 플레이어는 경험에서 규칙으로 접근한다.

## 적용과 해석

공격 준비 시간을 늘리면 긴장감이 늘 것이라는 문장은 검증할 가설이다. 입력 가능 시간과 적의 반응이 바뀌면 다른 행동이 나올 수 있으므로 중간 행동을 관찰해야 한다.

## 검증

변경한 규칙, 관측된 행동, 플레이어의 평가를 각각 기록해 가설의 연결을 확인한다.

## 적용 한계

Aesthetics는 그래픽 품질만 뜻하지 않는다. 원문의 경험 분류는 완결된 체크리스트가 아니다.

## 적용 사례와 예상 결과

공격 준비 시간을 늘리는 변경은 Mechanics다. 플레이어가 적의 행동을 기다리거나 안전거리를 확보하는 변화는 Dynamics다. 긴장감이 커졌다는 평가는 Aesthetics에 해당한다. 규칙 변경 뒤 회피만 늘고 공격을 포기한다면 원하는 경험과 연결되지 않았을 수 있다.

## 근거

- [MDA Framework](../../originals/mda-paper/MDA.pdf) · [원문](https://users.cs.northwestern.edu/~hunicke/MDA.pdf)
