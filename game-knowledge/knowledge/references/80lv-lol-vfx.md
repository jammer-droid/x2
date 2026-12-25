---
{
  "id": "80lv-lol-vfx-review",
  "type": "Reference",
  "source_id": "80lv-lol-vfx",
  "source": {
    "kind": "article",
    "title": "Constructing VFX Worthy of League of Legends",
    "author": "Kevin Leroy (80.lv interview by Kirill Tokarev)",
    "url": "https://80.lv/articles/constructing-vfx-worthy-of-league-of-legends",
    "locator": "§Special Effects (projectile cast, hot point, trail, glow/shadow, hit effect); §Production; §Animation"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://80.lv/articles/constructing-vfx-worthy-of-league-of-legends",
    "checked_at": "2026-12-24",
    "attribution": "Kevin Leroy (80.lv interview by Kirill Tokarev)",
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
    "Kevin Leroy는 시전·투사체·적중 효과를 나누고 투사체 끝의 식별 가능한 hot point가 실제 충돌 위치와 맞아야 한다고 설명한다. 꼬리는 출발 방향과 진행 경로를 드러낸다. 적중 효과는 강한 첫 순간 뒤 섬광·불꽃·잔광을 서로 다른 시점에 없앤다."
  ],
  "hypotheses": [
    "같은 투사체를 어두운 배경과 밝은 배경에서 재생하고 표시 끝점과 판정 위치를 겹쳐 확인한다. 꼬리를 숨긴 비교에서 접근 방향 인지가 떨어지는지 관찰한다. 이 비교는 적용 제안이다."
  ],
  "transferable_principles": [
    "0.1초는 저자가 선호한 첫 적중 강조 시간이다. 모든 게임의 기본값이나 실제 실행 측정으로 취급하지 않는다. 이 자료는 인터뷰이며 특정 엔진 효과를 다른 엔진으로 그대로 옮길 수 있다는 보장도 없다."
  ]
}
---

# 투사체 VFX의 접촉 지점

## 원문에서 확인한 내용

Kevin Leroy는 시전·투사체·적중 효과를 나누고 투사체 끝의 식별 가능한 hot point가 실제 충돌 위치와 맞아야 한다고 설명한다. 꼬리는 출발 방향과 진행 경로를 드러낸다. 적중 효과는 강한 첫 순간 뒤 섬광·불꽃·잔광을 서로 다른 시점에 없앤다.

## 범위와 한계

0.1초는 저자가 선호한 첫 적중 강조 시간이다. 모든 게임의 기본값이나 실제 실행 측정으로 취급하지 않는다. 이 자료는 인터뷰이며 특정 엔진 효과를 다른 엔진으로 그대로 옮길 수 있다는 보장도 없다.

## 적용과 검증

같은 투사체를 어두운 배경과 밝은 배경에서 재생하고 표시 끝점과 판정 위치를 겹쳐 확인한다. 꼬리를 숨긴 비교에서 접근 방향 인지가 떨어지는지 관찰한다. 이 비교는 적용 제안이다.

## 근거

[Constructing VFX Worthy of League of Legends](https://80.lv/articles/constructing-vfx-worthy-of-league-of-legends)의 Special Effects; Production; Animation 절을 확인했다. 2026-12-24 열람 기준이며 도판의 동작을 직접 실행해 검증하지는 않았다.
