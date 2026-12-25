---
{
  "id": "knockback",
  "type": "Concept",
  "title": "넉백과 발사 반동",
  "aliases": [
    "넉백과 발사 반동",
    "knockback",
    "launch",
    "피격 밀림",
    "공격이 가볍다"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "충격 이후의 이동 방향과 속도를 바꿔 타격 결과를 공간 변화로 전달한다."
  ],
  "applicable_when": [
    "피격 결과가 위치·자세 변화로 읽혀야 할 때"
  ],
  "avoid_when": [
    "위치 강제 변경이 벽 통과나 다른 이동 상태의 계약을 깨뜨리는 경우"
  ],
  "parameters": [
    {
      "id": "launch_speed",
      "unit": "px/s",
      "description": "발사 기준 속도"
    },
    {
      "id": "direction",
      "unit": "unit vector",
      "description": "충격으로 정한 이동 방향"
    }
  ],
  "evidence": [
    "celeste-player",
    "saltmire-hitbox",
    "saltmire-hurtbox",
    "kelvarion-hitbox-2d",
    "kelvarion-hit-info",
    "phaser-knockback-example",
    "phaser-knockback-tutorial-review",
    "cobo-combat-feel-review"
  ],
  "related": [
    {
      "type": "enhances",
      "target": "hitstop"
    }
  ],
  "validation": [
    "폭발 원점의 좌우·위·아래에 대상을 놓고 최종 속도를 비교한다. 방향 보정 경계에서는 결과가 연속적이지 않을 수 있다.",
    "벽 앞에서 같은 충격을 재생한다. 프로젝트의 충돌 이동이 벽을 통과시키지 않아야 한다.",
    "반동 직후 공격·점프 입력을 넣어 정한 조작 복귀 규칙과 자원 회복이 한 번만 적용되는지 확인한다."
  ]
}
---

# 넉백과 발사 반동

충격 이후의 이동 방향과 속도를 바꿔 타격 결과를 공간 변화로 전달한다.

## 원문 사례

Celeste의 `ExplodeLaunch()`는 폭발 원점에서 캐릭터 중심으로 향하는 방향을 정규화한다. 함수는 `snapUp`이 true이고 위쪽에 가까운 방향일 때 수직 위로 보정한다. 별도의 수평 범위 조건은 `snapUp` 값과 관계없이 수평 방향 보정을 적용한다. 함수는 `LaunchSpeed`를 곱한 뒤 Y속도가 50 이하이면 최소 위쪽 속도 −150이 되도록 조정한다. 같은 X방향 입력이 있으면 X속도를 1.2배로 만든다. 함수는 `Inventory.NoRefills`가 false일 때만 대시를 회복한다. 스태미나 회복과 `StLaunch` 상태 전이는 이 조건 밖에서 수행한다.

따라서 이 사례는 폭발 이동과 자원 회복을 묶은 게임별 동작이다. `Rebound()`는 또 다른 고정 반동과 상태 초기화를 수행한다. 두 함수만으로 범용 근접 피해·방어력·피격 무적 규칙을 추론할 수 없다.

## 적용과 검증

일반 공격에 응용할 때는 공격 방향, 피격 대상의 기존 속도, 벽 충돌과 조작 복귀 시점을 따로 정한다. 기존 속도를 덮어쓸지 더할지도 관찰 가능한 동작 차이다. 좌우 입력으로 발사 속도를 바꾸는 원문의 규칙을 제거하거나 유지한다면 그 선택을 명시한다.

- 폭발 원점의 좌우·위·아래에 대상을 놓고 최종 속도를 비교한다. 방향 보정 경계에서는 결과가 연속적이지 않을 수 있다.
- 벽 앞에서 같은 충격을 재생한다. 프로젝트의 충돌 이동이 벽을 통과시키지 않아야 한다.
- 반동 직후 공격·점프 입력을 넣어 정한 조작 복귀 규칙과 자원 회복이 한 번만 적용되는지 확인한다.

## 속도 전달과 실제 이동의 책임

Saltmire의 `_try_hit()`는 Hitbox 중심에서 Hurtbox 중심으로 향하는 정규화 방향에 knockback을 곱하고, 중심이 같으면 오른쪽을 사용한다. Hurtbox의 receive는 그 벡터를 신호로 전달한다. 실제 velocity에 더하는 코드는 사용 예시이며 수신자가 연결해야 한다. Kelvarion make_info도 벡터를 KlvHitInfo에 넣을 뿐 직접 캐릭터를 이동시키지 않는다. 기준은 공격자 본체 중심이 아니라 Hitbox 중심이다.

[Phaser 분석](../references/phaser-knockback-tutorial.md)과 [예제](../../originals/phaser-knockback-example/phaser-knockback-hitstun.js)의 strike·update는 발사 속도를 보관하고 정지 뒤 적용한다. 실제 freezeTimer 대입은 95ms이며 주석의 90ms와 다르다. update는 정지 중 중력을 끄고, 정지 종료 시 중력과 보관 속도를 적용한다. resetTarget은 freezeTimer를 지우지만 중력과 pendingLaunch를 복구·제거하지 않아 정지 중 reset 경로를 별도로 확인해야 한다. 다음 이동 컨트롤러가 발사 속도를 덮으면 넉백이 사라진다.

[Cobo의 사례](../references/cobo-combat-feel.md)는 남은 공격자 전진량을 대상과 나누는 연출이며, 실제 판정 사거리는 전진 전 위치에서 검사한다. 게임 시간 전체의 정지나 일반적인 운동량 보존 규칙을 뜻하지 않는다.

검증자는 발사 벡터가 신호 수신자까지 전달되는지, 같은 중심의 방향 대체, 정지 중 reset·사망·취소의 중력 복원, 경직 동안 이동 제어권, 연출 전진 전후의 사거리 경계를 확인해야 한다.

[Saltmire Hitbox](../../originals/saltmire-hitbox/saltmire-hitbox.gd)와 [Hurtbox](../../originals/saltmire-hurtbox/saltmire-hurtbox.gd), [Kelvarion make_info](../../originals/kelvarion-hitbox-2d/kelvarion-hitbox-2d.gd)와 [KlvHitInfo](../../originals/kelvarion-hit-info/kelvarion-hit-info.gd)를 읽는다.

## 근거

[Celeste Player.cs](../../originals/celeste-player/celeste-player.cs)의 `ExplodeLaunch`(3982행 부근), `Rebound`(1955행 부근)를 대조한다. 원본 코드는 Monocle·XNA에 의존하며 이 문서는 실행 재현을 주장하지 않는다.
