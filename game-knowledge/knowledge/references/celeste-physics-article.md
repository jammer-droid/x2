---
{
  "id": "celeste-physics-article-review",
  "type": "Reference",
  "source": {
    "kind": "article",
    "title": "Celeste & TowerFall Physics",
    "author": "Maddy Thorson",
    "url": "https://www.mattmakesgames.com/articles/celeste_and_towerfall_physics/index.html",
    "locator": "Actor Basics; Moving Solids Prep; The Heavy Lifting"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.mattmakesgames.com/articles/celeste_and_towerfall_physics/index.html",
    "checked_at": "2026-12-24",
    "permitted_uses": {
      "analysis": "allowed",
      "local_storage": "unknown",
      "generation_input": "unknown",
      "commercial_use": "unknown",
      "modification": "unknown",
      "redistribution": "unknown"
    },
    "attribution": "Maddy Thorson"
  },
  "observations": [
    "Actor는 실수 변위의 나머지를 누적하고 정수 변위를 먼저 차감한 뒤 한 픽셀씩 충돌을 검사한다. Solid 이동은 밀기를 운반보다 우선한다."
  ],
  "hypotheses": [
    "옆·위·압착 위치의 Actor를 독립 배치하면 밀기와 운반의 우선순위를 관찰할 수 있다."
  ],
  "transferable_principles": [
    "실수 나머지와 이번 프레임 정수 이동량을 분리한다.",
    "움직이는 Solid는 겹침 해소를 운반보다 먼저 처리한다."
  ],
  "source_id": "celeste-physics-article"
}
---

# Celeste & TowerFall Physics

Actor는 실수 변위의 나머지를 누적하고 정수 변위를 먼저 차감한 뒤 한 픽셀씩 충돌을 검사한다. Solid 이동은 밀기를 운반보다 우선한다.

## 원문 위치

[Actor Basics, Moving Solids Prep, The Heavy Lifting](https://www.mattmakesgames.com/articles/celeste_and_towerfall_physics/index.html)에서 해당 내용을 확인한다.

## 적용 한계

정수 좌표 AABB와 Actor–Solid 비중첩이 전제다. 막혀서 못 간 정수 거리를 다음 프레임에 이월하는 설명은 원문과 다르다.

## Actor의 이동 순서

원문은 정수 좌표와 크기를 가진 AABB를 사용하고 Actor가 Solid와 겹치지 않는 상태를 기본 전제로 삼는다. Solid끼리는 서로 충돌 처리하지 않는다. 속도와 중력은 Actor 하위 객체가 결정하며 이 글의 이동 함수는 전달받은 변위를 처리한다.

Actor는 축별 실수 변위를 나머지에 더한다. 함수는 반올림한 정수 이동량을 나머지에서 먼저 빼고, 그 정수량을 한 픽셀씩 소비하면서 충돌을 검사한다. 충돌하면 콜백을 호출하고 멈춘다. 따라서 벽에 막혀 실행하지 못한 정수 거리가 다음 프레임의 이동으로 쌓이지 않는다. 나머지 보존은 작은 실수 변위를 잃지 않게 하며, 벽 뒤에 이동량을 저축하는 동작은 만들지 않는다.

## 움직이는 Solid의 밀기와 운반

Solid는 이동 전에 탑승자를 찾고 자신의 충돌을 잠시 끈다. 각 축에서 Solid를 옮긴 뒤 겹친 Actor를 발견하면 겹침을 해소할 거리만 민다. 다른 벽 때문에 밀 수 없으면 Squish가 호출된다. 겹치지 않은 탑승자에게만 Solid의 전체 이동량을 전달해 운반한다. 같은 Actor가 밀기와 운반을 둘 다 받지 않도록 밀기를 우선한다. 운반 중 벽에 닿는 상황은 압착 콜백 없이 이동을 멈춘다. 마지막에는 Solid 충돌을 복구한다.

## 적용 가설과 경계 검증

수평 발판 옆의 캐릭터, 발판 위의 캐릭터, 발판과 벽 사이에 낀 캐릭터를 각각 독립적으로 배치한다. 예상 결과는 옆 캐릭터의 겹침 해소, 위 캐릭터의 운반, 압착 시 별도 처리다. 벽에 막힌 뒤 반대 방향으로 움직일 때 저장된 정수 이동량 때문에 순간적으로 튀지 않아야 한다. 이 결과를 확인하면 알고리즘의 핵심 계약을 관찰할 수 있다.

원문의 비중첩 전제를 회전 도형·연속 충돌·3D 강체에 그대로 확대할 수는 없다. 다른 충돌 모델에 적용하려면 밀기와 운반의 의미부터 다시 정의한다.
