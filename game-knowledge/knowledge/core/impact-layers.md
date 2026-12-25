---
{
  "id": "impact-layers",
  "type": "Concept",
  "title": "타격 이펙트 레이어",
  "aliases": [
    "타격 이펙트 레이어",
    "impact layers",
    "impact-burst"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "충돌 순간의 빛·형태·움직임을 여러 시간 곡선으로 조합한다."
  ],
  "applicable_when": [
    "접촉 지점·타격 방향·여운을 단일 효과로 모두 읽히기 어려운 경우",
    "타격 판정과 시각 효과의 시작·정점·소멸을 분리해 조절할 때"
  ],
  "avoid_when": [
    "추가 레이어가 목표와 판정을 가리지만 전달하는 정보가 없는 경우",
    "점멸·밝기 중첩의 부담을 검사하지 않은 채 레이어 수만 늘리는 경우"
  ],
  "related": [
    {
      "type": "uses",
      "target": "object-pool"
    },
    {
      "type": "validated_by",
      "target": "accessibility"
    },
    {
      "type": "visualized_by",
      "target": "particle-burst"
    }
  ],
  "parameters": [
    {
      "id": "start-time",
      "unit": "s",
      "description": "각 레이어가 나타나는 상대 시점"
    },
    {
      "id": "duration",
      "unit": "s",
      "description": "레이어 지속 시간"
    },
    {
      "id": "scale",
      "unit": "ratio",
      "description": "레이어 크기 배율"
    },
    {
      "id": "alpha",
      "unit": "ratio 0..1",
      "description": "레이어 불투명도"
    }
  ],
  "validation": [
    "타격 프레임과 효과 시작 프레임을 대조하고 레이어를 하나씩 끄면서 기여를 확인한다."
  ],
  "evidence": [
    "ex-lightning-04",
    "effekseer-hit",
    "effekseer-hit-review"
  ]
}
---

# 타격 이펙트 레이어

충돌 순간의 빛·형태·움직임을 여러 시간 곡선으로 조합한다.

## 원문에서 확인한 내용

Watson의 번개 예제는 번개 알파 변화, 흰색 플래시, 카메라 왕복 트윈을 별도로 실행한다.

## 적용과 해석

각 레이어의 시작·정점·소멸 시각을 나누면 타격 판정과 시각적 강조가 어긋나는 원인을 찾기 쉽다. 이 타이밍 계약은 적용 설계다.

## 검증

타격 프레임과 효과 시작 프레임을 대조하고 레이어를 하나씩 끄면서 기여를 확인한다.

## 적용 한계

플래시와 흔들림은 접근성 부담을 만들 수 있다. 예제의 점멸 수치가 보편적으로 적합하다는 근거는 없다.

## 적용 사례와 예상 결과

접촉 표시 노드는 판정 순간에 나타나고 확산 노드는 짧게 퍼진 뒤 사라지는 식으로 역할을 나눌 수 있다. 이 구성은 설계 제안이다. 각 노드를 끈 녹화를 비교해 공격 방향과 접촉 위치를 여전히 읽을 수 있는지 평가한다.

## 근거

- [With shake and flash](../../originals/ex-lightning-04/ex-lightning-04.js) · [원문](https://gamemechanicexplorer.com/source/ex-lightning-04.js)

- [Effekseer 베기 타격 효과 분석](../references/effekseer-hit.md)
