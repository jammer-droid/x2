# 클라이언트는 관심 범위의 게임 상태만 받고, 받을 클라이언트는 hub가 고른다

Status: active

gw가 모든 `EntityState`를 모든 클라이언트에 복제하면 송신량이 `entity 수 × 클라이언트 수`로 늘어 gw 인터넷 대역 상한([0007](0007-vcn-game-links-gw-on-public-subnet.md))에 금방 닿는다([0009](0009-world-layer-and-game-layer.md)·[0022](0022-node-holds-its-zone-and-halo-and-hub-picks-the-receivers.md) 보완). 이제 클라이언트는 자기 관심 범위 안 entity와 자기가 spawn한 entity의 `EntityState`만 받는다. hub가 `Update`마다 플레이어 위치 격자 색인으로 수신 클라이언트를 골라 gw별 `ToClients { clients, payload }`로 묶어 보내고, gw는 목록만 풀어 중계한다([0012](0012-client-spawn-hub-owns-id-and-client.md)).

- 관심 범위 이탈은 별도 메시지로 알리지 않는다. 권한 node가 멈춘 entity도 매 sim tick `Update`를 보내므로, 클라이언트가 일정 tick 동안 `EntityState`를 받지 못한 entity를 화면에서 제거한다(관심 범위가 화면보다 넓어 제거 전에는 화면 밖에 있다).
- `Despawn`은 모든 node·gw·클라이언트에 계속 전파한다.
- 일반 클라이언트는 인증이 없어 월드 전체 구독을 허용하지 않으며, 월드 전체가 필요한 관측용 Unity는 사설 운영자 TCP 입구([0024](0024-zone-change-requests-use-a-private-tcp-entrance.md))로 `EntityState`를 받는다.

## Considered Options

- 클라이언트마다 개별 `ToClient` 송신: 한 곳에 모이면 hub→gw 메시지가 `Update 수 × 클라이언트 수`로 폭증한다.
- gw에서 관심 범위 필터링: gw가 플레이어 위치를 보관하게 되어 무상태 원칙([0008](0008-scale-out-gw-behind-lb-hub-by-zone-sharding.md))이 깨진다.
- hub가 클라이언트별 노출 entity 목록을 들고 이탈 알림: hub 상태가 `클라이언트 수 × 노출 entity 수`로 커진다.

## Consequences

- 플레이어가 한곳에 밀집하면 송신량 절감 효과가 줄어든다.
- 소유 node가 없는 구역의 entity는 `Update`가 끊겨 클라이언트 타임아웃으로 일시 사라졌다가 소유 node가 붙으면 다시 나타난다.
- 클라이언트는 타임아웃으로 지운 entity를 영구 `despawned` 목록에 넣지 않아야 재진입 시 다시 표시된다.
