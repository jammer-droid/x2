---
{
  "id": "gd-framedata-review",
  "type": "Reference",
  "source_id": "gd-framedata",
  "source": {
    "kind": "article",
    "title": "Theory: Aiding Asymmetrical Balance with Frame Data",
    "author": "Matthew DeLucas",
    "url": "https://www.gamedeveloper.com/design/theory-aiding-asymmetrical-balance-with-frame-data",
    "locator": "§excerpt intro; §Standing Light Punch table; §Hit Stun/Block Stun/Damage explanation"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.gamedeveloper.com/design/theory-aiding-asymmetrical-balance-with-frame-data",
    "checked_at": "2026-12-24",
    "attribution": "Matthew DeLucas",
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
    "원문은 시작·활성·회복과 피격·방어 경직을 함께 비교한다."
  ],
  "hypotheses": [
    "접촉 프레임을 기록하면 같은 공격이 늦게 맞았을 때의 유불리 차이를 재현할 수 있다."
  ],
  "transferable_principles": [
    "공격 경직과 프레임 유불리"
  ]
}
---

# 공격 경직과 프레임 유불리

Matthew DeLucas의 글은 Standing Light Punch 표에서 시작 2·활성 2·회복 3을 설명용으로 사용한다. 뒤의 표는 피격 경직 6과 방어 경직 2를 더한다. 첫 활성 프레임 접촉이라는 전제에서 저자는 공격자에게 피격 시 1프레임 여유, 방어 시 3프레임 불리를 계산한다.

이 값은 실제 게임의 권장 데이터가 아니다. 글 후반은 사거리·우선순위·밀림 등 표 밖의 요소가 밸런스에 영향을 준다고 밝힌다. 피격 경직과 히트스톱, 넉백 궤적은 서로 다른 계약이다.

검증자는 접촉·공격자 행동 복귀·피격자 행동 복귀 시점을 같은 시간축에서 기록할 수 있다. 프레임 포함 기준과 늦은 접촉을 먼저 고정해야 계산을 비교할 수 있다. 이 절차는 원문의 표를 검증에 응용한 제안이다.

[원문과 절 위치](https://www.gamedeveloper.com/design/theory-aiding-asymmetrical-balance-with-frame-data)에서 해당 절을 대조한다. 원문 그림·동영상과 실행 결과는 이 분석에서 재현하지 않았다.
