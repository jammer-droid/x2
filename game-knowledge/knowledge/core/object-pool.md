---
{
  "id": "object-pool",
  "type": "Concept",
  "title": "오브젝트 풀",
  "aliases": [
    "오브젝트 풀",
    "object pool"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [],
  "goals": [
    "자주 생성·소멸하는 객체를 재사용하고 수명 종료 시 반납한다."
  ],
  "applicable_when": [
    "탄환·파티클처럼 같은 유형의 객체를 반복 생성·반납하며 할당 비용이나 단편화가 실제 문제인 경우",
    "최대 동시 개수와 고갈 정책을 명시할 수 있는 경우"
  ],
  "avoid_when": [
    "생성 빈도가 낮고 측정된 할당 문제가 없는 경우",
    "미사용 용량과 잔존 자원 참조가 절약하려는 비용보다 큰 경우",
    "재사용 시 모든 상태를 초기화할 책임이 불명확한 경우"
  ],
  "related": [],
  "parameters": [
    {
      "id": "capacity",
      "unit": "count",
      "description": "최대 동시 객체 수"
    },
    {
      "id": "lifetime",
      "unit": "s",
      "description": "객체 활성 수명"
    },
    {
      "id": "exhaustion-policy",
      "unit": "enum",
      "description": "풀 고갈 때 생략·확장·교체 중 선택"
    }
  ],
  "validation": [
    "풀을 고갈시키고 반납 직후 재사용해 이전 속도·효과·참조가 남지 않는지 확인한다."
  ],
  "evidence": [
    "gpp-html-object-pool-html",
    "ex-bullet-02",
    "ex-missile-04"
  ]
}
---

# 오브젝트 풀

자주 생성·소멸하는 객체를 재사용하고 수명 종료 시 반납한다.

## 원문에서 확인한 내용

Watson의 탄환 예제는 고정 개수 풀을 사용한다. 미사일 폭발 예제는 빈 슬롯이 없으면 풀을 늘린다.

## 적용과 해석

풀 고갈 시 생략·확장·교체 중 무엇을 택할지 명시해야 한다. 재사용 객체는 위치뿐 아니라 속도와 남은 수명 등 모든 다음 실행 상태를 초기화한다.

## 검증

풀을 고갈시키고 반납 직후 재사용해 이전 속도·효과·참조가 남지 않는지 확인한다.

## 적용 한계

작은 생성 비용을 줄이려다 오래 살아 있는 참조와 초기화 부담이 늘 수 있다. 실제 반복 생성이 있는 곳에 적용한다.

## 적용 사례와 예상 결과

탄환 예제는 발사 시각을 슬롯 확보 전에 기록하므로 풀이 비어 발사하지 못한 시도도 다음 발사 간격에 영향을 준다. 20개 풀과 100ms 간격은 예제 값이다. 폭발 예제는 빈 슬롯이 없을 때 확장하고 4프레임 애니메이션 완료 뒤 반납한다. 두 예제의 고갈 정책을 섞지 않는다.

풀은 반복 할당 비용과 메모리 단편화를 줄이는 데 도움이 될 수 있다. 대신 최대 용량을 미리 확보하면 사용하지 않는 메모리가 남는다. 객체가 큰 자원 참조를 붙잡으면 반납 후에도 자원 해제가 지연된다. 실제 최대 동시 사용량과 고갈 횟수를 측정해 용량을 결정하고, 저빈도 객체까지 일괄 풀링하지 않는다.

## 근거

- [Object Pool](../../originals/game-programming-patterns/html/object-pool.html) · [원문](https://raw.githubusercontent.com/munificent/game-programming-patterns/898b1f2e1818c80d7eed5eba98e9903ec13b7771/html/object-pool.html)
- [Rapid fire](../../originals/ex-bullet-02/ex-bullet-02.js) · [원문](https://gamemechanicexplorer.com/source/ex-bullet-02.js)
- [Explosions](../../originals/ex-missile-04/ex-missile-04.js) · [원문](https://gamemechanicexplorer.com/source/ex-missile-04.js)
