# step은 hub에 spawn과 자기 despawn을 요청한다

0021의 “node가 hub에 요청하는 길은 그것이 드는 기능이 생길 때 만든다”를 이 결정으로 대체한다. 시작할 때 만드는 entity는 계속 spawn 목록에서 읽는다.

`Game::step`은 보낼 entity 메시지, spawn할 위치와 내용, 자기 despawn 여부를 `StepOutput` 하나에 쓴다. 게임은 지울 id를 고르지 않는다. 권한 node가 방금 움직인 entity의 id를 붙인다. 같은 tick의 다른 step은 지우기 전 월드 뷰를 읽고, 다음 tick에는 지운 entity를 다시 움직이지 않는다.

node는 `Spawn`을 Ordered로 hub에 보낸다. hub는 spawn 위치를 맡을 node가 정해지면 id를 매겨 `Spawn`을 보낸다(0012). 소유 node는 게임 상태를 만들고 `Update`로 퍼뜨린다. 요청한 클라이언트가 없으므로 hub는 `Spawned`를 보내지 않고, 클라이언트나 gw가 끊겨도 이 entity를 지우지 않는다(0021).

자기 despawn을 요청한 step의 entity 메시지는 따로 보내지 않고 `Despawn` 요청에 실어 Unordered로 보낸다. 그 entity의 마지막 `Update`는 보내지 않는다. hub는 그 id가 entity table에 있을 때만 entity와 등록된 닉네임을 지우고, id만 실은 `Despawn`을 모든 node와 gw에 Ordered로 보내고, 실린 메시지를 하나씩 일반 entity 메시지처럼 받는 entity의 권한 node로 넘긴다. id가 이미 없으면 요청과 실린 메시지를 모두 버린다. 이양 순간에 두 node가 같은 아이템이나 투사체를 각자 step해도, hub의 entity table이 despawn을 한 번만 받아들이므로 먼저 닿은 요청 하나만 효과를 낸다. 이양 받는 node는 넘겨주는 node의 마지막 상태를 기다리지 않는다(0010). 먼저 닿은 결정이 효과 없이 사라지는 것이나 다른 대상을 고른 것이어도 그것이 남는다.

## Considered Options

- node마다 id 범위를 나눠 주기: 새 entity가 보이기까지 hub를 거치는 1~2 tick을 줄이지만, id 범위와 node 교체를 함께 관리해야 한다.

## Consequences

- step의 출력이 늘어도 `Game::step`의 시그니처는 바뀌지 않는다.
- 0022에서처럼 `Despawn`을 받으면 node는 그 id의 마지막 `Update` tick을 지운다. 다만 늦은 `Update`나 `Welcome` 스냅샷이 entity를 되살리지 않도록 지운 id를 기억한다. hub가 id를 재사용하지 않으므로 연달아 지운 id는 한 구간으로 합친다.
