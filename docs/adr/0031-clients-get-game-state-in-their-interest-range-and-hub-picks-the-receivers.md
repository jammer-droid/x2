# 클라이언트는 관심 범위의 게임 상태만 받고, 받을 클라이언트는 hub가 고른다

gw는 hub가 보낸 `EntityState`를 붙은 클라이언트마다 따로 보낸다. 그래서 gw의 클라이언트 쪽 송신이 entity 수 × 클라이언트 수로 늘고, Micro의 50 Mbps(0007)에는 클라이언트 약 5명만 들어간다(X2-237). 이제 클라이언트는 관심 범위 안의 entity와 자기가 spawn한 entity의 `EntityState`만 받는다(관심 범위와 플레이어의 뜻은 `GLOSSARY.md`). 0022의 "gw로 가는 `EntityState`는 바뀌지 않는다"와 0009의 "관심 영역별로 골라 보내는 방식은 트래픽이 문제가 될 때 다룬다"를 이 결정으로 대체한다.

받을 클라이언트는 hub가 `Update`마다 고른다. 플레이어 위치는 hub의 entity table에 이미 있다. hub는 `ToClients { clients, payload }`를 gw마다 하나씩 보낸다. gw는 이 엔벨로프의 클라이언트 목록만 풀어 payload를 그 클라이언트들에 넘긴다.

- 플레이어가 없는 클라이언트는 자기가 spawn한 entity만 받는다. spawn하기 전이면 아무것도 받지 않는다. 플레이어가 스스로 despawn한 뒤도 같다.
- 관심 범위를 벗어난 entity를 따로 알리지 않는다. 권한 node는 멈춘 entity도 sim tick마다 `Update`를 보낸다. 그래서 클라이언트는 10 tick(0.5초) 동안 `EntityState`를 받지 못한 entity를 지운다. 다시 들어오면 처음 받는 `EntityState`가 그 entity를 다시 만든다.
- 관심 범위의 절반 폭은 hub 설정이고, 빠지면 20이다. 관심 범위는 화면(약 25 × 14 타일)보다 넓으므로, 떠난 entity가 지워질 때까지 남는 0.5초 동안 그 entity는 화면 밖에 있다.
- `Despawn`은 지금처럼 모든 node와 gw에 보내고, gw는 모든 클라이언트에 넘긴다.

## Considered Options

- hub가 클라이언트마다 `ToClient`로 보내기: 모두 한 마을에 모이면 hub→gw 메시지가 `Update` 수 × 받는 클라이언트 수로 는다.
- gw가 고르기: gw가 클라이언트마다 플레이어 위치를 들어야 해서, 연결 목록 외의 상태를 갖게 된다(0012).
- 0022처럼 벗어나는 `Update`를 Ordered로 넘기고 클라이언트가 위치로 지우기: node의 구역+halo는 고정되어 있지만 관심 범위는 플레이어를 따라 움직인다. 그래서 entity는 그대로이고 플레이어가 멀어진 경우를 클라이언트가 따로 판정해야 하고, 클라이언트가 관심 범위의 크기도 알아야 한다.
- hub가 클라이언트마다 보낸 entity를 들고 이탈을 알리기: hub에 클라이언트 수 × 받는 entity 수만큼 상태가 생긴다.
- 클라이언트가 볼 자리나 월드 전체를 요청하기: 인증(X2-124)이 없어 아무 클라이언트나 월드 전체를 받을 수 있다. 월드 전체를 봐야 하는 관측용 Unity는 운영자 입구(0024)로 받는다.

## Consequences

- 모두 한곳에 모이면 송신이 줄지 않는다. 플레이어 N명이 저마다 N명을 받는다.
- hub는 tick마다 플레이어 위치로 격자 칸 색인을 다시 만들어 받을 클라이언트의 후보를 좁힌다. node의 월드 뷰와 같은 격자를 쓴다. node에서 entity 전체를 훑는 방식이 부하 시험 중 CPU를 치솟게 했기 때문이다.
- 소유 node가 없는 구역의 entity는 멈추면서 `Update`도 끊긴다. 그래서 그 entity는 클라이언트 화면에서 사라졌다가, 다시 움직이면 돌아온다.
- Unity는 timeout으로 지운 entity를 `despawned`에 넣지 않고 `view.Npcs`에서도 뺀다. `despawned`에 넣으면 그 entity가 다시 들어와도 받지 않는다.
- 봇 하나가 받은 상태(`bot_entity_states_received_total`)는 관심 범위 안의 수가 된다.
