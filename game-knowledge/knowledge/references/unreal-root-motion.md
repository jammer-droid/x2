---
{
  "id": "unreal-root-motion-review",
  "type": "Reference",
  "source_id": "unreal-root-motion",
  "source": {
    "kind": "documentation",
    "title": "Root Motion in Unreal Engine",
    "author": "Epic Games",
    "url": "https://dev.epicgames.com/documentation/en-us/unreal-engine/root-motion-in-unreal-engine",
    "locator": "§Overview > Root Bone; §Root Motion; §Enabling Root Motion > Animation Sequence; §Enabling Root Motion > Animation Blueprint"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://dev.epicgames.com/documentation/en-us/unreal-engine/root-motion-in-unreal-engine",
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
    "루트 변위의 추출과 캐릭터 적용은 별도 모드 선택이며 물리 상태와 성능에 영향을 받는다."
  ],
  "hypotheses": [
    "시각적 루트 제거와 실제 이동 적용을 구분해 검사하면 이중 이동과 제자리 재생 오류를 진단할 수 있다."
  ],
  "transferable_principles": [
    "루트 변위 추출과 몸체 적용, 물리 상태를 구분한다."
  ]
}
---

# Root Motion in Unreal Engine

직접 읽은 HTML 제목은 Unreal Engine 5.9 Documentation을 표시한다.

## 원문 관측 — Root Bone / Animation Sequence

Root Bone은 전체 골격의 기준점이며 애니메이션에 이동을 담을 수 있다. Sequence의 Enable Root Motion과 Root Motion Root Lock을 확인한다. Root Lock은 기준 자세, 애니메이션 첫 프레임, 메시 상대 원점 중 어느 위치에 뼈대를 고정할지 정한다. Use Normalized Root Motion Scale은 추출 결과에 (1,1,1) 스케일을 적용한다.

## 원문 관측 — Animation Blueprint / Results

| 모드 | 동작 |
| --- | --- |
| No Root Motion Extraction | 루트 뼈대의 움직임을 유지 |
| Ignore Root Motion | 추출해 뼈대에서 제거하지만 캐릭터에 미적용 |
| Root Motion from everything | 최종 자세에 기여하는 에셋들의 루트 변위를 가중치로 혼합 |
| Root Motion from Montages Only | 활성화된 Montage에서만 추출 |

문서는 Everything이나 Montages 모드에서 Animation Graph가 Worker Thread 대신 Game Thread에서 갱신되는 비용을 경고한다. Walking/Falling 상태는 루트 Z 이동을 무시하고 중력을 적용하며 Flying은 전체 루트 이동을 적용하고 중력을 무시한다.

## 적용 가설과 예상 검증

동일 클립에서 추출 전후 뼈대와 캐릭터 위치를 따로 기록한다. 모드 변경으로 제자리 뼈대 재생과 실제 몸체 이동의 조합이 바뀌는지 확인한다. 계단·낙하·비행을 각각 시험하고 수직 이동이 항상 같은 방식으로 적용된다고 가정하지 않는다. 이동 품질과 함께 Game Thread 비용을 측정해야 한다.

## 연결 개념과 원문 위치

- [관련 개념](../3d/root-motion.md)
- [§Overview > Root Bone; §Root Motion; §Enabling Root Motion > Animation Sequence; §Enabling Root Motion > Animation Blueprint](https://dev.epicgames.com/documentation/en-us/unreal-engine/root-motion-in-unreal-engine)

원문 전체의 로컬 저장 권한이 확인되지 않아 이 분석만 보존한다.
