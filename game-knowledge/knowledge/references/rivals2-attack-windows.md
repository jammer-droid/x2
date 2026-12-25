---
{
  "id": "rivals2-attack-windows-review",
  "type": "Reference",
  "source_id": "rivals2-attack-windows",
  "source": {
    "kind": "article",
    "title": "Setting up an Attack (Rivals 2 Workshop Docs)",
    "author": "Aether Studios",
    "url": "https://rivals2.com/workshop/knowledge-base/character-creation/setting-up-an-attack/",
    "locator": "§Hitbox Attributes; §On Hit Properties; §Attack Windows; §Hitbox Windows"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://rivals2.com/workshop/knowledge-base/character-creation/setting-up-an-attack/",
    "checked_at": "2026-12-24",
    "attribution": "Aether Studios",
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
    "공격 데이터는 판정 도형·피격 속성·시간 구간을 분리한다."
  ],
  "hypotheses": [
    "구간 기준 시간으로 판정을 표현하면 단계 전이와 취소의 검증 범위를 작게 만들 수 있다."
  ],
  "transferable_principles": [
    "공격 단계와 판정 활성 시간을 따로 표현한다.",
    "여러 도형에서 공유할 피격 속성을 이름으로 연결한다."
  ]
}
---

# Setting up an Attack (Rivals 2 Workshop Docs)

Rivals 2 워크숍의 공격 구조를 읽고 다른 프로젝트에 적용할 경계를 정리한다. 이 문서는 해당 게임의 Beta 모드 제작 계약이며 모든 액션 게임의 공통 규격은 아니다.

## 원문 관측 — Hitbox Attributes / On Hit Properties

Hitbox Attributes는 이름, 붙일 뼈대, 그 뼈대에서의 offset과 반지름을 갖는다. Hitbox Windows는 이 이름으로 도형을 켠다. On Hit Properties는 도형과 분리되어 여러 히트박스가 같은 피격 속성을 참조할 수 있다. 원문은 잡기 대신 넉백을 적용하려면 이 연결이 필요하다고 설명한다.

## 원문 관측 — Attack Windows / Hitbox Windows

Windows 배열의 각 항목은 공격 단계와 프레임 길이를 갖고 다음 구간으로 이어질 수 있다. 구간은 타이밍·취소·이동 데이터·히트박스 구간을 담는다. 동일 배열의 String Table Key는 고유해야 한다. 기본 사례는 Startup, Active, Recovery 세 단계다.

Start Frame은 현재 공격 구간 시작을 기준으로 한다. Active가 애니메이션 8프레임에 시작해도 Active 첫 순간의 히트박스 Start Frame은 0이다. 3으로 지정하면 구간 시작 뒤 3프레임이 지난 뒤 켜진다. Length in Frames의 0은 비활성을 뜻하지 않으며, 시작 조건을 만족한 뒤 해당 구간의 남은 지속 시간에 걸쳐 활성이라는 특수값이다.

## 적용 가설과 예상 검증

공격 구간이 바뀔 때 이전 구간의 도형을 닫는 계약을 추가한다면 취소 뒤 남는 판정을 검사하기 쉽다. 이는 프로젝트 설계안이다. 검증자는 동일한 Active 길이에서 Start Frame만 0과 3으로 바꿔 첫 활성 시점이 이동하는지 확인한다. 이름이 없는 히트박스 참조와 중복 구간 이름도 거부하도록 만들 수 있다.

이 페이지는 한 공격이 같은 대상에게 여러 번 피해를 줄지, 무적이 도형 감지와 피해 적용 중 어느 단계에 작용할지 정의하지 않는다. 그 정책을 이 문서의 규칙으로 추정하지 않는다.

## 연결 개념

- [근접 공격](../core/melee-attack.md)
- [히트 판정](../core/hit-detection.md)
- [애니메이션 캔슬](../core/animation-cancel.md)

## 원문 위치

[§Hitbox Attributes; §On Hit Properties; §Attack Windows; §Hitbox Windows](https://rivals2.com/workshop/knowledge-base/character-creation/setting-up-an-attack/)

원문 전체의 로컬 저장 권한은 확인되지 않아 분석 문서만 보존한다.
