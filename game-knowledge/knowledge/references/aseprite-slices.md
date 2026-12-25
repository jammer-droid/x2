---
{
  "id": "aseprite-slices-review",
  "type": "Reference",
  "source_id": "aseprite-slices",
  "source": {
    "kind": "documentation",
    "title": "Aseprite Docs: Slices",
    "author": "Aseprite contributors",
    "url": "https://aseprite.org/docs/slices",
    "locator": "§Slice Properties; §Exporting Slices"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://aseprite.org/docs/slices",
    "checked_at": "2026-12-24",
    "attribution": "Aseprite contributors",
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
    "Slice는 사각 영역·기준점·추가 정보를 저장할 수 있다."
  ],
  "hypotheses": [
    "내보낸 실제 메타데이터를 대조하면 편집기의 피벗과 게임 임포트 기준점 차이를 확인할 수 있다."
  ],
  "transferable_principles": [
    "편집기 속성과 실제 내보내기 필드를 대조한다."
  ]
}
---

# Aseprite Docs: Slices

페이지에 제품 버전 번호는 표시되지 않았다. 확인일은 2026-12-24다.

## 원문 관측 — Slice Properties

Slice 도구는 이름과 사용자 정보를 가진 영역을 지정한다. Slice Properties에는 캔버스 안의 bounds, 내부 사각형을 구분하는 9-slices, 그림의 중심 또는 바닥 기준을 표현하는 pivot이 있다. 이 세 값은 역할이 다르므로 같은 사각형 좌표로 합치지 않는다.

## 원문 관측 — Exporting Slices

각 Slice를 별도 스프라이트 파일로 내보내는 옵션은 `--split-slice`다. `--data` 또는 Sprite Sheet 내보내기의 JSON 옵션은 Slice 정보를 출력한다. 문서의 JSON 예시는 meta.slices 아래 keys에 frame, bounds, center를 보여 준다. 예시에 pivot 필드는 보이지 않으므로 해당 필드 이름과 형태를 이 예시만으로 확정할 수 없다.

## 적용 가설과 예상 검증

검증자는 작은 테스트 파일에서 프레임별 bounds와 pivot을 달리한 뒤 실제 내보내기 결과를 확인한다. 편집기 값과 JSON의 프레임·좌표를 대조하고 게임 임포터가 같은 기준점을 읽는지 확인한다. 피벗 메타데이터가 누락되면 기본값으로 조용히 대체하기보다 누락을 드러내는 검증을 둘 수 있다. 판정 도형의 기준점은 아트 Slice의 pivot과 별도 계약으로 관리한다.

## 연결 개념과 원문 위치

- [관련 개념](../2d/sprite-pivot.md)
- [§Slice Properties; §Exporting Slices](https://aseprite.org/docs/slices)

원문 전체의 로컬 저장 권한이 확인되지 않아 이 분석만 보존한다.
