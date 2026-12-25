---
{
  "id": "sega-demon-slayer-guard-parry-manual-review",
  "type": "Reference",
  "source_id": "sega-demon-slayer-guard-parry-manual",
  "source": {
    "kind": "documentation",
    "title": "Demon Slayer -Kimetsu no Yaiba- The Hinokami Chronicles Online Manual: Guard / Shove / Parry",
    "author": "SEGA (official game manual)",
    "url": "https://demonslayer-hinokami.sega.com/manual/us/battle.html",
    "locator": "§Basic Actions > Guard, Shove, Parry, §Guard/Shove/Parry (including the long-range attack exception under Parry), §Basic Attacks > Throw"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://demonslayer-hinokami.sega.com/manual/us/battle.html",
    "checked_at": "2026-12-25",
    "attribution": "SEGA (official game manual)",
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
    "SEGA 매뉴얼은 버튼을 유지하고 공격을 막을 때마다 방어 강도를 소모하는 막기, 막는 중 상대를 밀어내는 밀치기, 빛이 둘러싼 순간에만 유효한 패링을 구분한다.",
    "매뉴얼은 던지기를 막기 예외로, 무료 업데이트로 추가된 캐릭터의 원거리 공격을 패링 예외로 명시한다."
  ],
  "hypotheses": [
    "설계자가 공격별 막기 허용 여부와 패링 허용 여부를 분리하면 각 예외를 다른 방어 수단에 잘못 적용하는 일을 줄일 수 있다."
  ],
  "transferable_principles": [
    "검증자는 방어 성공, 상대 경직, 자원 증가, 후속 반격의 명중을 각각 기록한다."
  ]
}
---

# 막기·밀치기·패링의 조건과 보상

SEGA의 [히노카미 혈풍담 공식 매뉴얼](https://demonslayer-hinokami.sega.com/manual/us/battle.html)은 전투 중 플레이어가 볼 수 있는 방어 효과를 설명한다. 이 해설은 매뉴얼의 문구를 분석하며 내부 판정 순서나 프레임 수는 추정하지 않는다.

## 공식 설명에서 확인한 차이

매뉴얼의 Combat → Basic Actions는 같은 동작을 앞부분의 요약과 뒤쪽 그림 설명에서 다룬다. 아래 표는 두 설명을 합친다.

| 동작 | 발동 조건 | 매뉴얼이 설명한 효과 |
| --- | --- | --- |
| 막기(Guard) | 플레이어가 버튼을 유지한다. 일부 공격은 예외다. | 캐릭터가 공격을 막을 때마다 방어 강도가 떨어진다. 색은 파랑·노랑·빨강 순으로 변하고 강도가 바닥나면 방어가 깨져 빈틈이 생긴다. 방어 강도는 시간이 지나면 회복된다. |
| 밀치기(Shove) | 플레이어가 공격을 막는 중 상대를 밀어낸다. | 캐릭터는 일반 막기보다 빨리 회복하며 곧바로 반격하거나 옆으로 피할 수 있다. |
| 패링(Parry) | 캐릭터 주위에 빛이 나타나는 짧은 순간에 공격을 막는다. | 성공하면 특수 게이지가 차고 상대가 잠시 휘청여 반격 기회가 생긴다. 일부 공격은 상대를 휘청이게 하는 효과에서 제외된다. |

Screen Breakdown의 Special gauge 설명에 따르면 피해를 주거나 받아도 이 게이지가 오른다. 따라서 검증자는 게이지 증가만 보고 패링 성공을 판정할 수 없다. 매뉴얼은 반격 기회를 설명하며 후속 공격의 자동 발동이나 확정 명중은 보장하지 않는다.

## 예외를 읽는 범위

- Basic Attacks → Throw는 던지기를 막을 수 없다고 명시한다. 이 문장만으로 던지기에 대한 패링의 결과까지 확정할 수 없다.
- Parry 그림 아래 주석은 **무료 업데이트로 추가된 캐릭터의 원거리 공격**을 패링할 수 없다고 설명한다. 이 주석은 다른 캐릭터의 모든 원거리 공격이나 일반 막기의 결과를 규정하지 않는다.
- 해당 페이지는 패링 허용 시간, 시도가 빗나간 뒤의 회복 시간, 일반 막기로 자동 전환하는 조건을 수치나 규칙으로 명시하지 않는다.

## 적용 가설과 검증

설계자는 공격마다 막기 가능 여부와 [패링](../core/parry.md) 가능 여부를 따로 정할 수 있다. 검증자는 두 방어가 모두 가능한 공격과 막기만 가능한 공격을 준비한다. 검증자가 각 공격에 막기와 패링을 따로 시도하면 막기는 두 공격에 모두 성공하고 패링은 첫 공격에서만 성공해야 한다. 검증자는 방어 강도와 특수 게이지, 상대의 경직, 후속 공격의 명중을 따로 기록한다.

검증자는 방어 강도가 바닥난 경우와 패링 입력이 너무 이른 경우도 나누어 비교한다. 두 실패가 같은 빈틈을 남길지는 설계자가 추가로 정할 문제다. 이 검증안은 실제 게임에서 측정한 결과를 담고 있지 않다.
