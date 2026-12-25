---
{
  "id": "fixed-timestep",
  "type": "Concept",
  "title": "고정 간격 게임 루프",
  "aliases": [
    "고정 간격 게임 루프",
    "fixed timestep"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [],
  "goals": [
    "시뮬레이션의 시간 간격을 일정하게 유지하고 표시 빈도와 분리한다."
  ],
  "applicable_when": [
    "렌더 속도 변화가 물리 이동과 충돌 결과를 바꾸는 경우",
    "입력을 tick 단위로 기록·재생하고 일정한 시뮬레이션 간격이 필요한 경우"
  ],
  "avoid_when": [
    "기존 엔진이 이미 고정 업데이트를 소유하는데 독립 루프를 중첩하려는 경우",
    "고정 dt만으로 플랫폼 간 결정성이 보장된다고 가정하는 경우"
  ],
  "related": [
    {
      "type": "supported_by",
      "target": "gaffer-timestep-review"
    },
    {
      "type": "supported_by",
      "target": "gaffer-lockstep-review"
    }
  ],
  "parameters": [
    {
      "id": "tick-duration",
      "unit": "s",
      "description": "시뮬레이션의 고정 시간 간격"
    },
    {
      "id": "max-steps",
      "unit": "count/frame",
      "description": "렌더 프레임마다 수행할 최대 시뮬레이션 갱신 수"
    }
  ],
  "validation": [
    "렌더 빈도를 바꿔 동일 입력의 시뮬레이션 결과를 비교하고 과부하 상태에서 최대 반복 수가 지켜지는지 확인한다."
  ],
  "evidence": [
    "gpp-html-game-loop-html",
    "gaffer-timestep",
    "gaffer-lockstep",
    "gaffer-timestep-review",
    "gaffer-lockstep-review"
  ]
}
---

# 고정 간격 게임 루프

시뮬레이션의 시간 간격을 일정하게 유지하고 표시 빈도와 분리한다.

## 원문에서 확인한 내용

Gaffer의 Free the physics는 경과 시간을 누적하고 고정 간격만 소비한다. The final touch는 이전·현재 상태를 잔여 시간 비율로 보간한다.

## 적용과 해석

보간 결과는 표시용이다. 물리 상태에 다시 쓰면 다음 계산의 입력이 바뀐다. 처리 상한을 두는 경우 과부하 때 시간이 느려지는 비용을 명시한다.

## 검증

렌더 빈도를 바꿔 동일 입력의 시뮬레이션 결과를 비교하고 과부하 상태에서 최대 반복 수가 지켜지는지 확인한다.

## 적용 한계

고정 dt만으로 다른 CPU·컴파일러·빌드의 결정성이 보장되지 않는다.

## 적용 사례와 예상 결과

누적 시간이 0.025초이고 dt가 0.01초라면 시뮬레이션을 두 번 진행하고 0.005초를 남긴다. 표시 보간 비율은 0.5다. 이 예시에서 남은 시간으로 길이 0.005초의 추가 물리 스텝을 실행하면 완전 고정 간격 계약을 깨뜨린다.

## 근거

- [Game Loop](../../originals/game-programming-patterns/html/game-loop.html) · [원문](https://raw.githubusercontent.com/munificent/game-programming-patterns/898b1f2e1818c80d7eed5eba98e9903ec13b7771/html/game-loop.html)

- [고정 시간 간격 분석](../references/gaffer-timestep.md)
- [결정적 Lockstep 분석](../references/gaffer-lockstep.md)
