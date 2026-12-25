---
{
  "id": "btcpp-intro-basics-review",
  "type": "Reference",
  "source_id": "btcpp-intro-basics",
  "source": {
    "kind": "documentation",
    "title": "BehaviorTree.CPP: Introduction to BTs (Basic Concepts)",
    "author": "Davide Faconti and BehaviorTree.CPP contributors",
    "url": "https://www.behaviortree.dev/docs/learn-the-basics/BT_basics/",
    "locator": "Basic Concepts; Types of nodes; First ControlNode: Sequence; Second ControlNode: Fallback"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.behaviortree.dev/docs/learn-the-basics/BT_basics/",
    "checked_at": "2026-12-24",
    "attribution": "Davide Faconti and BehaviorTree.CPP contributors",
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
    "tick은 노드 콜백을 호출한다. 노드는 SUCCESS, FAILURE, RUNNING으로 결과를 전달한다. Sequence는 자식 성공 시 다음 자식으로 진행하고 실패 시 중단한다. Fallback은 실패한 대안 다음으로 넘어가며 성공한 대안에서 멈춘다."
  ],
  "hypotheses": [
    "공격 전에 접근하는 Sequence를 시험한다. 접근이 Running인 동안 공격을 시작하지 않고, 실패 시 정리 동작이 필요한지 따로 검사한다. 중단과 자원 정리의 실제 구현은 사용하는 노드 종류에서 확인해야 한다. 이 검증 절차는 원문을 게임에 적용한 제안이다."
  ],
  "transferable_principles": [
    "Condition은 시스템을 변경하지 않고 RUNNING도 반환하지 않는다. 동기 Action은 완료할 때까지 트리를 막으며 비동기 Action은 RUNNING 뒤 다시 tick되어 결과를 전달할 수 있다. 문서의 간단한 냉장고 예시는 RUNNING을 생략한다. 실패 때문에 정리 작업이 건너뛰어지는 사례도 있으므로 마지막 자식이 항상 실행된다고 가정하지 않는다."
  ]
}
---

# BehaviorTree.CPP의 상태와 제어 흐름

## 원문에서 확인한 흐름

tick은 노드 콜백을 호출한다. 노드는 SUCCESS, FAILURE, RUNNING으로 결과를 전달한다. Sequence는 자식 성공 시 다음 자식으로 진행하고 실패 시 중단한다. Fallback은 실패한 대안 다음으로 넘어가며 성공한 대안에서 멈춘다.

## 조건과 한계

Condition은 시스템을 변경하지 않고 RUNNING도 반환하지 않는다. 동기 Action은 완료할 때까지 트리를 막으며 비동기 Action은 RUNNING 뒤 다시 tick되어 결과를 전달할 수 있다. 문서의 간단한 냉장고 예시는 RUNNING을 생략한다. 실패 때문에 정리 작업이 건너뛰어지는 사례도 있으므로 마지막 자식이 항상 실행된다고 가정하지 않는다.

## 적용과 검증

공격 전에 접근하는 Sequence를 시험한다. 접근이 Running인 동안 공격을 시작하지 않고, 실패 시 정리 동작이 필요한지 따로 검사한다. 중단과 자원 정리의 실제 구현은 사용하는 노드 종류에서 확인해야 한다. 이 검증 절차는 원문을 게임에 적용한 제안이다.

## 근거

[BehaviorTree.CPP: Introduction to BTs (Basic Concepts)](https://www.behaviortree.dev/docs/learn-the-basics/BT_basics/)의 Basic Concepts; Types of nodes; First ControlNode: Sequence; Second ControlNode: Fallback 절을 대조했다. BehaviorTree.CPP 4.11 문서 기준이다.
