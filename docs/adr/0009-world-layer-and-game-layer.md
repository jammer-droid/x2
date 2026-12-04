# 월드 계층은 id, tick, 위치만 알고 게임 상태는 bytes로 나른다

비주얼라이저가 끝나면 그 위에서 게임을 만든다. 그래서 구역을 나누고 권한과 tick 번호를 정하는 월드 계층과, entity가 무엇이고 한 sim tick에 무엇을 하는지 정하는 게임 계층을 나눈다. 월드 계층이 entity에 대해 아는 것은 `id`, `tick`, 위치뿐이다. 위치는 권한 판정에 필요해서 월드 계층에 둔다. 나머지 게임 상태는 bytes로 싣고 풀지 않는다. 게임은 `Game` trait(`spawn`, `step`)으로 꽂는다.

구역 배치는 hub 설정에 둔다. 항목 하나가 구역 하나이고 목록 순서가 구역 번호다. `x = [a, b]`는 a 이상 b 미만이고 y는 월드 전체다. hub가 하나일 때는 목록이 월드를 빈틈과 겹침 없이 덮어야 하고, hub는 시작할 때 이를 검사한다. node는 설정으로 맡을 구역 번호를 받는다.

## Considered Options

- hub가 붙은 순서대로 구역을 배정: 죽은 node의 peer는 timeout(10초) 뒤에 빠진다. 그 전에 다시 붙은 node는 같은 구역을 받지 못한다.
- 구역 수 N만 적고 월드를 N등분: hub가 하나일 때는 짧지만, 샤딩하면 hub마다 자기 구역 목록을 적어야 한다.
- 계층마다 crate를 나누기: 게임 구현이 하나뿐일 때 crate 경계를 먼저 그으면 경계를 짐작으로 정하게 된다. 지금은 모듈로 나누고, 두 번째 게임 구현이 생기면 crate를 나눈다.

## Consequences

- proto의 `Update`는 월드 계층의 엔벨로프(`id`, `tick`, `x`, `y`, `bytes state`)가 된다. 게임 상태는 게임마다 따로 둔 proto 파일(비주얼라이저는 `visualizer.proto`의 `Ball`)에 정의해 `state`에 싣는다. Unity 클라이언트(`X2Client.cs`)도 함께 바뀐다.
- entity id는 entity를 가리키기만 하고 구역 정보를 담지 않는다. entity는 구역을 자유롭게 오가고, 어느 구역에 있는지는 위치로 정한다. id는 hub가 spawn할 때 매긴다(0012). `spawn`은 받은 위치에서 게임 상태만 만든다.
- node가 붙으면 hub는 Large 채널의 `Welcome`에 맡을 구역의 entity 스냅샷을 실어 보낸다. 스냅샷은 위치가 그 구역 안인 entity다. 재시작한 node나 다른 머신에서 다시 뜬 node는 이 스냅샷에서 이어 가고, 붙을 때 spawn하지 않는다.
- hub는 모든 `Update`를 모든 node에 보낸다. 관심 영역별로 골라 보내는 방식은 트래픽이 문제가 될 때 다룬다.
- 소유 node가 없는 구역의 entity는 멈춘다. 다른 entity가 그 구역에 들어와도 멈춘다. failover는 Nomad를 도입할 때 다룬다.
