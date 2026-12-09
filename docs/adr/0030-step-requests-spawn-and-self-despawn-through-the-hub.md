# step은 hub에 spawn과 자기 despawn을 요청한다

0021의 “node가 hub에 요청하는 길은 그것이 드는 기능이 생길 때 만든다”를 이 결정으로 대체한다. 시작할 때 만드는 entity는 계속 spawn 목록에서 읽는다.

`Game::step`은 보낼 entity 메시지, spawn할 위치와 내용, 자기 despawn 여부를 `StepOutput` 하나에 쓴다. 게임은 지울 id를 고르지 않는다. 권한 node가 방금 움직인 entity의 id를 붙인다. 같은 tick의 다른 step은 지우기 전 월드 뷰를 읽고, 다음 tick에는 지운 entity를 다시 움직이지 않는다.

node는 `Spawn`과 `Despawn`을 Ordered로 hub에 보낸다. hub는 spawn 위치를 맡을 node가 정해지면 id를 매겨 `Spawn`을 보낸다(0012). 소유 node는 게임 상태를 만들고 `Update`로 퍼뜨린다. 요청한 클라이언트가 없으므로 hub는 `Spawned`를 보내지 않고, 클라이언트나 gw가 끊겨도 이 entity를 지우지 않는다(0021). 자기 despawn 요청을 받으면 hub는 entity와 등록된 닉네임을 지우고 모든 node와 gw에 `Despawn`을 보낸다.

## Considered Options

- node마다 id 범위를 나눠 주기: 새 entity가 보이기까지 hub를 거치는 1~2 tick을 줄이지만, id 범위와 node 교체를 함께 관리해야 한다.

## Consequences

- step의 출력이 늘어도 `Game::step`의 시그니처는 바뀌지 않는다.
- 0022에서처럼 `Despawn`을 받으면 node는 그 id의 마지막 `Update` tick을 지운다. 다만 늦은 `Update`나 `Welcome` 스냅샷이 entity를 되살리지 않도록 지운 id를 기억한다. hub가 id를 재사용하지 않으므로 연달아 지운 id는 한 구간으로 합친다.
