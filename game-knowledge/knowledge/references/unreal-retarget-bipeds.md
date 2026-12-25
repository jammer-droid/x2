---
{
  "id": "unreal-retarget-bipeds-review",
  "type": "Reference",
  "source_id": "unreal-retarget-bipeds",
  "source": {
    "kind": "documentation",
    "title": "Retargeting Bipeds with IK Rig in Unreal Engine",
    "author": "Epic Games",
    "url": "https://dev.epicgames.com/documentation/en-us/unreal-engine/retargeting-bipeds-with-ik-rig-in-unreal-engine",
    "locator": "§Source and Target IK Rig Setup; §Retarget Root; §Retarget Chains"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://dev.epicgames.com/documentation/en-us/unreal-engine/retargeting-bipeds-with-ik-rig-in-unreal-engine",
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
    "IK Rig는 양쪽 골격의 루트와 관절 체인을 정의해 애니메이션을 공유한다."
  ],
  "hypotheses": [
    "비율과 계층이 비슷한 골격부터 대안을 비교하면 불필요한 리타게팅 설정을 줄일 수 있다."
  ],
  "transferable_principles": [
    "비율 전달의 기준 루트와 팔다리 체인을 명시한다."
  ]
}
---

# Retargeting Bipeds with IK Rig in Unreal Engine

직접 읽은 HTML 제목은 Unreal Engine 5.9 Documentation을 표시한다.

## 원문 관측 — Prerequisites / Source and Target IK Rig Setup

소스와 대상의 Skeletal Mesh마다 IK Rig가 필요하다. 문서는 계층과 비율이 크게 다른 이족 캐릭터를 대상으로 한다. 둘이 비슷하다면 Compatible Skeletons가 더 적합할 수 있다고 안내한다.

## 원문 관측 — Retarget Root / Retarget Chains

양쪽 IK Rig에서 Retarget Root를 지정한다. 일반적인 예시는 pelvis 또는 hip이며 루트 이동을 비례적으로 전달하는 기준이다. 애니메이션 트랙의 최상위 Root Bone과 Retarget Root가 언제나 같은 뼈라는 규칙은 아니다.

체인은 팔·다리·척추처럼 관절 묶음을 정의한다. 본 하나씩만 대응시키는 방식보다 다른 골격 구조를 유연하게 연결할 수 있다. 소스·대상 체인의 이름과 시작·끝을 확인하고 대응을 맞춘다. 자동 연결이 곧 올바른 자세를 보장하지는 않는다.

## 적용 가설과 예상 검증

기준 자세와 한 보행 주기를 먼저 비교한 뒤 큰 이동·회전 클립으로 범위를 넓힌다. 루트 이동 비율, 손과 발의 방향, 관절 과신전을 각각 확인한다. 전달은 성공했지만 발이 미끄러지면 원본 이동 속도와 보폭, 리타게팅 비율, 접지 보정을 분리해 진단한다. Retarget Root 설정 자체를 발 고정 솔버로 취급하지 않는다.

## 연결 개념과 원문 위치

- [관련 개념](../3d/retargeting.md)
- [§Source and Target IK Rig Setup; §Retarget Root; §Retarget Chains](https://dev.epicgames.com/documentation/en-us/unreal-engine/retargeting-bipeds-with-ik-rig-in-unreal-engine)

원문 전체의 로컬 저장 권한이 확인되지 않아 이 분석만 보존한다.
