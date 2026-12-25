---
{
  "id": "gaffer-timestep-review",
  "type": "Reference",
  "source": {
    "kind": "article",
    "title": "Fix Your Timestep!",
    "author": "Glenn Fiedler",
    "url": "https://gafferongames.com/post/fix_your_timestep/",
    "locator": "Free the physics; The final touch"
  },
  "rights": {
    "license": {
      "type": "Copyright; analysis only"
    },
    "evidence_url": "https://gafferongames.com/post/fix_your_timestep/",
    "checked_at": "2026-12-24",
    "permitted_uses": {
      "analysis": "allowed",
      "local_storage": "unknown",
      "generation_input": "unknown",
      "commercial_use": "unknown",
      "modification": "unknown",
      "redistribution": "unknown"
    },
    "attribution": "Glenn Fiedler"
  },
  "observations": [
    "고정 간격 소비와 잔여 시간 이월을 통해 시뮬레이션과 렌더를 분리한다."
  ],
  "hypotheses": [
    "같은 tick 입력을 다른 렌더 빈도로 재생하면 시간 분리 계약을 검증할 수 있다."
  ],
  "transferable_principles": [
    "고정 시간 간격만 소비하고 잔여 시간은 이월한다.",
    "시뮬레이션 상태와 표시 보간을 분리하며 과부하 비용을 명시한다."
  ],
  "source_id": "gaffer-timestep"
}
---

# Fix Your Timestep!

고정 간격 소비와 잔여 시간 이월을 통해 시뮬레이션과 렌더를 분리한다.

## 원문 위치

[Free the physics, The final touch](https://gafferongames.com/post/fix_your_timestep/)에서 해당 내용을 확인한다.

## 적용 한계

고정 간격은 타 플랫폼의 비트 동일성을 보장하지 않는다. 본문의 60fps 렌더·50Hz 물리 예시는 균일 주기에서 0회 또는 1회가 맞다.

## 시간 간격 선택의 차이

렌더 프레임마다 고정된 시간을 한 번 진행하면 렌더 속도가 게임 속도를 결정한다. 실제 경과 시간을 그대로 쓰는 가변 dt는 큰 간격에서 물리 동작이 달라지거나 불안정해질 수 있다. Semi-fixed 방식은 최대 간격으로 시간을 나누지만 마지막 잔여 스텝의 길이가 달라진다. 완전히 고정된 간격을 원하는 경우에는 잔여 시간을 다음 프레임으로 넘겨야 한다.

누적기 방식은 렌더 사이 경과 시간을 더하고, 누적량이 dt 이상인 동안 시뮬레이션을 한 번씩 진행하며 dt를 뺀다. 렌더가 50fps이고 물리가 100Hz라면 균일한 간격에서 표시 한 번당 물리 두 번이 필요하다. 렌더가 더 빠르면 물리를 진행하지 않는 표시 프레임도 생긴다.

## 과부하와 표시

계산 비용이 따라잡아야 할 시간보다 커지면 다음 프레임의 처리량이 다시 늘어나는 악순환이 생긴다. 비용에 여유를 두거나 프레임당 최대 업데이트 수를 제한할 수 있다. 제한은 계산량을 줄이는 대신 시뮬레이션이 실제 시간보다 늦어지는 비용을 가진다.

잔여 시간 비율 alpha = accumulator / dt로 직전 상태와 현재 상태를 보간하면 표시를 매끄럽게 만들 수 있다. 이 값은 아직 계산하지 않은 미래 상태를 예측한 결과가 아니다. 보간 결과를 물리 상태에 되먹이지 않는다.

## 과부하에서 보간의 경계

alpha = accumulator / dt가 보간 비율이 되려면 누적량이 dt보다 작아야 한다. 업데이트 상한 때문에 여러 tick의 밀린 시간이 남아 있다면 같은 식이 1을 넘어 외삽이 될 수 있다. 구현자는 밀린 시간 유지·제한·별도 표시 정책 중 무엇을 사용할지 정하고 과부하 조건에서 검사해야 한다.

## 적용 검증

같은 tick 입력 목록을 30fps와 144fps 렌더 조건에서 실행하고 마지막 시뮬레이션 상태를 비교한다. 표시 좌표는 보간 때문에 다를 수 있으므로 비교 대상을 혼동하지 않는다. 인위적으로 계산 시간을 늘렸을 때 반복 상한과 지연 정책이 실제로 지켜지는지도 검사한다. 이 검증만으로 다른 빌드와 하드웨어의 결정성을 주장할 수는 없다.
