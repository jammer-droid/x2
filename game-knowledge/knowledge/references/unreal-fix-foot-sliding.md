---
{
  "id": "unreal-fix-foot-sliding-review",
  "type": "Reference",
  "source_id": "unreal-fix-foot-sliding",
  "source": {
    "kind": "documentation",
    "title": "Fix Foot Sliding with IK Retargeter in Unreal Engine",
    "author": "Epic Games",
    "url": "https://dev.epicgames.com/documentation/en-us/unreal-engine/fix-foot-sliding-with-ik-retargeter-in-unreal-engine",
    "locator": "§Source Animation Setup (Animation Data Modifier; Generate Speed Curve); §IK Rig Setup (Create FBIK; FBIK Settings); §Speed Planting in IK Retargeter"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://dev.epicgames.com/documentation/en-us/unreal-engine/fix-foot-sliding-with-ik-retargeter-in-unreal-engine",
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
    "Speed Planting은 발 속도 곡선으로 정지 구간을 찾아 대상 IK Goal을 고정한다."
  ],
  "hypotheses": [
    "접지 구간의 발 속도와 실제 미끄러짐을 함께 비교하면 임계값의 과도한 고정을 찾을 수 있다."
  ],
  "transferable_principles": [
    "정지 구간의 속도 곡선을 근거로 접지 임계값을 선택한다."
  ]
}
---

# Fix Foot Sliding with IK Retargeter in Unreal Engine

직접 읽은 HTML 제목은 Unreal Engine 5.9 Documentation을 표시한다.

## 원문 관측 — Source Animation Setup

문서는 다리 길이와 자세가 크게 다른 캐릭터 간 리타게팅에서 발이 미끄러지는 상황을 다룬다. IK Retargeter 작업과 IK Rig의 솔버 구성이 선행 조건이다. 소스의 각 발 뼈에 Motion Extractor Modifier를 넣고 Translation Speed, XYZ로 속도 곡선을 만든다. 예시 뼈는 ball_r과 ball_l이다.

Apply All Modifiers 뒤 곡선의 낮고 평평한 구간을 발이 정지한 시점으로 읽는다. 새 곡선은 Animation Sequence와 Skeleton을 변경하므로 둘 다 저장해야 한다.

## 원문 관측 — IK Rig Setup / Speed Planting in IK Retargeter

대상 다리에 IK Goals와 솔버를 둔다. 예시는 Full Body IK와 pelvis/hips 루트를 사용하지만 다른 솔버도 선택할 수 있다. 관절 회전이 뻣뻣하면 preferred angles 등 뼈 설정을 조절한다. 예시 각도를 다른 골격의 정답으로 복사하지 않는다.

각 체인에 Speed Planting을 켜고 생성한 곡선 이름을 연결한다. Speed Threshold는 낮은 평탄 구간보다 조금 높은 값을 택한다. 예시는 30이며 발이 부적절하게 풀리면 올려 보라고 설명한다. 원문이 밝히지 않은 단위를 임의로 붙이지 않는다.

## 적용 가설과 예상 검증

발을 고정해야 하는 구간과 들어야 하는 구간을 나누어 임계값 전후를 비교한다. 미끄러짐 감소만 보고 성공으로 판단하면 발을 들어야 하는 순간까지 붙잡는 과보정을 놓칠 수 있다. 이 방법은 이동 속도 불일치나 지형 높이까지 모두 해결하는 기능이 아니다.

## 연결 개념과 원문 위치

- [관련 개념](../3d/retargeting.md)
- [§Source Animation Setup (Animation Data Modifier; Generate Speed Curve); §IK Rig Setup (Create FBIK; FBIK Settings); §Speed Planting in IK Retargeter](https://dev.epicgames.com/documentation/en-us/unreal-engine/fix-foot-sliding-with-ik-retargeter-in-unreal-engine)

원문 전체의 로컬 저장 권한이 확인되지 않아 이 분석만 보존한다.
