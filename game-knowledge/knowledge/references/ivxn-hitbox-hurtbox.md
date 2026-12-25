---
{
  "id": "ivxn-hitbox-hurtbox-review",
  "type": "Reference",
  "source_id": "ivxn-hitbox-hurtbox",
  "source": {
    "kind": "article",
    "title": "Building a Hitbox/Hurtbox System for a 2D Fighting Game",
    "author": "Ivan Ostroumov",
    "url": "https://ivxn.dev/en/blog/hitbox-hurtbox-fighting-games",
    "locator": "§Hitboxes and hurtboxes are separate shapes, on purpose; §Attacks need frame-by-frame hitbox state, not a single collider; §Fixed timestep matters here more than most genres; §A simplified state flow; §Frequently asked questions"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://ivxn.dev/en/blog/hitbox-hurtbox-fighting-games",
    "checked_at": "2026-12-24",
    "attribution": "Ivan Ostroumov",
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
    "원문의 예시는 프레임 카운터가 준비 길이보다 크고 준비와 활성 길이의 합 이하일 때 도형을 켠다."
  ],
  "hypotheses": [
    "새 공격 시작마다 카운터와 피해 이력을 초기화하면 이전 공격의 상태 유출을 검출하기 쉽다."
  ],
  "transferable_principles": [
    "고정 갱신과 공격 활성 구간"
  ]
}
---

# 고정 갱신과 공격 활성 구간

Ivan Ostroumov의 Attacks need frame-by-frame hitbox state, not a single collider 절은 준비 4·활성 3의 예시를 사용한다. 제시된 카운터 조건으로는 5·6·7에서 판정이 활성이다. Fixed timestep matters here more than most genres 절은 일정한 갱신 간격을 전제로 한다.

예제 코드는 공격 시작·종료와 카운터 초기화를 생략한다. 선언한 회복 길이도 코드에서 소비하지 않는다. 따라서 코드 조각 자체를 완성된 공격 상태 머신으로 취급할 수 없다. FixedUpdate의 간격을 바꾸면 같은 프레임 수의 실제 시간도 달라진다.

검증자는 카운터 4·5·7·8에서 비활성·활성·활성·비활성을 확인하고, 두 번째 공격이 첫 공격과 같은 단계 순서를 갖는지 검사할 수 있다. 초기화와 취소 처리는 추가 설계다.

[원문과 절 위치](https://ivxn.dev/en/blog/hitbox-hurtbox-fighting-games)에서 해당 절을 대조한다. 원문 그림·동영상과 실행 결과는 이 분석에서 재현하지 않았다.
