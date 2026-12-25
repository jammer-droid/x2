---
{
  "id": "event-queue",
  "type": "Concept",
  "title": "이벤트 큐",
  "aliases": [
    "이벤트 큐",
    "event queue"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [],
  "goals": [
    "발생한 사건의 전달 시점과 처리 시점을 분리한다."
  ],
  "applicable_when": [
    "사건 발생자와 소비자가 서로 다른 시점에 일하며 사건을 잠시 보관해야 하는 경우",
    "여러 요청을 모아 순서·우선순위·처리량을 제어할 때"
  ],
  "avoid_when": [
    "호출자가 즉시 처리 결과를 받아야 하는 경우",
    "즉시 직접 호출로 명확한 의존 관계를 이유 없이 전역 큐로 숨기는 경우",
    "처리 중 발생한 사건이 다시 같은 처리를 유발하지만 종료 정책이 없는 경우"
  ],
  "related": [
    {
      "type": "supported_by",
      "target": "gpp-html-event-queue-html"
    }
  ],
  "parameters": [
    {
      "id": "capacity",
      "unit": "count",
      "description": "대기 사건 최대 수"
    },
    {
      "id": "ordering",
      "unit": "enum",
      "description": "사건 소비 순서"
    },
    {
      "id": "delay-limit",
      "unit": "s",
      "description": "허용 전달 지연"
    }
  ],
  "validation": [
    "생산과 소비 속도가 다른 조건에서 사건 손실·중복·순서 변화를 확인한다."
  ],
  "evidence": [
    "gpp-html-event-queue-html"
  ]
}
---

# 이벤트 큐

발생한 사건의 전달 시점과 처리 시점을 분리한다.

## 원문에서 확인한 내용

Game Programming Patterns의 Event Queue 장은 사건을 보관했다가 소비자가 처리하는 구조를 설명한다.

## 적용과 해석

이벤트는 처리 시점에 이미 사라진 객체에 의존하지 않도록 필요한 사실을 담아야 한다. 전달 지연과 처리 순서가 게임 결과에 미치는 영향을 명시한다.

## 검증

생산과 소비 속도가 다른 조건에서 사건 손실·중복·순서 변화를 확인한다.

## 적용 한계

즉시 반환값이 필요한 요청은 큐를 추가할 이유가 약하다. 모든 시스템을 전역 큐로 연결하면 의존 관계가 숨을 수 있다.

## 적용 사례와 예상 결과

적 제거 이벤트를 소비할 때 적 객체가 이미 삭제되었을 수 있다. 위치와 보상 종류처럼 소비자가 필요한 사실을 이벤트에 담는 설계를 검토한다. 같은 이벤트를 두 번 처리했을 때 보상이 중복되지 않아야 한다면 사건 ID와 소비 책임이 필요하다.

소비자가 처리 중 새 사건을 생성하면 피드백 고리가 생길 수 있다. 피해 처리→피격 효과→추가 피해처럼 되돌아오는 경로는 큐를 끝없이 늘릴 수 있다. 한 프레임에 생성된 사건을 같은 프레임에 끝까지 처리할지 다음 경계까지 미룰지 정하고, 재진입 사례에서 종료 조건을 시험한다.

## 근거

- [Event Queue](../../originals/game-programming-patterns/html/event-queue.html) · [원문](https://raw.githubusercontent.com/munificent/game-programming-patterns/898b1f2e1818c80d7eed5eba98e9903ec13b7771/html/event-queue.html)
