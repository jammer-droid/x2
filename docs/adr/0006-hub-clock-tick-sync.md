# node는 hub 시계에 tick 번호와 위상을 맞춘다

tick 번호는 hub 시각 ÷ `SIM_TICK`이다. node는 hub와 시각을 교환해 offset(hub 시계 − node 시계)을 추정하고, tick n을 node 시각 `n × SIM_TICK − offset`에 시작한다. 그래서 node들은 같은 순간을 같은 번호로 부르고, 같은 tick의 `Update`가 거의 같은 시각에 hub에 도착한다. hub는 도착 시각이 아니라 `Update.tick`으로 판단한다.

교환은 앱 계층(`TimeSync`, `TimeSyncReply`, Unreliable)에서 한다. net은 `Bytes`만 나른다(0002). node는 `TimeSync`에 보낸 시각을 싣고, hub는 받는 즉시 그 값과 자기 시각을 돌려주며 flush한다. node는 묶음 하나에서 RTT가 가장 작은 샘플의 `hub_time + rtt/2 − recv`를 offset으로 쓴다. 이 추정의 오차는 (가는 길 − 오는 길)/2이고, 대기가 가장 적은 샘플에서 상한이 가장 작다. 평균은 대기가 큰 샘플에 끌려간다.

## Considered Options

- hub가 tick마다 신호를 보내고 node는 받을 때 진행: 네트워크 흔들림이 곧 tick 흔들림이고, 신호를 잃으면 tick이 빠진다.
- OS 시계(NTP) 기준: 코드가 거의 없지만 기준이 x2 밖에 있고, 어긋나도 보이지 않는다.

## Consequences

- 값은 `src/bin/node.rs`와 `src/bin/hub/main.rs`의 상수에 둔다. 묶음은 `TimeSync` 8개를 10ms 간격으로 하나씩 flush한다(한 번에 flush하면 한 패킷에 묶여 함께 사라진다). 첫 동기화는 마지막 송신 뒤 200ms까지 답을 모으고, 답이 없으면 다시 보낸다. 그 전에는 시뮬레이션을 시작하지 않는다.
- 재동기화는 1초마다 묶음을 보내고 마지막 송신 뒤 200ms에 마감한다. 마감한 묶음의 offset이 쓰는 값과 2ms 넘게 다르면 바로 바꾼다. 측정 잡음은 따르지 않고, 드리프트는 쌓여서 넘을 때 고친다.
- offset이 바뀌면 다음 tick이 그만큼 일찍 또는 늦게 시작한다. 기한이 지난 tick은 바로 돌아, 멈췄던 node는 밀린 tick을 연달아 돌며 따라잡는다. 번호는 건너뛰거나 되돌아가지 않는다.
- hub는 entity에 저장된 tick보다 새롭지 않은 `Update`(늦게 온 것, 중복)와 현재 tick + 2보다 앞선 `Update`를 버린다. 조금 앞선 node의 tick N은 hub tick N−1에 도착하므로 앞섬 1 tick은 받아야 하고, 1을 여유로 더했다.
- 손실 프록시(한 방향 10~80ms) 아래에서는 추정이 십수 ms씩 흔들려 재동기화마다 offset이 옮겨질 수 있다. 앞섬이 1 tick 안이라 번호 판단에는 영향이 없다.
