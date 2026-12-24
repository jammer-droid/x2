# 남는 대기 node 내리기

hub는 대기 node가 목표(`standby`)보다 많아도 내리지 않는다. node 수는 늘리기만 하고, 줄어드는 것은 구역을 넘긴 node가 스스로 끝날 때뿐이다([node-lifecycle](../docs/specs/world/node-lifecycle.md)).

## Why this is out of scope

대기 node가 남는 것은 hub 혼자 다시 뜰 때다. 옛 node들은 hub를 잃고 0이 아닌 코드로 끝나 다시 뜨고, 구역 번호 없이 붙는다. hub는 설정의 구역 배치부터 구역을 나눠 주므로, 분할로 늘었던 node가 대기 node로 남는다. 배포는 모든 프로세스를 함께 다시 띄워([architecture](../docs/specs/architecture.md)) 이렇게 되지 않는다.

남는 대기 node를 그대로 두어도 되는 까닭:

- 대기 node는 구역을 받기 전까지 entity를 움직이지 않아 CPU를 거의 쓰지 않는다. 수는 `max_nodes`를 넘지 않는다.
- 다음 분할이 그 node를 쓴다. 분할 한 번에 대기 node 둘을 쓰고, 그동안 hub는 node를 새로 띄우지 않는다. 그래서 부하가 다시 오르면 남는 수가 저절로 줄어든다.

내리려면 hub가 대기 node에 끝내라고 알리는 메시지와, node가 0으로 끝나는 길이 더 든다. 그리고 그 판정이 hub가 모자란 node를 새로 띄우는 판정과 맞물린다. 다시 붙는 동안 hub는 연결이 모자라다고 보고 새 node를 띄우기 때문이다. 이 비용이 남는 대기 node의 비용보다 크다.

node마다 호스트 자원을 예약하는 곳(Nomad allocation, [node-lifecycle](../docs/specs/world/node-lifecycle.md))에서 남는 node가 자리를 막는 일이 실제로 보이면 다시 연다.

## Prior requests

- X2-179: "hub가 다시 뜬 뒤 남는 대기 node를 내린다"
