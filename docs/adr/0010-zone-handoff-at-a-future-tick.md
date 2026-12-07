# 구역 이양은 미래의 tick 번호에서 구역 단위로 한다

node를 무중단으로 교체하려면 구역 z를 맡은 node A가 돌고 있을 때 node B를 띄우고, z의 entity를 멈추지 않고 B에게 넘길 수 있어야 한다. 나중의 동적 분할도 이 이양 위에서 돈다. 그래서 이미 소유 node가 있는 구역으로 다른 node가 붙으면 거부하지 않고 이양으로 처리한다. 다만 구역의 소유 변경은 한 번에 하나다. join을 받은 때부터 그 from_tick까지 그 구역으로 온 다른 join은 `JoinRejected`(Ordered)로 거절한다. 진행 중인 join을 덮어쓰면 그 join이 끝나지 않고, from_tick 전에 다음 이양을 정하면 약속한 from_tick보다 먼저 권한 node가 바뀐다. 거절된 node는 0이 아닌 종료 코드로 끝나고, supervisor가 다시 띄우는 것이 재시도다. 없는 구역 번호의 join도 같은 메시지로 거절한다.

이양은 entity마다가 아니라 구역 단위로 한다. B는 첫 시계 동기화를 마친 뒤 `Join`을 보낸다. hub는 B가 `Welcome`(Large, 구역 스냅샷)을 모두 받은 것을 net의 `LargeAcked`로 확인하고, A와 B에 `Probe`(Unordered)를 보내 돌아온 시각으로 RTT를 잰다. 둘 다 돌아오면 tick 번호 T를 정해 `ZoneOwner { zone, node, from_tick: T }`를 Ordered로 모든 node에 보낸다. A는 T−1까지, B는 T부터 z의 entity를 움직인다. B는 T 전에도 hub가 join 중인 node에 넘기는 A의 `Update`를 받으므로(0022), 받은 마지막 상태에서 이어 움직인다. hub는 z의 entity에 대해 tick < T인 `Update`는 A에게서, tick ≥ T인 `Update`는 B에게서만 받는다. 처음 맡는 구역도 A 없이 같은 절차를 밟는다.

## Considered Options

- 나중 node를 거부: 실수로 두 번 띄운 node는 막지만, 새 node를 먼저 띄우고 옛 node를 빼는 교체가 안 된다.
- 받는 즉시 권한을 넘기기: A와 B가 같은 tick에 같은 entity를 함께 움직이거나 둘 다 움직이지 않는 구간이 생긴다. 미래의 tick 번호를 정하면 두 node가 같은 경계에서 바뀐다(0006).
- `Welcome`의 스냅샷만으로 넘기기: 스냅샷은 정확히 T 시점의 상태가 아니다. 이후 상태는 hub가 join 중인 node에 넘기는 `Update`로 받으므로 스냅샷은 이양 전에 미리 받기만 하면 된다.
- `Welcome`을 큐에 넣은 것만 확인하고 T를 정하기: B가 스냅샷을 다 받기 전에 T가 올 수 있다.
- net의 RTT 추정을 앱과 나누는 변수로 꺼내기: net에 앱과 함께 쓰는 상태가 생긴다. `Probe`는 net을 건드리지 않고 지금 경로의 RTT를 앱 계층에서 잰다(0006과 같은 방식).
- 소유 변경이 진행 중일 때 온 join을 hub의 대기열에 두기: supervisor의 재시작이 이미 재시도를 맡는다. 대기열을 두면 기다리는 node의 끊김과 차례를 hub가 따로 챙겨야 한다.
- 이양이 끝나기 전에 다음 이양을 이어 붙이기(연쇄 이양): 소유 기록이 prev 하나로 모자라 tick 구간마다 소유 node를 적어야 하고, node의 단계도 넘겨주는 중에 다시 받는 경우가 생긴다. 동적 분할이 필요로 할 때 hub의 소유 기록과 node의 단계를 함께 바꾼다.
- 소유 변경 절차마다 async task를 띄우기: 회신을 그 task로 넘기는 경로와, 소유 표를 hub의 run과 함께 쓰는 동시성이 생긴다. 절차는 소유 표를 가진 run 안에서 상태 머신으로 돈다.

## Consequences

- 권한 node는 그 tick에 entity 위치를 담은 구역의 소유 node다. entity별 `Authority` 메시지는 없어진다.
- T = 지금 tick + 1 + ⌈3 × max(RTT_A, RTT_B, SIM_TICK) ÷ SIM_TICK⌉. 3배는 `ZoneOwner`의 편도(0.5 RTT)에 재전송 한 번의 대기(RTO = 2 RTT)를 더한 값이고, 1은 node의 tick 위상이 어긋나는 몫이다. RTT를 SIM_TICK보다 짧게 보지 않는 것은 node가 `ZoneOwner`를 tick 시작에만 반영해서, localhost처럼 RTT가 수 ms면 여유가 tick 한두 개로 줄기 때문이다.
- 빠진 tick을 따라잡을지는 게임 계층이 정한다. 월드 계층은 tick마다 step을 한 번만 돈다. 이양 구간에 A의 T−1 `Update`를 잃으면 B는 그 앞 상태에서 한 번 step하고, hub가 받는 tick 번호에 빈칸 하나가 생긴다.
- 구역 소유와 그 변경 절차는 hub의 `Zones`(`src/bin/hub/zones.rs`)가, node의 단계는 `world.rs`의 `Phase`가 맡는다.
- 맡은 구역이 모두 넘어간 node는 스스로 종료한다.
- 판정 기준: 이양 구간에서 hub가 받은 z의 각 entity `Update`의 tick 번호에 2를 넘는 빈칸이 없고, 위치가 step 한 번의 거리 안에서 이어진다.
- 서버의 node 교체는 hub를 재시작하지 않고 node만 바꾼다. x2에서는 `deploy/hosts/x2/process-compose.yaml`의 `node-spare`를 시작한다.
