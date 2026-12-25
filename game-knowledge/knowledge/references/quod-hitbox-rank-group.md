---
{
  "id": "quod-hitbox-rank-group-review",
  "type": "Reference",
  "source_id": "quod-hitbox-rank-group",
  "source": {
    "kind": "article",
    "title": "Hitbox Rank and Group: Sweetspots Without Scripting",
    "author": "Quod Soler (David Soler Bartomeu)",
    "url": "https://www.quodsoler.com/blog/hitbox-rank-and-group-sweetspots-without-scripting",
    "locator": "§How Rank and Group work; §Other parameters of an attack (multi hit policy); §Activating the hitboxes from the montage; §Recap"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.quodsoler.com/blog/hitbox-rank-and-group-sweetspots-without-scripting",
    "checked_at": "2026-12-24",
    "attribution": "Quod Soler (David Soler Bartomeu)",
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
    "원문은 같은 그룹의 여러 접촉에서 낮은 Rank를 우선한다.",
    "공격별 반복 피해 정책과 공격 창 활성·제거를 구분한다."
  ],
  "hypotheses": [
    "공격 인스턴스·그룹·대상 단위로 피해 기록을 관리하면 다중 도형과 다중 타격 정책을 독립 검증할 수 있다."
  ],
  "transferable_principles": [
    "중복 타격과 접촉 우선순위"
  ]
}
---

# 중복 타격과 접촉 우선순위

Quod Soler의 How Rank and Group work 절은 창 몸통과 끝부분의 우선순위를 설명한다. 몸통의 Rank가 낮으면 둘 다 닿을 때 일반 피해가 선택되고 끝부분만 닿으면 보너스가 적용된다. 코드 발췌의 SelectedHits는 대상만 키로 사용하므로 그룹별 처리 전체를 구현한 코드라는 판단은 보류한다.

Activating the hitboxes from the montage 절은 창 시작에 도형을 만들고 끝에 해당 창의 도형만 제거한다. Other parameters of an attack 절은 첫 접촉 종료, 대상별 한 번, 제한 없음, 지연 후 재타격을 구분한다. 0.5초 재타격은 저자의 설정 사례다.

검증자는 같은 대상에 두 도형을 같은 프레임과 다른 프레임에 닿게 하고 피해 횟수를 비교할 수 있다. 새 공격에서 기록을 초기화하는 방법과 강제 취소 때 정리하는 책임은 별도 설계다.

[원문과 절 위치](https://www.quodsoler.com/blog/hitbox-rank-and-group-sweetspots-without-scripting)에서 해당 절을 대조한다. 원문 그림·동영상과 실행 결과는 이 분석에서 재현하지 않았다.
