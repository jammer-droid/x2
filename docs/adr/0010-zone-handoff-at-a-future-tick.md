# 구역 이양은 미래의 tick 번호에서 구역 단위로 한다

node를 무중단으로 교체하려면 구역 z를 맡은 node A가 돌고 있을 때 node B를 띄우고, z의 entity를 멈추지 않고 B에게 넘길 수 있어야 한다. 나중의 동적 분할도 이 이양 위에서 돈다. 그래서 이미 소유 node가 있는 구역으로 다른 node가 붙으면 거부하지 않고 이양으로 처리한다.

이양은 entity마다가 아니라 구역 단위로 한다. hub가 tick 번호 T를 정해 `ZoneOwner { zone, node, from_tick: T }`를 Ordered로 모든 node에 보낸다. A는 T−1까지, B는 T부터 z의 entity를 움직인다. B는 브로드캐스트로 받은 마지막 상태에서 출발하고, A의 T−1 `Update`를 잃었으면 가진 마지막 tick부터 T까지 step을 몰아서 돌린다. hub는 z의 entity에 대해 tick < T인 `Update`는 A에게서, tick ≥ T인 `Update`는 B에게서만 받는다.

## Considered Options

- 나중 node를 거부: 실수로 두 번 띄운 node는 막지만, 새 node를 먼저 띄우고 옛 node를 빼는 교체가 안 된다.
- 받는 즉시 권한을 넘기기: A와 B가 같은 tick에 같은 entity를 함께 움직이거나 둘 다 움직이지 않는 구간이 생긴다. 미래의 tick 번호를 정하면 두 node가 같은 경계에서 바뀐다(0006).
- `Welcome`의 스냅샷만으로 넘기기: 스냅샷은 정확히 T 시점의 상태가 아니다. 이후 상태는 브로드캐스트로 받으므로 스냅샷은 이양 전에 미리 받기만 하면 된다.

## Consequences

- 권한 node는 그 tick에 entity 위치를 담은 구역의 소유 node다. entity별 `Authority` 메시지는 없어진다.
- T는 지금 tick에 RTT를 덮는 만큼을 더한 값이다. hub는 B에게 보낸 `Welcome`의 송신 결과를 확인한 뒤 T를 정한다.
- 맡은 구역이 모두 넘어간 node는 스스로 종료한다.
- 판정 기준: 이양 구간에서 hub가 받은 z의 각 entity `Update`의 tick 번호에 2를 넘는 빈칸이 없고, 위치가 step 한 번의 거리 안에서 이어진다.
- 서버의 node 교체는 hub를 재시작하지 않고 node만 바꾼다. 지금의 `ship.sh`는 `x2.service`를 통째로 재시작해 hub도 끊긴다.
