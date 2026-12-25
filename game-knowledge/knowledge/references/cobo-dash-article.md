---
{
  "id": "cobo-dash-article-review",
  "type": "Reference",
  "source_id": "cobo-dash-article",
  "source": {
    "kind": "article",
    "title": "How to make a dash feel good: charges, cooldowns and animation",
    "author": "Cobo Sawyer (Cobo Makes Games)",
    "url": "https://cobomakesgames.com/blog/how-to-make-a-dash-feel-good/",
    "locator": "§The short answer; §Fast, short and always the same; §Cooldowns and charges; §What are invincibility frames?; §Never eat the player's input; §Animate the dash in three beats; §A checklist for a good dash"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://cobomakesgames.com/blog/how-to-make-a-dash-feel-good/",
    "checked_at": "2026-12-24",
    "attribution": "Cobo Sawyer (Cobo Makes Games)",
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
    "Mytheria는 이동·충전·무적과 시각 연출을 분리한다."
  ],
  "hypotheses": [
    "대시와 무적 종료를 독립 타이머로 검증하면 짧은 종료 후 보호 구간을 놓치지 않을 수 있다."
  ],
  "transferable_principles": [
    "대각선 거리와 장애물 제한을 함께 검증한다.",
    "예약 입력과 충전 회복의 소비 순서를 명시한다."
  ]
}
---

# How to make a dash feel good: charges, cooldowns and animation

Mytheria 개발자가 공개한 대시 사례를 정리한다. 즉각적인 반응과 감각에 대한 평가는 저자의 설명이며 이 문서에서 실제 게임 지연을 측정하지 않았다.

## 원문 관측 — Fast, short and always the same

걷기는 175units/s, 대시는 520units/s로 0.16초 진행해 약 83units 이동한다. 정지 중에는 마지막으로 바라본 방향, 조작 중에는 지정 방향으로 이동한다. 대각선의 거리는 더 길어지지 않으며 바위·나무·해안선은 이동을 막는다. 고정 거리는 장애물까지 무시한다는 뜻이 아니다.

## 원문 관측 — Cooldowns and charges / Invincibility frames

기본 충전 1개는 대시 뒤 0.76초에 돌아온다. 여러 충전은 한 번에 하나씩 회복되며 세 번 사용한 뒤 약 2.25초에 걸쳐 돌아온다고 설명한다. 수치 0.76×3과 서술의 근삿값을 다른 규칙으로 취급하지 않는다. 충전 표시는 회복 중에만 나타난다.

무적은 대시 시작 뒤 0.2초다. 이동 0.16초보다 길기 때문에 이동 종료 뒤에도 보호가 조금 남는다. 첫 다섯 번의 공격 통과에는 Dodged 안내가 표시된다. 이 수치가 모든 게임의 대시에 적합하다는 근거는 없다.

## 원문 관측 — Never eat the player's input / Animate the dash in three beats

대시 중 공격 입력은 종료 때 실행하도록 기억한다. 버튼을 누른 채 유지해도 대시가 반복되지는 않는다. 연출은 발진·빠른 이동·착지로 나뉜다. 잔상은 30·60·90·120ms 뒤를 따르며 0.14초에 사라진다. Godot 설명에서는 최근 위치 기록을 따라가는 Sprite3D 사본을 미리 만들어 재사용한다. Reduced motion은 잔상과 반짝임을 끈다.

## 적용 가설과 예상 검증

장애물 없는 직선·대각선 거리, 장애물 앞 중단, 충전 회복 순서를 각각 기록한다. 이동 종료와 무적 종료 사이에 공격을 배치하고 예약 공격이 종료 때 한 번만 실행되는지 확인한다. 시각 잔상을 끄더라도 거리·충전·무적 결과는 유지되어야 한다. 예약된 공격이 취소·사망 때 어떻게 처리되는지는 이 글만으로 확정할 수 없다.

## 연결 개념

- [대시](../core/dash.md)
- [무적 시간](../core/invincibility.md)
- [애니메이션 캔슬](../core/animation-cancel.md)

## 원문 위치

[§The short answer; §Fast, short and always the same; §Cooldowns and charges; §What are invincibility frames?; §Never eat the player's input; §Animate the dash in three beats; §A checklist for a good dash](https://cobomakesgames.com/blog/how-to-make-a-dash-feel-good/)

원문 전체의 로컬 저장 권한은 확인되지 않아 분석 문서만 보존한다.
