---
{
  "id": "davetech-screenshake-review",
  "type": "Reference",
  "source": {
    "kind": "article",
    "title": "Analysis of Screenshake Types",
    "author": "David Strachan",
    "url": "https://www.davetech.co.uk/gamedevscreenshake",
    "locator": "Magnitude / Diminishing; Direction; Screen Pause; GUI / HUD Vibrations"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.davetech.co.uk/gamedevscreenshake",
    "checked_at": "2026-12-24",
    "permitted_uses": {
      "analysis": "allowed",
      "local_storage": "unknown",
      "generation_input": "unknown",
      "commercial_use": "unknown",
      "modification": "unknown",
      "redistribution": "unknown"
    },
    "attribution": "David Strachan"
  },
  "observations": [
    "저자는 과장한 시각 예시로 감쇠·방향·화면 정지의 차이를 비교한다."
  ],
  "hypotheses": [
    "기준 카메라와 순간 오프셋을 분리하면 누적 표류를 피하기 쉽다.",
    "동일 타격에서 방향성·감쇠를 나누어 비교하면 정보 전달과 조준 부담을 구별할 수 있다."
  ],
  "transferable_principles": [
    "단발의 여운과 연타의 구분에 맞춰 지속 시간과 감쇠를 선택한다.",
    "정지 중 입력 처리와 제어 복귀를 함께 설계한다."
  ],
  "source_id": "davetech-screenshake"
}
---

# Analysis of Screenshake Types

저자는 과장한 시각 예시로 감쇠·방향·화면 정지의 차이를 비교한다.

## 원문 위치

[Magnitude / Diminishing, Direction, Screen Pause, GUI / HUD Vibrations](https://www.davetech.co.uk/gamedevscreenshake)에서 해당 내용을 확인한다.

## 적용 한계

GIF를 직접 재생해 감각을 평가한 결과가 아니다. 예제 수치는 권장 기본값이 아니다.

## 움직임과 감쇠

무작위 X/Y 흔들림은 축별 변위로 충격을 표현한다. 직전 화면 위치에서 계속 누적하면 기준 위치가 떠다닐 수 있다. 고정 기준 위치에 순간 오프셋을 더하는 적용 방식은 이 표류를 피하기 쉽다. 방향성 흔들림은 타격 방향을 읽는 단서가 될 수 있다.

큰 시작과 긴 감쇠는 단발의 여운을 만들고, 짧게 끊긴 흔들림은 연속 타격의 개별 순간을 구별하기 쉽다. 원문 시연은 차이가 보이도록 과장되었다. 강도나 시간은 실제 화면 크기와 조준 요구에 맞춰 별도로 결정한다.

## HUD와 화면 정지

고정된 HUD는 흔들리는 월드를 비교할 기준점을 제공한다. 조준점까지 흔들 경우 실제 탄도와 화면상의 방향이 일치하는지 확인해야 한다. 화면 정지는 카메라 변위와 별개로 게임 진행 자체를 잠시 멈추는 예시다. 원문은 정지 중 입력을 저장했다가 제어가 돌아오면 처리하도록 권한다.

특정 Actor만 멈추는 히트스톱은 이 원리를 확장한 적용 설계다. 어떤 시간 축이 멈추는지 명시하지 않으면 공격 애니메이션과 판정, UI, 네트워크 진행이 서로 어긋날 수 있다.

## 파형 선택과 시야 변화

회전·줌을 더할 때는 화면 가장자리의 정보와 조준 안정성을 함께 살핀다. 저자의 적용 설명은 과장된 시연에 대한 주관적 비교이며 특정 파형이 모든 게임에서 우월하다는 실험 결과가 아니다.

| 변화 방식 | 비교할 특성 | 적용 검증 |
| --- | --- | --- |
| 회전 | 화면 중심과 가장자리의 변위 차이 | 가장자리 정보와 조준 가독성 |
| 줌 | 화면 전체 크기 변화 | 목표 크기·시야 변화의 부담 |
| 사인파 | 연속적인 왕복 | 진동이 길어질 때 반복감 |
| 사각파 | 급격한 위치 전환 | 타격 구분과 시각 부담 |
| 노이즈 | 불규칙한 변위 | 기준 위치 복귀와 연타 가독성 |

이 표는 원문의 파형 비교를 학습에 옮긴 것이며 특정 파형의 보편적 우열을 뜻하지 않는다.

## 비교 방법

같은 공격을 고정된 카메라, 짧은 방향성 흔들림, 긴 감쇠 흔들림으로 나누어 비교한다. 타격 방향을 알아차리는지와 다음 목표를 조준하는 데 걸리는 시간을 함께 살핀다. 효과가 끝났을 때 기준 위치로 복귀해야 하며 연타 중에도 타격 간 구분이 남아야 한다. 접근성 설정으로 흔들림을 줄였을 때 공격 정보가 사라지는지도 확인한다.
