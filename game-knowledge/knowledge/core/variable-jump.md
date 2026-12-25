---
{
  "id": "variable-jump",
  "type": "Concept",
  "title": "가변 점프",
  "aliases": [
    "가변 점프",
    "variable jump",
    "점프 조작감"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "platformer"
  ],
  "goals": [
    "점프 버튼을 누르는 시간으로 점프 궤적을 조절한다."
  ],
  "applicable_when": [
    "같은 점프로 낮은 장애물과 높은 발판을 모두 넘겨야 할 때",
    "버튼 유지 시간으로 착지 위치를 조절하게 할 때"
  ],
  "avoid_when": [
    "고정 궤적이 퍼즐 해법이나 리듬 판정의 기준인 경우",
    "입력 유지가 어려운 사용자를 위한 대체 조작 없이 유지 시간을 필수 숙련 요소로 강제하는 경우"
  ],
  "related": [
    {
      "type": "uses",
      "target": "acceleration"
    }
  ],
  "parameters": [
    {
      "id": "hold-duration",
      "unit": "ms",
      "description": "점프 상승을 연장하는 입력 유지 시간"
    },
    {
      "id": "initial-speed",
      "unit": "px/s",
      "description": "점프 초기 수직 속도"
    },
    {
      "id": "gravity",
      "unit": "px/s²",
      "description": "수직 가속도"
    }
  ],
  "validation": [
    "짧게 누르기와 길게 누르기의 최고점, 체공 시간, 착지 위치를 같은 조건에서 비교한다."
  ],
  "evidence": [
    "ex-walking-04",
    "ex-walking-06"
  ]
}
---

# 가변 점프

점프 버튼을 누르는 시간으로 점프 궤적을 조절한다.

## 원문에서 확인한 내용

예제 04는 위쪽 속도와 중력을 사용한다. 06은 눌림 초기의 제한 시간 동안 위쪽 속도를 다시 지정한다.

## 적용과 해석

원본의 속도 재지정 방식은 지속적인 힘을 가하는 모델과 결과가 다르다. 재현할 때 업데이트 순서와 중력 적용 순서를 보존한다.

## 검증

짧게 누르기와 길게 누르기의 최고점, 체공 시간, 착지 위치를 같은 조건에서 비교한다.

## 적용 한계

원본은 Phaser 시연이다. 프로젝트 좌표계와 tick 간격에 맞춘 수치 변환이 필요하다.

## 적용 사례와 예상 결과

원본 06은 최대 150ms 동안 y속도를 −700으로 다시 지정한다. 접지 때 점프 가능 횟수를 2로 복구하고 키를 뗄 때 차감하는 규칙도 함께 들어 있다. 포인터 입력의 시간 판정에는 1000/60ms 보정이 있다. 키보드와 포인터를 비교할 때 이 조건을 빼면 원본 재현이 달라진다. 코요테 타임과 착지 예약을 추가하는 작업은 별도 메커닉이다.

## 근거

- [Jumping](../../originals/ex-walking-04/ex-walking-04.js) · [원문](https://gamemechanicexplorer.com/source/ex-walking-04.js)
- [Variable jump height](../../originals/ex-walking-06/ex-walking-06.js) · [원문](https://gamemechanicexplorer.com/source/ex-walking-06.js)
