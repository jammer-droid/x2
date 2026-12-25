---
{
  "id": "unity-sprite-editor-reference-review",
  "type": "Reference",
  "source_id": "unity-sprite-editor-reference",
  "source": {
    "kind": "documentation",
    "title": "Sprite Editor tab reference for the Sprite Editor window",
    "author": "Unity Technologies",
    "url": "https://docs.unity3d.com/Manual/sprite/sprite-editor/sprite-editor-window-reference.html",
    "locator": "§Sprite Editor tab reference > Sprite section table rows: Pivot, Pivot Unit Mode, Trim; §Locks dropdown"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://docs.unity3d.com/Manual/sprite/sprite-editor/sprite-editor-window-reference.html",
    "checked_at": "2026-12-24",
    "attribution": "Unity Technologies",
    "permitted_uses": {
      "analysis": "allowed",
      "local_storage": "unknown",
      "generation_input": "unknown",
      "commercial_use": "unknown",
      "modification": "unknown",
      "redistribution": "unknown"
    }
  },
  "observations": [
    "스프라이트 피벗은 변환 기준이며 단위와 원점이 명시되어 있다."
  ],
  "hypotheses": [
    "셀 크기와 피벗 단위를 고정하면 프레임 전환의 정렬 원인을 비교하기 쉽다."
  ],
  "transferable_principles": [
    "피벗 수치와 단위, 사각형 원점을 함께 기록한다."
  ]
}
---

# Sprite Editor tab reference for the Sprite Editor window

Unity 6.7 User Manual 표시를 확인했다. 버전 선택 목록의 다른 번호를 현재 문서 버전으로 취급하지 않는다.

## 원문 관측 — Sprite section / Locks dropdown

Pivot은 회전 같은 변환의 기준점이다. Custom을 고르면 직접 지정할 수 있다. Pivot Unit Mode의 Normalized는 스프라이트 왼쪽 아래를 (0,0), 오른쪽 위를 (1,1)로 삼는다. Pixels도 왼쪽 아래가 원점이며 픽셀 단위를 쓴다. Godot의 화면 Y 방향과 같은 좌표 규칙이라고 가정하지 않는다.

Trim은 불투명 영역의 가장자리로 스프라이트 사각형을 줄이며 Multiple 모드에서 사용할 수 있다. Locks는 이름·위치·테두리·피벗·생성 및 삭제 편집을 잠근다. Pivot을 잠그면 단위와 사용자 피벗 항목도 편집할 수 없게 된다.

## 적용 가설과 예상 검증

발 기준점을 맞출 때는 공통 셀을 유지한 버전과 Trim한 버전을 따로 비교한다. 각 프레임의 불투명 경계가 다르면 사각형에 대한 정규화 좌표가 같은 값이어도 그림 속 발의 위치는 달라질 수 있다. 이는 속성 의미로부터 도출한 적용 가설이며 문서가 특정 발 피벗을 권하는 것은 아니다.

검증자는 피벗의 수치·단위·스프라이트 사각형을 함께 기록하고 회전과 반전 뒤 기준 위치를 확인한다. 피벗 잠금을 해제하지 못해 값이 적용되지 않는 상황과 값은 적용되었지만 그림이 어긋난 상황을 구별한다.

## 연결 개념과 원문 위치

- [관련 개념](../2d/sprite-pivot.md)
- [§Sprite Editor tab reference > Sprite section table rows: Pivot, Pivot Unit Mode, Trim; §Locks dropdown](https://docs.unity3d.com/Manual/sprite/sprite-editor/sprite-editor-window-reference.html)

원문 전체의 로컬 저장 권한이 확인되지 않아 이 분석만 보존한다.
