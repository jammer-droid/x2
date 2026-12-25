---
{
  "id": "phaser-knockback-tutorial-review",
  "type": "Reference",
  "source_id": "phaser-knockback-tutorial",
  "source": {
    "kind": "article",
    "title": "Knockback & Hitstun",
    "author": "Phaser",
    "url": "https://phaser.io/tutorials/game-mechanics/knockback-and-hitstun",
    "locator": "§Configuring physics for knockback arcs; §Queueing hitstop before applying launch velocity; §Separating hitstop freeze from hitstun countdown; §Edge cases and tuning"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://phaser.io/tutorials/game-mechanics/knockback-and-hitstun",
    "checked_at": "2026-12-24",
    "attribution": "Phaser",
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
    "예제는 hitstop 뒤에 저장된 발사 속도를 적용하고 이후 hitstun을 감소시킨다."
  ],
  "hypotheses": [
    "정지·발사·경직 단계를 분리하면 속도 덮어쓰기와 정지 중 경직 소모를 검사할 수 있다."
  ],
  "transferable_principles": [
    "이동 컨트롤러가 넉백 속도를 덮지 않게 제어권을 정한다.",
    "강제 종료 경로에서 정지 중 변경한 중력 상태를 복구한다."
  ]
}
---

# Knockback & Hitstun

Phaser Arcade Physics 튜토리얼의 넉백 흐름과 알려진 예제 결함을 정리한다. 수치는 해당 시연 조건에 한정하며 아래 검증은 실행 결과를 주장하는 것이 아니다.

## 원문 관측 — Configuring physics for knockback arcs

중력은 950px/s², bounce는 양축 0.25, 수평 drag는 460이다. Light Jab은 발사 속도 (280, −210)과 경직 480ms, Heavy Launch는 (560, −390)과 950ms를 사용한다. bounce 값을 원래 높이의 정확한 비율로 일반화하지 않는다.

## 원문 관측 — Queueing hitstop before applying launch velocity

strike는 현재 속도를 0으로 만들고 발사 벡터를 pendingLaunch에 보관한다. 실행 코드의 freezeTimer는 95ms다. 같은 코드의 90ms 주석보다 실제 대입 값을 근거로 삼는다. 정지 중 중력을 끄고 정지 타이머가 끝나면 중력을 켜며 저장된 속도를 적용한다.

「Separating hitstop freeze from hitstun countdown」의 else if 분기는 정지 중에는 경직 타이머를 줄이지 않는다. 플레이어 이동과 적 AI가 경직 여부를 무시하고 걷기 속도를 다시 지정하면 넉백은 바로 지워질 수 있다. 시각 잔상은 65ms 간격과 속도 60 초과 조건으로 생성된다.

## 원문이 지적한 결함 — Edge cases and tuning

예제 resetTarget은 타이머를 비우지만 중력을 복구하지 않는다. 정지 중 reset이나 사망이 발생하면 중력이 꺼진 채 남을 수 있으므로 복구가 필요하다. ±4 위치 변경을 누적하는 떨림은 불균등 프레임에서 표류할 수 있다. 기준 위치를 저장해 상대 오프셋으로 표시하는 개선안을 원문이 제안한다.

연속 경직에는 타격 횟수에 따른 0.85의 거듭제곱 감쇠 또는 바닥 반사 뒤 짧은 무적을 제안한다. 후자의 시간 길이는 지정하지 않는다. 이 제안이 예제에 모두 구현되어 있다고 기록하지 않는다.

## 적용 가설과 예상 검증

공중 피격 뒤 정지 동안 높이가 유지되고, 정지가 끝난 뒤에만 발사와 경직 감소가 시작되는지 검사한다. 정지 중 reset·취소·사망을 각각 재현해 중력이 복구되어야 한다. 반복 타격으로 영구 경직이 발생하는지와 경직 중 AI가 발사 속도를 덮는지도 확인한다.

## 연결 개념

- [넉백](../core/knockback.md)
- [히트스톱](../core/hitstop.md)
- [무적 시간](../core/invincibility.md)

## 원문 위치

[§Configuring physics for knockback arcs; §Queueing hitstop before applying launch velocity; §Separating hitstop freeze from hitstun countdown; §Edge cases and tuning](https://phaser.io/tutorials/game-mechanics/knockback-and-hitstun)

원문 전체의 로컬 저장 권한은 확인되지 않아 분석 문서만 보존한다.
