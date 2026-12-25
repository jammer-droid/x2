---
{
  "id": "anticipation",
  "type": "Concept",
  "title": "공격 예고와 준비 동작",
  "aliases": [
    "공격 예고와 준비 동작",
    "anticipation",
    "telegraphing",
    "적 공격 가독성",
    "때리기 전에 알아보기 어렵다"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "피해가 발생하기 전에 공격의 종류·방향·시점을 전달해 대응 선택을 만든다."
  ],
  "applicable_when": [
    "적의 공격 종류나 대응 시점을 알아보기 어려운 경우"
  ],
  "avoid_when": [
    "단색 정지 화면만 통과하고 실제 카메라·배경·속도에서 읽힘을 확인하지 않은 경우"
  ],
  "related": [
    {
      "type": "enhances",
      "target": "melee-attack"
    },
    {
      "type": "uses",
      "target": "accessibility"
    }
  ],
  "parameters": [
    {
      "id": "warning_duration",
      "unit": "s",
      "description": "예고의 가시 지속 시간"
    }
  ],
  "validation": [
    "단독·다중 적 조건에서 실제 속도의 동작 구분과 대응 결과를 비교한다."
  ],
  "evidence": [
    "gdkeys-anatomy-attack",
    "gdkeys-anatomy-attack-review",
    "gd-enemy-telegraphing",
    "gd-enemy-telegraphing-review",
    "cobo-telegraphing",
    "cobo-telegraphing-review"
  ]
}
---

# 공격 예고와 준비 동작

피해가 발생하기 전에 공격의 종류·방향·시점을 전달해 대응 선택을 만든다.

예고는 위험 위치와 발동 시각을 전달한다. 설계자는 적의 포즈·지면 표시·효과가 실제 판정과 같은 방향과 범위를 알리는지 확인한다. 예고 길이는 플레이어가 알아보는 시간뿐 아니라 회피·방어가 효력을 갖기까지의 시간도 고려한다. 특정 글의 반응 시간 숫자를 모든 플레이어에게 고정하지 않는다.

검증자는 처음 보는 공격을 단독 제시하고 종류·위치를 인지한 시점과 대응 입력을 기록한다. 다음에는 다중 적과 다른 배경에서 반복한다. 알아보았지만 늦은 경우는 시간 예산을, 잘못 알아본 경우는 단서의 차별성을 조정한다. 이 절차는 자료들의 원리를 적용한 실험 설계다.

## 근거

- [Keys to Combat Design: Anatomy of an Attack](../references/gdkeys-anatomy-attack.md)
- [Enemy Attacks and Telegraphing](../references/gd-enemy-telegraphing.md)
- [Telegraphing attacks: how to warn players before a hit](../references/cobo-telegraphing.md)
