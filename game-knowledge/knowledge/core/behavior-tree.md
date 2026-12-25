---
{
  "id": "behavior-tree",
  "type": "Concept",
  "title": "행동 트리",
  "aliases": [
    "행동 트리",
    "behavior tree",
    "BT",
    "적 AI",
    "의사결정"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [],
  "goals": [
    "행동 트리는 조건과 실행 작업을 계층으로 조합해 NPC의 행동을 선택한다."
  ],
  "applicable_when": [
    "추격·탐색·공격처럼 여러 조건과 장기 작업을 조합해야 할 때"
  ],
  "avoid_when": [
    "단순한 상태 전이만으로 충분한데 전용 언어와 다수 노드 종류를 먼저 만드는 경우"
  ],
  "parameters": [
    {
      "id": "update_interval",
      "unit": "s",
      "description": "행동 평가 간격"
    },
    {
      "id": "status",
      "unit": "enum",
      "description": "Success·Failure·Running 실행 상태"
    }
  ],
  "evidence": [
    "game-ai-pro-114",
    "game-ai-pro-29",
    "unreal-behavior-tree-overview",
    "btcpp-intro-basics",
    "btcpp-tutorial-first-tree",
    "unreal-behavior-tree-overview-review",
    "btcpp-intro-basics-review",
    "btcpp-tutorial-first-tree-review"
  ],
  "related": [
    {
      "type": "alternative_to",
      "target": "state-machine"
    }
  ],
  "validation": [
    "추격 작업이 3회 Running 뒤 Success를 반환하도록 재현한다. 공격은 성공 시점까지 시작되지 않아야 한다.",
    "첫 Selector 자식이 Failure이면 다음 자식이 같은 갱신에서 선택되는지 검사한다.",
    "표적이 사라졌을 때 실행 중 작업이 중단되는지, 다음 선택에 이전 표적 참조가 남지 않는지 검사한다."
  ]
}
---

# 행동 트리

행동 트리는 조건과 실행 작업을 계층으로 조합해 NPC의 행동을 선택한다.

## 원문에서 확인한 흐름

The Behavior Tree Starter Kit의 Sequence는 자식을 순서대로 평가한다. 자식이 Success이면 같은 update 안에서 다음 자식으로 진행하고, Failure 또는 Running이면 그 상태를 반환한다. Selector는 Failure인 자식 다음으로 넘어가며 Success 또는 Running이면 선택을 멈춘다. 원문의 구현은 현재 자식 위치를 보존하므로 장기 작업을 매 프레임 처음부터 다시 시작하지 않는다.

| 노드 | 다음 자식으로 이동하는 조건 | 멈추는 조건 |
| --- | --- | --- |
| Sequence | Success | Failure 또는 Running |
| Selector | Failure | Success 또는 Running |

원문의 Parallel은 같은 프레임에서 여러 자식을 갱신하는 논리적 병렬이다. 멀티스레드 실행을 뜻하지 않는다. 조건 검사와 작업 중단이 필요한 경우에는 단순 선행 조건 외에 실행 중 재검사 정책도 정해야 한다.

## 적용 사례와 검증

적이 보이면 추격하고 사거리 안에서 공격하는 Sequence를 만들 수 있다. 추격이 Running이면 공격을 먼저 실행하면 안 된다. 탐색할 마지막 위치가 없으면 해당 분기가 Failure를 반환하고 Selector가 순찰 분기로 넘어가도록 설계할 수 있다. 이 예제의 공격 취소·표적 소멸·재평가 주기는 프로젝트의 계약이다.

- 추격 작업이 3회 Running 뒤 Success를 반환하도록 재현한다. 공격은 성공 시점까지 시작되지 않아야 한다.
- 첫 Selector 자식이 Failure이면 다음 자식이 같은 갱신에서 선택되는지 검사한다.
- 표적이 사라졌을 때 실행 중 작업이 중단되는지, 다음 선택에 이전 표적 참조가 남지 않는지 검사한다.

Overcoming Pitfalls in Behavior Tree Design은 기본 요소를 불필요하게 늘리거나 전용 제어 언어·중앙 데이터 교환 구조를 성급히 도입하는 비용을 다룬다. 실제로 반복되는 행동과 중단 규칙부터 구조화하는 편이 적합하다.

## 근거

[The Behavior Tree Starter Kit](../../originals/game-ai-pro-114/GameAIPro_Chapter06_The_Behavior_Tree_Starter_Kit.pdf) §§6.3.7–6.3.10, 인쇄 쪽 79–81과 [Overcoming Pitfalls in Behavior Tree Design](../../originals/game-ai-pro-29/GameAIPro3_Chapter09_Overcoming_Pitfalls_in_Behavior_Tree_Design.pdf) §9.1, 인쇄 쪽 115–116을 읽는다. PDF의 무료 열람 권한을 코드 복제·배포 허가로 확대하지 않는다.

## 구현별 실행 방식

Game AI Pro의 갱신 예제와 BehaviorTree.CPP의 tick 콜백을 Unreal의 Blackboard 관측 이벤트와 동일하게 취급하면 안 된다. Unreal은 조건 Decorator와 Observer Aborts로 분기 변경을 관찰하고 Services로 주기 작업도 수행한다. BehaviorTree.CPP의 Condition은 RUNNING을 반환하지 않으며 장기 Action의 완료와 중단은 별도 계약이다.

- [Behavior Tree in Unreal Engine - Overview](../references/unreal-behavior-tree-overview.md)
- [BehaviorTree.CPP: Introduction to BTs (Basic Concepts)](../references/btcpp-intro-basics.md)
- [BehaviorTree.CPP: 01. Your first Behavior Tree](../references/btcpp-tutorial-first-tree.md)
