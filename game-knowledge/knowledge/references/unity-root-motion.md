---
{
  "id": "unity-root-motion-review",
  "type": "Reference",
  "source_id": "unity-root-motion",
  "source": {
    "kind": "documentation",
    "title": "How Root Motion works (Unity Manual)",
    "author": "Unity Technologies",
    "url": "https://docs.unity3d.com/Manual/RootMotion.html",
    "locator": "§Body Transform; §Root Transform; §Root Transform Rotation; §Root Transform Position (Y); §Root Transform Position (XZ); §Loop Pose; §Generic Root Motion and Loop Pose"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://docs.unity3d.com/Manual/RootMotion.html",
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
    "Humanoid의 Body Transform과 런타임 Root Transform은 역할이 다르며 Bake Into Pose는 이동 성분의 보존 위치를 바꾼다."
  ],
  "hypotheses": [
    "Idle·보행·점프 클립을 나누어 루트 성분을 검증하면 드리프트와 높이 변화의 원인을 구별할 수 있다."
  ],
  "transferable_principles": [
    "클립 종류에 따라 자세와 GameObject 이동 성분을 분리한다."
  ]
}
---

# How Root Motion works (Unity Manual)

Unity 6.7 User Manual 표시를 확인했다.

## 원문 관측 — Body Transform / Root Transform

Humanoid의 Body Transform은 질량 중심과 방향을 나타내며 Avatar T-pose를 기준으로 한다. 런타임 Root Transform의 프레임별 변화가 GameObject의 움직임에 적용된다. Generic은 Humanoid의 Body Transform 대신 선택한 Root Node를 사용하는 별도 경로이므로 같은 기준으로 해석하지 않는다.

## 원문 관측 — Root Transform Position (Y) / Position (XZ)

Y의 Bake Into Pose를 끄면 애니메이션이 GameObject 높이를 바꿀 수 있다. Feet 기준은 매 프레임 가장 낮은 발 Y를 기준으로 삼아 블렌딩에서 떠 보이는 문제를 줄인다. 지형을 감지해 발을 자동으로 고정한다는 뜻은 아니다.

XZ Bake Into Pose는 Idle에서 작은 수평 변화가 반복 누적되는 드리프트를 막는 용도로 설명된다. Root Rotation 설정도 함께 확인해야 하며 방향을 바꾸는 클립과 계속 같은 방향을 보는 클립을 일괄 처리하지 않는다.

## 원문 관측 — Loop Pose / 적용 검증

Loop Pose는 루트 기준의 시작·끝 상대 자세 차이를 클립 전체에 분배한다. 검증자는 반복 경계의 발 위치와 GameObject 누적 변위를 따로 비교한다. 자세가 부드러워졌다는 이유만으로 이동 궤적까지 원래 의도와 같다고 판정하지 않는다.

점프의 Y 이동을 애니메이션에 맡길지 물리에 맡길지는 프로젝트 결정이다. 두 경로가 같은 높이를 중복 적용하지 않도록 클립별 설정과 이동 소유권을 함께 기록한다.

## 연결 개념과 원문 위치

- [관련 개념](../3d/root-motion.md)
- [§Body Transform; §Root Transform; §Root Transform Rotation; §Root Transform Position (Y); §Root Transform Position (XZ); §Loop Pose; §Generic Root Motion and Loop Pose](https://docs.unity3d.com/Manual/RootMotion.html)

원문 전체의 로컬 저장 권한이 확인되지 않아 이 분석만 보존한다.
