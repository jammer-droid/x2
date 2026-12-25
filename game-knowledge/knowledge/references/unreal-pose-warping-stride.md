---
{
  "id": "unreal-pose-warping-stride-review",
  "type": "Reference",
  "source_id": "unreal-pose-warping-stride",
  "source": {
    "kind": "documentation",
    "title": "Pose Warping in Unreal Engine (Stride Warping)",
    "author": "Epic Games",
    "url": "https://dev.epicgames.com/documentation/unreal-engine/pose-warping-in-unreal-engine",
    "locator": "§Pose Warping Overview; §Pose Warping Nodes > Stride Warping; §Stride Warping properties"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://dev.epicgames.com/documentation/unreal-engine/pose-warping-in-unreal-engine",
    "checked_at": "2026-12-24",
    "attribution": "Epic Games",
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
    "Stride Warping은 이동 속도에 맞게 보폭을 조절하며 Graph와 Manual 평가가 다르다."
  ],
  "hypotheses": [
    "보폭 조절과 접지 고정을 분리해 비교하면 중첩 보정의 원인을 찾기 쉽다."
  ],
  "transferable_principles": [
    "보폭 변경과 발 고정 보정을 각각 측정한다."
  ]
}
---

# Pose Warping in Unreal Engine (Stride Warping)

직접 읽은 HTML 제목은 Unreal Engine 5.9 Documentation을 표시한다.

## 원문 관측 — Prerequisites / Pose Warping Overview

Animation Warping 플러그인이 필요하다. Pose Warping은 캡슐 이동과 자세를 맞추는 Orientation, Stride, Slope 계열을 포함한다. 이 문서는 그중 보폭을 다루는 Stride Warping을 중심으로 읽는다.

## 원문 관측 — Stride Warping properties

Manual은 직접 정한 방향·스케일로 동작을 조절한다. Graph에서는 현재 이동 속도와 루트 모션 속도를 사용하며, 문서의 비율은 LocomotionSpeed / RootMotionSpeed다. Stride Direction은 Manual에서 쓰는 속성이다. Min Locomotion Speed Threshold는 적용을 시작할 최소 이동 속도를 정한다. Stride Scale Modifier는 결과의 상한·하한과 보간을 조절한다.

이 비율은 속도가 0인 클립에 그대로 나눗셈을 넣으라는 보장이 아니다. 실제 노드의 설정과 루트 모션이 있는 애니메이션 전제를 확인해야 한다. 문서의 예제도 Root Motion이 활성화된 Sequence에서 시작한다.

## 적용 가설과 예상 검증

같은 클립을 여러 캡슐 속도로 이동시키고 접지 중 발의 화면 이동량을 비교한다. 속도를 바꿨을 때 보폭이 급격히 튀면 스케일 제한과 보간을 따로 시험한다. Speed Planting은 정지할 발의 고정, Stride Warping은 이동 속도에 맞춘 보폭 변경이므로 같은 기능으로 기록하지 않는다. 두 기능을 함께 켰을 때는 한쪽씩 끈 결과와 비교해 과신전과 발 고정을 검사한다.

## 연결 개념과 원문 위치

- [관련 개념](../3d/root-motion.md)
- [§Pose Warping Overview; §Pose Warping Nodes > Stride Warping; §Stride Warping properties](https://dev.epicgames.com/documentation/unreal-engine/pose-warping-in-unreal-engine)

원문 전체의 로컬 저장 권한이 확인되지 않아 이 분석만 보존한다.
