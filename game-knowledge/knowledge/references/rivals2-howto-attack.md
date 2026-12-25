---
{
  "id": "rivals2-howto-attack-review",
  "type": "Reference",
  "source_id": "rivals2-howto-attack",
  "source": {
    "kind": "article",
    "title": "How to Make a Rivals 2 Attack (Rivals 2 Workshop Docs)",
    "author": "Aether Studios",
    "url": "https://rivals2.com/workshop/knowledge-base/character-creation/how-to-make-a-rivals-2-attack/",
    "locator": "Creating a basic grounded attack (steps 6 and 16, IASA/actionable 18, animation length 25); Creating a basic aerial attack (Groundedness, Landing Lag, Landing Lag Animation); Creating a basic recovery move (steps 7 and 9, Set Velocity and B-Reverse); Adding a projectile to an attack (Active 60, Destroy 10)"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://rivals2.com/workshop/knowledge-base/character-creation/how-to-make-a-rivals-2-attack/",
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
    "튜토리얼은 공격 구간·애니메이션 시간·행동 가능 시점을 별도로 설정한다.",
    "Air Only 공격 중 캐릭터가 접지하면 Landing Lag 상태로 전이한다. 전용 착지 후딜 애니메이션이 없으면 게임은 캐릭터 데이터의 기본 착지 후딜 애니메이션을 사용한다."
  ],
  "hypotheses": [
    "구간 길이와 행동 복귀 시점을 각각 기록하면 애니메이션 종료와 조작 복귀의 불일치를 설명할 수 있다."
  ],
  "transferable_principles": [
    "애니메이션 재생 길이와 IASA를 구별한다.",
    "히트박스 배열 순서의 우선순위를 검증한다.",
    "공중 공격의 착지 전이 조건과 착지 후 행동 제한, 표시할 애니메이션을 구별한다."
  ]
}
---

# How to Make a Rivals 2 Attack (Rivals 2 Workshop Docs)

Rivals 2의 제작 예시를 통해 공격 데이터가 실제 프레임 설정으로 이어지는 과정을 정리한다. 아래 숫자는 튜토리얼 사례이며 권장 기본값이 아니다.

## 원문 관측 — Creating a basic grounded attack

기본 공격의 설명상 프레임 데이터는 준비 5, 활성 3, 회복 18이다. 그러나 회복 애니메이션 길이는 25프레임이고 IASA Frame으로 18프레임에 행동 가능해진다. 따라서 Recovery의 Window Length Frames를 18로 옮기는 요약은 정확하지 않다.

Active의 세 Hitbox Windows는 Start Frame과 Length를 0으로 두어 구간 전체에 켜진다. 배열 앞쪽 도형이 먼저 충돌을 감지한다. 예시는 Base, Tip, Mid 순서다. 이 예시의 피격 속성은 하나이므로 우선순위는 적중 VFX 위치에 영향을 준다고 설명한다. 이를 모든 다중 히트박스의 피해 중복 방지 규칙으로 확대하지 않는다.

## 원문 관측 — Creating a basic aerial attack

캐릭터는 `Groundedness`가 `Air Only`인 공격 중 지면에 닿으면 `Landing Lag` 상태에 들어간다. `Landing Lag` 속성은 착지 후 행동이 제한되는 프레임 수를 정한다. 튜토리얼은 보통 7프레임 미만으로 설정하지 않는다고 설명한다. 이 수치는 관행이며 설정 가능한 최솟값을 뜻하지 않는다.

제작자가 `Landing Lag Animation`을 지정하지 않으면 게임은 캐릭터 데이터의 기본 착지 후딜 애니메이션을 재생한다.

## 원문 관측 — Creating a basic recovery move

Active 구간 시작에 속도를 지정하는 Set Velocity와 B-Reverse On Frame 0은 이 복귀 기술 절의 설정이다. 후자는 전체 Startup 동안 방향 반전을 허용한다. 이 설정을 앞의 기본 지상 공격 절에 속한 것으로 기록하지 않는다.

## 원문 관측 — Adding a projectile to an attack

발사체 예시는 Active 60프레임 뒤 Destroy 10프레임으로 전이한다. Active의 Const Velocity는 15cm/frame이며 수직 이동 없이 전진한다. 공격의 Active frame 0에 article을 생성한다. 게임의 프레임 시간과 좌표 단위 확인 없이 15를 초당 속도로 쓰면 다른 동작이 된다.

## 적용 가설과 예상 검증

검증자는 같은 공중 공격의 착지 시점과 `Landing Lag`을 고정하고 전용 애니메이션만 지정하거나 생략한다. 두 경우에 캐릭터가 다시 행동할 수 있는 프레임은 같고 재생하는 애니메이션만 달라지는지 확인한다.

검증자는 회복 애니메이션이 계속 재생되어도 IASA 시점에 새 행동이 허용되는지 기록한다. 세 도형이 함께 겹친 경우에는 선택된 도형과 VFX 생성 위치를 비교한다. 발사체는 구간 종료 시 Destroy로 한 번 전이하는지 확인한다. 취소 시 활성 도형과 발사체를 어떻게 처리할지는 프로젝트가 별도로 정할 계약이다.

## 연결 개념

- [근접 공격](../core/melee-attack.md)
- [공중 공격과 착지](../core/airborne-attack.md)
- [투사체 발사와 조준](../core/projectile.md)
- [히트 판정](../core/hit-detection.md)
- [애니메이션 캔슬](../core/animation-cancel.md)

## 원문 위치

[Creating a basic grounded attack · Creating a basic aerial attack · Creating a basic recovery move · Adding a projectile to an attack](https://rivals2.com/workshop/knowledge-base/character-creation/how-to-make-a-rivals-2-attack/)

원문 전체의 로컬 저장 권한은 확인되지 않아 분석 문서만 보존한다.
