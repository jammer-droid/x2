# node는 구역과 halo의 entity만 들고, 받을 node는 hub가 고른다

Status: amended by 0031

hub가 모든 `Update`를 모든 node에 브로드캐스트하면([0009](0009-world-layer-and-game-layer.md)) 트래픽과 메모리가 `entity 수 × node 수`로 커진다. 이를 막기 위해 node는 맡은 구역의 entity와 halo 안의 ghost만 관리하고, `Update`마다 직전 위치와 새 위치를 기준으로 수신 node(구역+halo 소유·join 중·이양 전 옛 소유 node)를 hub가 선택해 전달한다.

- **유지 중(구역+halo 안)**: `Update`를 Unreliable로 보낸다. 별도 진입 메시지는 두지 않으며, `Update`가 전체 상태이므로 처음 닿는 패킷이 곧 ghost 생성이다.
- **이탈(구역+halo 밖) / 구역 통과**: 해당 `Update`를 Ordered로 보내 직전 수신 node가 ghost를 지우거나 새 권한 node가 상태를 놓치지 않게 한다.
- **순서 역전 방지**: UDP 순서 뒤바뀜으로 이탈(Ordered) 뒤에 옛 halo 안 `Update`(Unreliable)가 닿아 ghost가 부활하는 것을 막기 위해, node는 entity id별 hub 수신 최대 tick을 기록해 그 이하 `Update`를 버린다(자체 시뮬레이션 tick과는 비교하지 않는다).

클라이언트 쪽 관심 범위 필터링은 [0031](0031-clients-get-game-state-in-their-interest-range-and-hub-picks-the-receivers.md)에서 이어진다.

## Considered Options

- 권한 node가 이웃 node로 직접 송신: 모든 node가 구역 배치·피어 주소·배치 전환 시점을 동기화해야 한다.
- 진입 메시지 별도 정의: `Update`가 전체 상태이므로 메시지 종류만 늘어난다.
- node가 미수신 타임아웃으로 ghost 삭제: 멈춰 있는 entity와 이탈한 entity를 구분하기 어렵다.
- halo 폭을 node 설정에도 중복 배치: hub와 값이 어긋나면 ghost 불일치가 생긴다(hub 설정 1곳에 두고 `Welcome`으로 전달).

## Consequences

- 게임 계층의 반경 조회([0013](0013-game-step-per-entity-writes-only-itself.md))는 halo 폭보다 좁아야 경계 너머 이웃을 놓치지 않는다.
- `Despawn`은 모든 node에 전파한다. node별 entity 수는 halo ghost를 포함하고, 구역별 entity 수는 제외한다.
