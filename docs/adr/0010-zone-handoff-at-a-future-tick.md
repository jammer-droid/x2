# 구역 이양은 미래의 tick 번호에서 구역 단위로 한다

Status: amended by 0020, 0024

node를 무중단으로 교체하기 위해 이양은 entity별이 아닌 구역 단위로, 두 node가 같은 시계 기준([0006](0006-hub-clock-tick-sync.md))을 공유하는 미래 tick 번호 T에서 수행한다. hub는 새 node의 `Welcome`(Large) 수신을 `LargeAcked`로 확인하고 양쪽 node의 `Probe` RTT를 잰 뒤, `T = 현재 tick + 1 + ⌈3 × max(RTT_A, RTT_B, SIM_TICK) ÷ SIM_TICK⌉`(편도+재전송 1회 여유 + 위상 오차 1 tick; node가 tick 시작에만 반영하므로 로컬 저지연에서도 `SIM_TICK` 하한 적용)을 `ZoneOwner`(Ordered)로 즉시 flush해 알린다([0002](0002-net-common-interface.md)). 옛 node는 `T−1`까지, 새 node는 `T`부터 움직이며, hub는 같은 경계로 `Update` 권한을 전환한다.

n→m 분할·병합 통합은 [0020](0020-zone-layout-changes-at-one-tick-and-new-zones-take-new-nodes.md)으로, join 기반 교체 대신 운영자 `Replace`와 대기 node 배정은 [0024](0024-zone-change-requests-use-a-private-tcp-entrance.md)로 보완됐다.

## Considered Options

- 받는 즉시 권한 전환: 두 node가 같은 tick을 중복 실행하거나 공백이 생긴다.
- `Welcome` 스냅샷만으로 이양: 스냅샷은 T 시점 상태가 아니므로 T 전까지 이어지는 `Update` 스트림이 필요하다([0022](0022-node-holds-its-zone-and-halo-and-hub-picks-the-receivers.md)).
- 진행 중 이양 위에 연쇄 이양 허용: 소유 이력이 tick 구간 배열로 복잡해지고 node 상태 머신이 늘어난다. 구역당 소유 변경은 한 번에 하나로 제한한다.
- net 내부 RTT 추정 공유: 앱과 net 간 공유 상태를 피하기 위해 `Probe`로 앱 계층에서 직접 잰다.

## Consequences

- 권한 node는 그 tick에 entity 위치가 속한 구역의 소유 node로 일원화되며, entity별 `Authority` 메시지는 두지 않는다.
- 맡은 구역이 모두 넘어간 옛 node는 스스로 종료한다.
- 이양 경계에서 옛 node의 마지막 `Update`가 유실되면 새 node는 직전 상태에서 이어 step하므로 tick 번호에 짧은 빈칸이 생길 수 있다.
