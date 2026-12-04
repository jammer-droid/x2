# spawn은 클라이언트가 요청하고, hub가 id와 spawn한 클라이언트를 기록한다

실제 게임에서 entity는 클라이언트의 로그인 같은 사건으로 생긴다. 그래서 node가 붙을 때 entity를 만들지 않고, 클라이언트가 위치를 담아 spawn을 요청한다. 요청은 gw를 거쳐 hub로 가고, hub가 id를 매긴 뒤 그 위치를 담은 구역의 소유 node에 넘긴다. 소유 node는 게임 상태를 만든다. hub는 entity마다 spawn한 클라이언트(gw, gw가 매긴 클라이언트 번호)를 적어 두고, 그 클라이언트나 gw가 끊기면 entity를 despawn한다.

gw는 클라이언트 메시지를 `FromClient { client, payload }`로 감싸 넘기고, 클라이언트가 끊기면 `ClientLeft { client }`를 보낸다. hub가 한 클라이언트에 보낼 것은 `ToClient { client, payload }`로 감싸고, gw는 이 엔벨로프만 풀어 그 클라이언트에 보낸다. gw는 payload를 풀지 않고 연결 목록 외의 상태를 갖지 않는다(0008).

## Considered Options

- node가 붙을 때 자기 구역에 spawn: entity가 구역을 넘어가 있는 동안 node를 재시작하면 같은 entity를 또 만든다. join과 spawn은 다른 사건이다.
- id에 구역 번호나 node id를 담기: entity가 구역에 묶인다. 재시작한 node가 순번을 0부터 세면 살아 있는 entity와 id가 겹친다. spawn이 어차피 hub를 거치므로 hub가 매기면 추가 왕복이 없다.
- gw가 클라이언트별 entity 목록을 갖기: gw가 상태를 가져 로드밸런서 뒤에 아무렇게나 늘릴 수 없고, gw가 죽으면 지울 entity를 모른다.
- 소유 node가 없는 구역으로 온 spawn을 버리거나 거절을 알리기: 서버를 띄운 뒤 node가 구역을 맡기 전마다 일어나고, 클라이언트마다 다시 요청하는 처리가 필요하다.

## Consequences

- hub는 entity table에 없는 id의 `Update`를 버린다. despawn된 entity의 늦은 `Update`가 entity를 되살리지 않는다.
- 소유 node가 없는 구역으로 온 spawn은 hub가 요청만 쥐고 있다가 소유 node가 정해지면 넘긴다. id를 매기고 `Spawned`를 보내는 것도 그때다. hub는 게임 상태를 만들 수 없어, 먼저 entity table에 적으면 게임 상태가 빈 entity가 `Welcome` 스냅샷에 실린다. 요청한 클라이언트나 gw가 끊기면 쥔 요청을 버린다.
- 이양이 정해진 구역으로 온 spawn은 from_tick 전이어도 새 소유 node에 넘긴다(0010). 옛 소유 node에 넘기면, 그 node의 마지막 tick 뒤에 닿은 spawn은 어느 node도 움직이지 않는다.
- id는 hub 하나 안에서만 유일하다. hub를 샤딩할 때 hub 사이의 id를 정한다(0008).
