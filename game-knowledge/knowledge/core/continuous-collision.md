---
{
  "id": "continuous-collision",
  "type": "Concept",
  "title": "고속 투사체의 연속 충돌 감지",
  "aliases": [
    "연속 충돌 감지",
    "연속 충돌 검사",
    "터널링",
    "얇은 벽 통과",
    "고속 투사체",
    "벽 뚫림",
    "이동 구간 판정",
    "시작 겹침",
    "형상 캐스트",
    "CCD",
    "continuous collision detection",
    "tunneling",
    "swept shape",
    "shape cast",
    "ray cast",
    "cast_motion"
  ],
  "dimensions": [
    "2d"
  ],
  "genres": [],
  "goals": [
    "빠른 물체가 한 물리 tick 안에 얇은 벽을 통과할 때 시작 겹침과 이동 중 첫 접촉을 구분한다."
  ],
  "applicable_when": [
    "투사체의 이전 위치와 다음 위치에서는 아무것도 겹치지 않는데 그 사이에 벽이나 적이 있을 때",
    "탄환의 중심선은 비껴가지만 실제 반지름이 적에 닿을 수 있을 때"
  ],
  "avoid_when": [
    "생성 순간의 정적 겹침만 검사하거나 의도적으로 순간이동을 허용할 때",
    "회전·곡선 이동이나 두 물체의 동시 이동까지 한 번의 직선 검사로 해결하려 할 때"
  ],
  "related": [
    {
      "type": "uses",
      "target": "fixed-timestep"
    },
    {
      "type": "enhances",
      "target": "hit-detection"
    }
  ],
  "parameters": [
    {
      "id": "physics_rate",
      "unit": "Hz",
      "description": "초당 물리 갱신 횟수"
    },
    {
      "id": "speed",
      "unit": "px/s",
      "description": "직선 구간에서 투사체 중심의 속력"
    },
    {
      "id": "radius",
      "unit": "px",
      "description": "원형 투사체의 충돌 반지름"
    },
    {
      "id": "wall_thickness",
      "unit": "px",
      "description": "직각으로 통과하는 벽의 두께"
    },
    {
      "id": "cast_mode",
      "unit": "enum",
      "description": "비교할 끝점 검사, 중심선 검사 또는 도형의 이동 구간 검사"
    }
  ],
  "validation": [
    "같은 벽과 이동 구간에서 양 끝의 겹침, 중심선 교차, 반지름을 반영한 첫 접촉을 구분한다.",
    "처음부터 벽 안에 있는 경우와 경로 전체가 빈 경우를 구분하고, 충돌 누락·중복 피해·물리 처리 시간을 함께 기록한다."
  ],
  "evidence": [
    "godot-troubleshooting-physics-tunneling",
    "godot-rigidbody2d-continuous-cd",
    "godot-physicsdirectspacestate2d-casts"
  ]
}
---

# 고속 투사체의 연속 충돌 감지

투사체는 한 물리 tick 동안 얇은 벽의 한쪽에서 반대쪽으로 건너뛸 수 있다. 이때 두 끝점의 겹침만 검사하면 충돌을 놓친다. 연속 충돌 감지(CCD)는 이동 구간에서 어디까지 안전하게 갈 수 있는지 예측한다.

## Godot 2D 원문에서 확인한 범위

아래 XML은 Godot 엔진의 `master` 커밋 `1d0a6fe97e8e`, 튜토리얼은 godot-docs의 `master` 커밋 `a272665d4463`에 고정한 자료다. 모드와 반환값은 이 버전의 2D API에 한정한다.

[물리 문제 해결 문서의 Objects are passing through each other at high speeds 절](../../originals/godot-troubleshooting-physics-tunneling/godot-troubleshooting-physics.rst) 16~35행은 이 현상을 터널링이라 부른다. 문서는 CCD가 도움이 될 수 있다고 설명하며, 고정 벽을 두껍게 만들거나 속도에 따라 이동 물체의 도형을 늘리는 방법도 소개한다. 물리 갱신 빈도를 기본 60 Hz에서 120·180·240 Hz 등으로 높이면 CPU 부담이 커진다. 원문은 CCD가 필요한 속력의 하한을 제시하지 않는다.

[RigidBody2D XML](../../originals/godot-rigidbody2d-continuous-cd/godot-rigidbody2d.xml)의 `continuous_cd` 속성(178~181행)과 `CCDMode` 상수(319~327행)는 물리 엔진이 움직이는 강체에 적용된다.

| 모드 | XML 값 | 원문의 비용·정밀도 비교 |
| --- | --- | --- |
| `CCD_MODE_DISABLED` | 0, 기본값 | 가장 빠르지만 작고 빠른 물체의 충돌을 놓칠 수 있다. |
| `CCD_MODE_CAST_RAY` | 1 | 광선 검사는 도형 검사보다 빠르며 정밀도가 낮다. |
| `CCD_MODE_CAST_SHAPE` | 2 | 도형 검사는 세 모드 중 가장 느리고 정밀도가 높다. |

스크립트가 직접 이동 구간을 검사할 때는 [PhysicsDirectSpaceState2D XML](../../originals/godot-physicsdirectspacestate2d-casts/godot-physicsdirectspacestate2d.xml)의 질의 결과를 구별한다.

- `cast_motion`(15~21행)은 지정한 도형과 변위에 대해 **충돌 없이 이동 가능한 최대 비율**과 **충돌에 필요한 최소 비율**을 순서대로 반환한다. 두 값은 0~1 사이의 비율이다. 함수는 충돌을 감지하지 않으면 `[1.0, 1.0]`을 반환하며 시작부터 겹친 도형을 무시한다.
- `collide_shape`(34~41행)는 현재 겹친 도형 간의 접촉점 쌍을 반환한다. `intersect_shape`(124~134행)는 물체 ID와 도형 인덱스 등 식별 정보를 반환한다. `cast_motion`의 두 수만으로는 피해 대상을 알 수 없다.
- `intersect_ray`(101~112행)는 교점과 충돌 대상을 반환하고 교차가 없으면 빈 사전을 돌려준다. 광선이 내부에서 시작하고 `hit_from_inside`가 참이면 결과의 법선이 영벡터다.

## 투사체에 적용하는 설계 가설

1. 이동기는 한 tick의 시작 위치와 예정 변위를 구한다. 판정기는 사수를 제외하고 시작 위치의 겹침부터 검사한다. 벽 안에서 생성된 탄환은 이동하지 않고 소멸한다. 시작 겹침이 없고 변위가 0이면 이동 검사를 생략한다.
2. 판정기는 폭을 무시하는 탄환에는 중심선을, 반지름이 있는 탄환에는 도형이 이동하며 덮는 범위를 검사한다. 도형 검사에서 `[1, 1]`이면 이동기는 예정 변위를 적용한다. 충돌이 있으면 이동기는 시작 위치에 예정 변위와 안전 비율의 곱을 더한 지점까지만 움직인다.
3. 판정기는 최초 접촉 후보의 물체를 별도로 확인한다. 비관통탄은 벽과 적에 동시에 닿으면 벽에서 소멸하고, 적만 먼저 맞으면 한 번만 피해를 준다. 강체의 충돌 통지와 직접 질의를 함께 쓰더라도 같은 투사체의 피해를 두 번 확정하지 않는다.

## 기하 계산과 검증 조건

아래 수치는 정지한 직사각형 벽과 일정한 속도로 움직이는 원형 탄환의 **계산 예시**다. 벽은 x축 [9, 11] px, y축 [−4, 4] px를 차지한다. 탄환은 x = 0 px에서 오른쪽으로 1200 px/s의 속력으로 이동한다. 물리 갱신 빈도가 60 Hz이면 한 tick의 이동량은 20 px다.

| 비교 조건 | 기하학적 예상 결과 |
| --- | --- |
| 반지름 1 px, y = 0 | 시작과 끝에서는 겹치지 않는다. 중심선은 x = 9 px에서 벽을 지나지만 원은 x = 8 px에서 이미 닿는다. 이동량 대비 첫 접촉 비율은 각각 0.45와 0.40이다. |
| 반지름 1 px, y = 4.6 px | 중심선은 벽을 비껴간다. 원은 모서리와의 세로 간격이 0.6 px, 가로 간격이 0.8 px일 때 처음 닿는다. 중심의 x는 8.2 px이고 이동 비율은 0.41이다. |
| 반지름 1 px, y = 5.1 px | 원과 중심선 모두 벽에 닿지 않는다. 다른 장애물이 없으면 도형 질의는 `[1, 1]`을 반환해야 한다. |
| 시작 중심만 (10, 0) px로 변경 | 탄환은 시작부터 벽과 겹친다. 이동 질의에서 `[1, 1]`을 받더라도 시작 위치 검사가 이 겹침을 찾아야 한다. |
| y = 0에서 120 Hz로 변경 | 첫 tick 끝의 x는 10 px라서 끝점 검사도 벽을 찾는다. 시작 위치나 벽 배치가 달라지면 이 결과도 바뀔 수 있다. |

검증자는 같은 탄환 수와 경로에서 검사 방식만 바꿔 누락 횟수와 물리 처리 시간을 비교한다. 엔진의 안전·충돌 비율은 계산한 접촉 비율과 대조하되 두 반환값이 정확히 같다고 가정하지 않는다. 실제 Godot 실행 결과는 확인하지 않았다.
