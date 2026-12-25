---
{
  "id": "phaser-parry-counter-tutorial-review",
  "type": "Reference",
  "source_id": "phaser-parry-counter-tutorial",
  "source": {
    "kind": "article",
    "title": "Parry & Counter (Phaser 4 Tutorials)",
    "author": "Phaser",
    "url": "https://phaser.io/tutorials/game-mechanics/parry-counter",
    "locator": "§Opening the parry window, §Combining the spatial zone and the timing window, §Reflecting the projectile and selling the impact, §Calculating the real window and avoiding parry exploits (item 3, Guard fast projectiles against tunnelling), Show code (228 lines)"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://phaser.io/tutorials/game-mechanics/parry-counter",
    "checked_at": "2026-12-25",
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
    "Phaser 예제는 입력으로 220 ms 동안 창을 열고, 왼쪽으로 오는 탄환 중심이 x = 245~315 px 안에 있을 때 남은 시간이 양수이면 반사한다.",
    "예제는 같은 탄환의 진행 방향을 바꿔 재반사를 막고, 반사탄이 적에게 돌아온 뒤 피해 수치를 글자로 표시한다."
  ],
  "hypotheses": [
    "판정 영역과 타이머가 동시에 유효한 구간을 계산하면 긴 갱신 간격에서 생긴 누락과 너무 이른 입력을 구별할 수 있다."
  ],
  "transferable_principles": [
    "설계자는 그림의 크기와 충돌 검사 범위를 따로 명시한다.",
    "검증자는 패링 성공, 투사체의 귀환, 실제 체력 변화를 별개 사건으로 검사한다."
  ]
}
---

# 투사체를 튕겨 내는 시간과 거리

Phaser의 [Parry & Counter](https://phaser.io/tutorials/game-mechanics/parry-counter)는 Phaser 4.3 튜토리얼이다. 아래 관측은 튜토리얼의 네 절과 Show code에 실린 [v4.3.0 예제](https://phaser.io/oss/examples/v4.3.0/game%20mechanics/combat/view/parry-counter)의 `attemptParry`, `update`, `triggerParry`를 대조한 결과다. 원문과 예제는 분석에만 사용했다.

## 원문 관측 — 수동 입력부터 반사탄의 귀환까지

1. 스페이스 키나 포인터 입력은 자동 시연을 끄고 `attemptParry`를 부른다. 함수는 남은 시간이 양수이면 재입력을 무시하고, 그렇지 않으면 220 ms를 설정한다. 기본 예제는 헛친 뒤 추가 대기 시간을 두지 않는다.
2. `update`는 남은 시간에서 `delta`(ms)를 먼저 빼고 최솟값을 0으로 제한한다. 화면은 x = 245~319 px, y = 290~400 px에 둥근 사각형을 그린다. 수평 판정은 x = 245~315 px만 사용한다. 따라서 오른쪽 끝의 4 px는 표시 안쪽이어도 판정 밖이다. 탄환의 y는 345 px로 고정된다.
3. 코드는 탄환을 왼쪽 350 px/s 또는 오른쪽 620 px/s로 이동시킨다. 매 갱신의 변위는 부호를 붙인 속력에 `delta / 1000`초를 곱한 값이다. 자동 시연이 켜져 있으면 코드가 이동 후 왼쪽 진행 탄환의 x = 260~286 px에서 패링을 직접 시도한다. 검증자는 수동 입력 실험에서 이 동작을 제외해야 한다.
4. `update`는 이동한 탄환의 중심 x로 다음 분기 중 하나를 처리한다.

| 사건 | 발동 조건 | 코드가 바꾸는 상태 |
| --- | --- | --- |
| 반사 | 왼쪽 진행, `245 ≤ x ≤ 315`, 남은 시간 > 0 | `triggerParry`가 방향을 오른쪽으로 바꾸고 성공 횟수를 올린다. 다음 이동부터 빨라진다. |
| 놓침 | 왼쪽 진행, `x < 220` | 기사가 피격 동작을 보인다. 예제는 탄환을 없애고 700 ms 뒤에 발사하도록 예약한다. |
| 귀환 | 오른쪽 진행, `x ≥ enemy.x − 35` | 적이 x = 650 px에 있으면 경계는 615 px다. 예제는 적의 반응과 수치를 표시하고 탄환을 없앤 뒤 900 ms 후에 발사하도록 예약한다. |

왼쪽으로 오는 탄환은 `220 ≤ x < 245`에서 이미 패링 구간을 지났지만 놓침도 아직 확정되지 않는다. 반사 직후에는 방향 조건이 같은 탄환의 재반사를 막는다. `triggerParry`는 남은 시간을 0으로 만들지 않는다. 튜토리얼은 반격 피해를 50으로 설명하지만 예제의 귀환 분기는 `COUNTER -50!` 문구를 띄운다. 이 코드에서 적의 체력 차감은 확인되지 않는다.

## 계산으로 확인한 경계

튜토리얼 마지막 절이 제시한 420 ms는 **연속 시간 모델로 근사한 허용 폭**이다. 탄환이 x = 315 px에 도달한 순간을 0 ms로 두면, 판정 영역을 통과하는 데 `(315 − 245) / 350 = 0.2`초가 걸린다. 입력 즉시 판정한다고 가정하면 탄환의 체류 구간 [0, 200] ms와 입력 창 [입력, 입력 + 220) ms가 겹치는 입력 시각은 (−220, 200] ms다. 정확히 220 ms 먼저 누르면 진입 때 잔여 시간이 0이어서 실패한다. 실제 코드는 갱신마다 타이머를 차감하고 이동한 다음에만 확인하므로 이 범위의 모든 입력을 보장하지 않는다.

예제와 별도로, 검증자가 x = 316 px에서 왼쪽으로 1,500 px/s로 움직이는 점을 가정하고 창을 계속 열어 두면 다음 차이가 생긴다.

| 초당 갱신 횟수 | 한 번의 이동 거리 | 다음 x | 끝점만 검사 | 이동 선분 검사 |
| --- | --- | --- | --- | --- |
| 60회 | 25 px | 291 px | 구간 안 | 구간과 교차 |
| 20회 | 75 px | 241 px | 구간 누락 | 구간과 교차 |

고정 60회/초에서 한 번에 70 px를 **넘으려면** 속력이 4,200 px/s보다 커야 한다. 따라서 검증자는 속력만으로 누락을 예측할 수 없고 갱신 간격도 확인해야 한다.

## 적용 가설과 검증

원문은 입력과 동시에 350~500 ms의 재시도 제한을 시작하고 성공하면 제한을 푸는 방안을 제안한다. 이 수치는 기본 예제에 적용되지 않았다. 설계자는 성공 후에도 남은 패링 창을 다음 탄환이 쓸 수 있는지 따로 정해야 한다.

검증자는 [패링](../core/parry.md) 입력을 고정하고 [투사체](../core/projectile.md)의 속력과 갱신 간격을 하나씩 바꿔 위 표를 재현한다. [이동 선분 검사](../core/continuous-collision.md)로 바꾸면 검증자는 구간 진입과 타이머 만료가 한 갱신에 함께 일어날 때도 **실제로 겹친 시각**이 있는지 확인한다. 계산은 예제의 실행 결과나 권장 난도를 뜻하지 않는다.
