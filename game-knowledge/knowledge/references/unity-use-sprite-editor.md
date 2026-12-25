---
{
  "id": "unity-use-sprite-editor-review",
  "type": "Reference",
  "source_id": "unity-use-sprite-editor",
  "source": {
    "kind": "documentation",
    "title": "Cut out sprites from a texture (Sprite Editor)",
    "author": "Unity Technologies",
    "url": "https://docs.unity3d.com/Manual/sprite/sprite-editor/use-editor.html",
    "locator": "§Adjust the area of a single sprite; §Cut out multiple sprites from a single texture; §Slice into sprites automatically"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://docs.unity3d.com/Manual/sprite/sprite-editor/use-editor.html",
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
    "Unity는 SpriteRect로 이미지 영역을 정하고 여러 자동 분할 방식을 제공한다."
  ],
  "hypotheses": [
    "균등 격자와 불규칙 투명 경계의 시트를 나누어 처리하면 셀 정렬 오류를 줄일 수 있다."
  ],
  "transferable_principles": [
    "이미지 배치에 맞는 분할 기준을 선택하고 정렬은 별도로 검증한다."
  ]
}
---

# Cut out sprites from a texture (Sprite Editor)

Unity 6.7 User Manual 표시를 확인했다.

## 원문 관측 — Adjust the area of a single sprite / Cut out multiple sprites

Single은 전체 텍스처를 하나의 스프라이트로 다룬다. Sprite Editor의 파란 핸들로 SpriteRect를 조정하고 Apply로 저장한다. Multiple에서는 여러 사각형을 수동으로 만들거나 Slice로 나눌 수 있다.

## 원문 관측 — Slice into sprites automatically

| 방식 | 문서의 분할 기준 |
| --- | --- |
| Automatic | 투명 픽셀 경계 |
| Grid By Cell Size | 동일 크기 셀 |
| Grid By Cell Count | 행·열 개수 |
| Isometric Grid | 등각 다이아몬드 |

Automatic 이외의 선택은 빨간 외곽선 미리보기를 제공한다. 생성 뒤에도 선택한 스프라이트 영역을 조정할 수 있다. 이 절은 자동으로 발 피벗이나 공격 판정까지 정렬한다고 설명하지 않는다.

## 적용 가설과 예상 검증

균등 공격 시트는 고정 셀 방식으로 먼저 나누고, 프레임 번호와 빈 셀을 확인한다. 불규칙 시트는 투명 경계를 이용한 결과에서 몸체 일부가 잘리거나 서로 붙은 그림이 합쳐지지 않았는지 검사한다. Apply 전후에 실제로 저장된 사각형을 비교하고 재생 중 기준점 정렬은 별도 피벗 검증으로 넘긴다.

## 연결 개념과 원문 위치

- [관련 개념](../2d/sprite-pivot.md)
- [§Adjust the area of a single sprite; §Cut out multiple sprites from a single texture; §Slice into sprites automatically](https://docs.unity3d.com/Manual/sprite/sprite-editor/use-editor.html)

원문 전체의 로컬 저장 권한이 확인되지 않아 이 분석만 보존한다.
