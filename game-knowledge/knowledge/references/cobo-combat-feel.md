---
{
  "id": "cobo-combat-feel-review",
  "type": "Reference",
  "source_id": "cobo-combat-feel",
  "source": {
    "kind": "article",
    "title": "How to make combat feel good",
    "author": "Cobo Sawyer (Cobo Makes Games)",
    "url": "https://cobomakesgames.com/blog/how-to-make-combat-feel-good/",
    "locator": "§The short answer; §Make the attack move the attacker; §Knockback: hand the momentum to the enemy; §Hit flash; §What is hitstop, and how long should it be?; §Make enemies lean when they get hit; §Hit effects that show which way you hit; §Big enemies should push back; §How we do hitstop in Godot"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://cobomakesgames.com/blog/how-to-make-combat-feel-good/",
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
    "Mytheria는 접촉 사건에 여러 피드백을 연결하며 hitstop을 그림의 자세 유지로 구현한다."
  ],
  "hypotheses": [
    "연출과 실제 사거리·게임 시간의 계약을 분리하면 타격감 조절의 부작용을 찾기 쉽다."
  ],
  "transferable_principles": [
    "접촉 순간의 피드백을 함께 조율한다.",
    "게임 고유 색상 의미와 접근성 설정을 유지한다."
  ]
}
---

# How to make combat feel good

개발자 Cobo Sawyer가 설명한 Mytheria의 타격 연출을 정리한다. 아래 수치는 저자의 게임 사례이며 독립적인 플레이 측정 결과나 보편 상수가 아니다.

## 원문 관측 — Make the attack move the attacker / Knockback

검 공격은 약 0.2초에 16px 전진한다. 적중하면 남은 전진분의 80%를 적 넉백으로 넘기고 공격자에게 20%를 남긴다. 넉백은 약 0.1초의 짧은 미끄러짐이다. 원문은 전진 전 위치에서 사거리를 검사하므로 연출 전진이 사거리를 늘리지 않는다고 명시한다. 이를 일반적인 물리 운동량 보존 법칙으로 해석하지 않는다.

## 원문 관측 — Hit flash / Hitstop / Lean

일반 피격 플래시는 8프레임, 콤보 3타는 11프레임이다. 60fps 기준 검의 자세 정지는 4프레임이며 무거운 무기 5, 작살 3, 원거리 1이다. 적의 기울기는 밀린 거리와 크기로 조절하고 약 0.2초에 복귀한다. 큰 적은 덜 밀리고 공격자를 밀어낸다. 짧은 방향 획은 대상 높이에 비례하며 위험 경고와 다른 색을 쓴다.

## 원문 관측 — How we do hitstop in Godot

이 게임은 Engine.time_scale을 바꾸거나 월드 전체를 멈추지 않는다. 공유 hit event를 받아 두 전투원의 그림이 자세를 유지한다. 따라서 이 사례를 물리·입력까지 멈추는 hitstop 구현으로 옮겨 적으면 틀린다. Reduced motion은 자세 정지를 건너뛰고 플래시를 완화하며 화면 흔들림은 별도 설정이다.

## 적용 가설과 예상 검증

같은 공격에서 전진 연출만 바꾼 뒤 사거리 경계의 적중 결과를 비교한다. 연출이 사거리를 바꾸지 않는 계약을 택했다면 결과가 유지되어야 한다. 다른 전투원의 행동은 hitstop 중에도 진행되는지, 저녁·안개·다수 적 환경에서 피격 표식이 위험 경고와 구별되는지도 확인한다.

## 연결 개념

- [히트스톱](../core/hitstop.md)
- [넉백](../core/knockback.md)
- [근접 공격](../core/melee-attack.md)

## 원문 위치

[§The short answer; §Make the attack move the attacker; §Knockback: hand the momentum to the enemy; §Hit flash; §What is hitstop, and how long should it be?; §Make enemies lean when they get hit; §Hit effects that show which way you hit; §Big enemies should push back; §How we do hitstop in Godot](https://cobomakesgames.com/blog/how-to-make-combat-feel-good/)

원문 전체의 로컬 저장 권한은 확인되지 않아 분석 문서만 보존한다.
