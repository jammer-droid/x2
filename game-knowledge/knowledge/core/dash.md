---
{
  "id": "dash",
  "type": "Concept",
  "title": "대시",
  "aliases": [
    "대시",
    "dash",
    "빠른 접근",
    "회피 이동"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "캐릭터가 정해진 방향으로 짧게 이동해 접근과 회피의 시간 창을 만든다."
  ],
  "applicable_when": [
    "일반 이동과 구분되는 짧은 접근·회피 선택이 필요할 때"
  ],
  "avoid_when": [
    "입력 보존과 충전 회복 순서를 정의하지 않은 채 연속 대시를 허용할 때"
  ],
  "parameters": [
    {
      "id": "speed",
      "unit": "px/s",
      "description": "평면 대시 속도"
    },
    {
      "id": "duration",
      "unit": "s",
      "description": "대시 지속 시간"
    },
    {
      "id": "cooldown",
      "unit": "s",
      "description": "충전 한 개의 회복 간격"
    },
    {
      "id": "buffer_seconds",
      "unit": "s",
      "description": "대시 입력 유효 시간"
    }
  ],
  "evidence": [
    "godot-dash-dash2d",
    "godot-dash-readme"
  ],
  "related": [
    {
      "type": "uses",
      "target": "input-buffer"
    },
    {
      "type": "enhances",
      "target": "invincibility"
    },
    {
      "type": "visualized_by",
      "target": "root-motion"
    }
  ],
  "validation": [
    "동일 입력을 서로 다른 delta로 재생해 대시 구간 변위를 비교한다. 벽 앞에서는 변위가 잘려야 한다.",
    "충전이 없는 상태에서 만료 직전·직후 입력을 넣고 실행 횟수와 충전 소비를 확인한다.",
    "원문 코드의 기본값과 프레임률 주장은 출처 사례로 취급한다. 이 라이브러리는 Godot 실행 결과를 확인하지 않았다."
  ]
}
---

# 대시

캐릭터가 정해진 방향으로 짧게 이동해 접근과 회피의 시간 창을 만든다.

## 확인한 동작과 흐름

Cobo Makes Games의 Godot 확장 코드 `_start()`는 현재 대시 중인지와 충전 수를 확인한다. 함수는 입력 방향을 정규화하고, 입력이 없으면 시선 방향을 사용하며, 시선도 0이면 오른쪽을 택한다. 함수는 충전을 하나 소비하고 시작·종료 시각을 기록한다. `request()`는 즉시 시작할 수 없는 입력을 보관하고 `advance()`는 시간이 흐른 뒤 만료·충전 회복·실행 가능 여부를 처리한다.

```mermaid
flowchart LR
    A[입력] --> B{시작 가능}
    B -->|가능| C[방향 확정과 충전 소비]
    B -->|불가| D[입력 예약]
    D --> E{예약 만료}
    E -->|아니오| B
    E -->|예| F[예약 폐기]
    C --> G[정해진 시간 이동]
```

`velocity_or()`는 양수 delta를 받으면 해당 프레임의 남은 대시 시간과 걷기 시간을 나누어 속도를 혼합한다. 호출자는 대시 노드가 시간을 진행하기 전에 이 함수를 호출해야 한다. 기본값 520 px/s와 0.16 s를 곱한 대시 구간 변위는 장애물이 없을 때 83.2 px다. 마지막 프레임의 걷기 변위까지 더한 전체 이동 거리와는 구분해야 한다.

## 적용과 검증

프로젝트는 충돌 이동 함수가 실제 허용한 변위를 적용하고 벽을 통과하지 않는지 확인한다. 2D 코드의 방향·시간 원리는 3D 이동 평면에도 적용할 수 있으나 카메라 방향과 높이 축은 별도 설계다.

- 동일 입력을 서로 다른 delta로 재생해 대시 구간 변위를 비교한다. 벽 앞에서는 변위가 잘려야 한다.
- 충전이 없는 상태에서 만료 직전·직후 입력을 넣고 실행 횟수와 충전 소비를 확인한다.
- 원문 코드의 기본값과 프레임률 주장은 출처 사례로 취급한다. 이 라이브러리는 Godot 실행 결과를 확인하지 않았다.

## 근거

[대시 코드](../../originals/godot-dash-dash2d/godot-dash-dash2d.gd)의 `_start`, `request`, `advance`, `velocity_or`와 [제작자 설명](../../originals/godot-dash-readme/godot-dash-readme.md)의 Use 절을 대조한다. 이 자료는 Cobo Makes Games의 확장이며 Godot 공식 예제라는 의미는 없다.
