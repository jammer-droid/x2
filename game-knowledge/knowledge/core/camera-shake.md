---
{
  "id": "camera-shake",
  "type": "Concept",
  "title": "카메라 흔들림",
  "aliases": [
    "카메라 흔들림",
    "camera shake"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "카메라에 짧은 변위를 더해 충격의 방향과 세기를 전달한다."
  ],
  "applicable_when": [
    "충격의 방향·크기를 화면 변위로 보완할 필요가 있을 때",
    "공격 효과만으로 화면 밖 또는 큰 충격을 전달하기 어려운 경우"
  ],
  "avoid_when": [
    "정밀 조준이나 화면 가장자리 정보 읽기가 흔들림 때문에 방해받는 경우",
    "사용자가 효과 강도를 줄이거나 끌 수 없고 시각적 부담이 큰 경우"
  ],
  "related": [
    {
      "type": "enhances",
      "target": "impact-layers"
    }
  ],
  "parameters": [
    {
      "id": "amplitude",
      "unit": "px",
      "description": "화면 기준 변위. 월드 단위를 쓰면 카메라 투영 관계를 별도 기록한다."
    },
    {
      "id": "duration",
      "unit": "s",
      "description": "흔들림 지속 시간"
    },
    {
      "id": "decay",
      "unit": "ratio",
      "description": "시간에 따른 진폭 감쇠 비율"
    }
  ],
  "validation": [
    "효과 종료 후 기준 위치 복귀, 연타 중 화면 가독성, 조준점과 실제 탄도의 일치를 확인한다."
  ],
  "evidence": [
    "davetech-screenshake",
    "davetech-screenshake-review"
  ]
}
---

# 카메라 흔들림

카메라에 짧은 변위를 더해 충격의 방향과 세기를 전달한다.

## 원문에서 확인한 내용

DaveTech는 감쇠, 타격 방향, HUD 기준점, 이전 위치에서 누적할 때 생기는 표류를 구분한다.

## 적용과 해석

구현자는 안정된 기준 카메라 위치와 일시적 흔들림을 분리할 수 있다. 연타는 개별 타격이 구별되도록 지속 시간과 중첩 정책을 함께 조절한다.

## 검증

효과 종료 후 기준 위치 복귀, 연타 중 화면 가독성, 조준점과 실제 탄도의 일치를 확인한다.

## 적용 한계

비교 GIF는 원리가 잘 보이도록 과장되어 있다. 진폭을 그대로 기본값으로 사용하지 않는다.

## 적용 사례와 예상 결과

같은 카메라 기준점에서 오프셋을 계산하고 종료 시 오프셋을 0으로 돌린다. 누적 이동 구현과 비교하면 연속 타격 뒤 기준 위치가 달라지는지 바로 확인할 수 있다. 화면 픽셀 진폭은 해상도와 줌에 따라 체감이 달라진다.

## 근거



- [화면 흔들림과 정지 분석](../references/davetech-screenshake.md)
