---
{
  "id": "btcpp-tutorial-first-tree-review",
  "type": "Reference",
  "source_id": "btcpp-tutorial-first-tree",
  "source": {
    "kind": "documentation",
    "title": "BehaviorTree.CPP: 01. Your first Behavior Tree",
    "author": "Davide Faconti and BehaviorTree.CPP contributors",
    "url": "https://www.behaviortree.dev/docs/tutorial-basics/tutorial_01_first_tree/",
    "locator": "How to create your own ActionNodes; Create a tree dynamically with an XML"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.behaviortree.dev/docs/tutorial-basics/tutorial_01_first_tree/",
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
    "사용자 행동은 상속한 ActionNode의 tick 콜백이나 등록한 callable로 연결한다. 노드 등록 ID는 XML 요소 이름과 일치해야 한다. 인스턴스 name은 사람이 읽는 표시 이름이며 고유 ID가 아니다."
  ],
  "hypotheses": [
    "등록 ID 오타를 넣어 생성 실패를 확인하고 정상 트리에서는 배터리 확인·그리퍼 열기·접근·닫기가 순서대로 실행되는지 관찰한다. 실제 게임의 이동·공격 구현과 비동기 중단 계약은 이 예제를 넘는 별도 작업이다."
  ],
  "transferable_principles": [
    "문서는 노드를 Factory에 등록하고 XML을 읽어 트리를 만든 뒤 tickWhileRunning으로 실행하는 예를 포함한다. SyncActionNode 예제는 SUCCESS를 반환하는 짧은 콘솔 동작이다. 장기 행동을 동기 노드에서 무한 대기시키는 구현 근거로 쓰면 안 된다."
  ]
}
---

# BehaviorTree.CPP의 첫 트리 연결

## 원문에서 확인한 흐름

사용자 행동은 상속한 ActionNode의 tick 콜백이나 등록한 callable로 연결한다. 노드 등록 ID는 XML 요소 이름과 일치해야 한다. 인스턴스 name은 사람이 읽는 표시 이름이며 고유 ID가 아니다.

## 조건과 한계

문서는 노드를 Factory에 등록하고 XML을 읽어 트리를 만든 뒤 tickWhileRunning으로 실행하는 예를 포함한다. SyncActionNode 예제는 SUCCESS를 반환하는 짧은 콘솔 동작이다. 장기 행동을 동기 노드에서 무한 대기시키는 구현 근거로 쓰면 안 된다.

## 적용과 검증

등록 ID 오타를 넣어 생성 실패를 확인하고 정상 트리에서는 배터리 확인·그리퍼 열기·접근·닫기가 순서대로 실행되는지 관찰한다. 실제 게임의 이동·공격 구현과 비동기 중단 계약은 이 예제를 넘는 별도 작업이다.

## 근거

[BehaviorTree.CPP: 01. Your first Behavior Tree](https://www.behaviortree.dev/docs/tutorial-basics/tutorial_01_first_tree/)의 How to create your own ActionNodes; Create a tree dynamically with an XML 절을 대조했다. BehaviorTree.CPP 4.11 문서 기준이다.
