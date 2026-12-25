---
{
  "id": "unreal-behavior-tree-overview-review",
  "type": "Reference",
  "source_id": "unreal-behavior-tree-overview",
  "source": {
    "kind": "documentation",
    "title": "Behavior Tree in Unreal Engine - Overview",
    "author": "Epic Games",
    "url": "https://dev.epicgames.com/documentation/unreal-engine/behavior-tree-in-unreal-engine-overview",
    "locator": "Basics of Behavior Trees; Behavior Trees are Event-Driven; Services; Observer Aborts"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://dev.epicgames.com/documentation/unreal-engine/behavior-tree-in-unreal-engine-overview",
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
    "Blackboard는 판단에 필요한 키를 보관하고 트리는 Task를 선택한다. 조건 Decorator는 하위 분기의 실행 자격을 제어한다. 이벤트로 키가 바뀌면 관측 조건과 우선순위에 따라 실행 중 작업을 중단할 수 있다."
  ],
  "hypotheses": [
    "추적 중 표적이 사라지는 실험에서 Blackboard 변경, Decorator 판단, 기존 Task 중단을 순서대로 기록한다. 이 실험은 적용 제안이다. Observer Aborts의 설정에 따라 중단 범위가 달라지므로 기본값을 가정하지 않는다."
  ],
  "transferable_principles": [
    "Services는 분기가 실행되는 동안 정해진 간격으로 갱신한다. 이벤트 기반이라는 설명을 모든 작업에 주기 갱신이 없다는 뜻으로 확대하면 안 된다. Simple Parallel은 주 작업 하나와 보조 하위 트리를 조합한다. 논리적 동시 행동은 멀티스레드 실행 보장이 아니다."
  ]
}
---

# Unreal의 이벤트 기반 행동 트리

## 원문에서 확인한 흐름

Blackboard는 판단에 필요한 키를 보관하고 트리는 Task를 선택한다. 조건 Decorator는 하위 분기의 실행 자격을 제어한다. 이벤트로 키가 바뀌면 관측 조건과 우선순위에 따라 실행 중 작업을 중단할 수 있다.

## 조건과 한계

Services는 분기가 실행되는 동안 정해진 간격으로 갱신한다. 이벤트 기반이라는 설명을 모든 작업에 주기 갱신이 없다는 뜻으로 확대하면 안 된다. Simple Parallel은 주 작업 하나와 보조 하위 트리를 조합한다. 논리적 동시 행동은 멀티스레드 실행 보장이 아니다.

## 적용과 검증

추적 중 표적이 사라지는 실험에서 Blackboard 변경, Decorator 판단, 기존 Task 중단을 순서대로 기록한다. 이 실험은 적용 제안이다. Observer Aborts의 설정에 따라 중단 범위가 달라지므로 기본값을 가정하지 않는다.

## 근거

[Behavior Tree in Unreal Engine - Overview](https://dev.epicgames.com/documentation/unreal-engine/behavior-tree-in-unreal-engine-overview)의 Basics of Behavior Trees; Behavior Trees are Event-Driven; Services; Observer Aborts 절을 대조했다. Unreal Engine 5.9 문서 기준이다.
