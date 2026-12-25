---
{
  "id": "melee-attack",
  "type": "Concept",
  "title": "근접 공격",
  "aliases": [
    "근접 공격",
    "melee attack",
    "공격 준비 판정 회복"
  ],
  "dimensions": [
    "any"
  ],
  "genres": [
    "action"
  ],
  "goals": [
    "준비·활성·회복 구간과 접촉 시점을 연결해 공격의 실행과 위험을 정의한다."
  ],
  "applicable_when": [
    "공격별 타이밍과 콤보·반격 가능성을 조절할 때"
  ],
  "avoid_when": [
    "애니메이션 프레임과 판정 tick의 대응이 정의되지 않은 경우"
  ],
  "related": [
    {
      "type": "uses",
      "target": "state-machine"
    },
    {
      "type": "visualized_by",
      "target": "sprite-pivot"
    },
    {
      "type": "visualized_by",
      "target": "root-motion"
    },
    {
      "type": "uses",
      "target": "hit-detection"
    },
    {
      "type": "uses",
      "target": "animation-cancel"
    },
    {
      "type": "uses",
      "target": "hitstop"
    }
  ],
  "parameters": [
    {
      "id": "startup",
      "unit": "tick",
      "description": "접촉 검사 전 준비 길이"
    },
    {
      "id": "active",
      "unit": "tick",
      "description": "피해 후보를 검사하는 길이"
    },
    {
      "id": "recovery",
      "unit": "tick",
      "description": "다음 일반 행동까지 회복 길이"
    }
  ],
  "validation": [
    "본문의 경계 입력·중복 사건 사례를 독립적으로 재현한다."
  ],
  "evidence": [
    "gd-frame-specific-attacks",
    "gd-frame-specific-attacks-review",
    "gd-framedata",
    "gd-framedata-review"
  ]
}
---

# 근접 공격

준비·활성·회복 구간과 접촉 시점을 연결해 공격의 실행과 위험을 정의한다.

공격자는 입력 수락 시 공격 인스턴스를 만들고 준비→활성→회복 순서로 진행할 수 있다. 활성 구간만 피해 후보를 만들고 회복 종료에서 일반 행동으로 돌아가는 흐름은 원문의 단계 설명을 적용한 설계다. 취소·피격·죽음이 발생하면 중간 종료 규칙이 필요하다.

검증 예시에서는 시작을 tick 0, 준비 4, 활성 3으로 두고 반열린 구간 [4, 7)에서만 판정한다. 이 번호 체계는 Ivan의 증가 후 카운터 5·6·7과 별개이므로 섞지 않는다. 첫·마지막 활성 tick과 다음 tick을 검사한다. 접촉 시점에 따라 남은 회복과 경직 관계가 달라지므로 공격 단계만으로 콤보 성공을 확정하지 않는다.

## 근거

- [공격 단계와 애니메이션 시간](../references/gd-frame-specific-attacks.md) · [원문](https://www.gamedeveloper.com/design/frame-specific-attacks-in-unity)
- [공격 경직과 프레임 유불리](../references/gd-framedata.md) · [원문](https://www.gamedeveloper.com/design/theory-aiding-asymmetrical-balance-with-frame-data)
