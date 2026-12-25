---
{
  "id": "gd-what-goes-into-good-parry-review",
  "type": "Reference",
  "source_id": "gd-what-goes-into-good-parry",
  "source": {
    "kind": "article",
    "title": "What goes into a good parry system?",
    "author": "Khee Hoon Chan",
    "url": "https://www.gamedeveloper.com/design/what-goes-into-a-good-parry-system-",
    "locator": "§At a Glance, §Parry systems can drive a game's theme and mood, §Parries should be part of a broad defensive toolkit (including the concluding paragraph on parry failures)"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://www.gamedeveloper.com/design/what-goes-into-a-good-parry-system-",
    "checked_at": "2026-12-25",
    "attribution": "Khee Hoon Chan",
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
    "Khee Hoon Chan은 Nine Sols의 부분 성공과 ULTRAKILL이 투사체 접촉 뒤 피해를 잠시 보류하는 방식을 별개 사례로 소개한다.",
    "Steel Carnelian 개발자는 특정 공격에만 패링을 허용하고 제자리에서 감수한 위험에 자원으로 보상한다고 설명한다."
  ],
  "hypotheses": [
    "설계자가 방어 단서를 바꾸면 플레이어가 패링 불가 공격에 맞춰 회피나 막기를 선택하는 비율도 달라질 수 있다."
  ],
  "transferable_principles": [
    "설계자는 공격별로 가능한 방어, 성공의 보상, 실패의 비용을 나눠 정한다.",
    "검증자는 일찍 누른 입력의 보존과 접촉 뒤 피해 유예를 따로 측정한다."
  ]
}
---

# 패링을 선택하는 이유와 실패의 비용

Khee Hoon Chan의 [What goes into a good parry system?](https://www.gamedeveloper.com/design/what-goes-into-a-good-parry-system-)은 네 개발자 인터뷰를 담은 Game Developer 기사다. 기사는 2025년 12월 2일에 실렸고 페이지의 구조화 데이터는 12월 4일 수정을 기록한다. 이 문서는 개발자의 설명과 기자의 해석을 분석한다.

## 인터뷰가 보여 주는 네 가지 차이

| 원문 위치와 게임 | 기사에서 확인한 내용 | 설계자가 먼저 정할 질문 |
| --- | --- | --- |
| 주제와 분위기를 다룬 절 · Tails of Iron | 강한 빨간 공격은 회피만 허용하고 흰색 원거리 공격은 막기를 요구한다. | 공격 예고가 대응 방법까지 알려 주는가? |
| 같은 절 · Nine Sols | 정확한 패링은 공격을 무효화하고 반격 기회를 준다. 조금 빗나간 패링도 공격을 끊지만 일시적 피해를 남긴다. 별도 기술인 Unbounded Counter는 적시에 버튼을 놓아야 하고 준비 중에는 피격 위험이 있다. | 판정 기준은 누른 순간인가, 놓은 순간인가? 부분 성공에서도 어떤 비용이 남는가? |
| 방어 선택지를 다룬 절 · ULTRAKILL | Arsi Patala는 투사체가 닿은 뒤에도 몇 프레임 동안 피해 확정을 늦춰 패링을 받는다고 설명한다. 성공 시에는 소리까지 잠시 멈춘다. | 피해를 확정하기 전의 유예와 성공한 뒤의 연출 정지는 언제 각각 시작하는가? |
| 같은 절 · Steel Carnelian | Ben Safford는 플레이어가 멈춰서 유도탄을 튕겨 내는 동안 다른 탄환에 노출된다고 설명한다. 패링은 일부 공격에만 통하고 탄약·부스트·점수 배율을 보상한다. | 보상이 위험한 위치에 남아 있을 만큼 가치가 있는가? |

기사의 결론에서 기자와 개발자들은 플레이어가 위험을 스스로 고를 수 있도록 다른 방어 수단도 제공하자고 제안한다. 기사는 각 게임의 입력 허용 시간을 수치로 제시하거나 이 선택이 모든 플레이어의 만족도를 높인다고 입증하지 않는다.

## 적용 가설과 검증

설계자는 [공격 예고](../core/anticipation.md)의 모양만 바꾼 두 조건에서 같은 공격 순서와 속도, [패링](../core/parry.md) 허용 시간을 유지한다. 검증자는 플레이어가 공격을 보고 고른 첫 행동과 입력 시각을 기록한다. 패링 불가 공격에 대한 오판과 가능한 공격에서 시점만 벗어난 실패를 분리해야 단서와 판정 시간 중 무엇을 조절할지 판단할 수 있다.

별도 실험에서 검증자는 투사체 접촉 직후에만 패링을 입력하고 피해 유예의 유무를 바꾼다. 유예 중 성공을 허용한 조건에서는 피해 처리자가 보류한 피해를 취소해야 한다. 검증자는 [히트스톱](../core/hitstop.md)이 끝난 뒤 같은 피해가 되살아나지 않는지도 확인한다. 이 실험안은 기사에서 다룬 게임의 실행 결과를 제시하지 않는다.
