# node는 구역과 halo의 entity만 들고, 받을 node는 hub가 고른다

hub가 받은 `Update`를 보낸 node를 뺀 모든 node에 넘기면, node마다 월드 전체를 들고 entity 수 × node 수만큼 받는다. NPC와 몬스터가 늘면 이것이 node와 hub의 일을 키운다. 그래서 node는 맡은 구역의 entity와 halo의 ghost만 든다(halo와 ghost의 뜻은 `GLOSSARY.md`).

권한 node는 지금처럼 `Update`를 hub에만 보낸다. hub가 직전 위치와 새 위치를 구역 배치에 대어 받을 node를 고른다. 받을 node는 구역+halo가 그 위치를 담는 구역의 소유 node와, 그 구역으로 join 중인 node다. 소유 변경이 정해진 구역은 from_tick 전까지 옛 소유 node도 받는다.

| 순간 | hub가 node에 넘기는 것 | 채널 |
| -- | -- | -- |
| 구역이나 halo 안에 있다 | `Update` | Unreliable |
| 구역+halo를 벗어난다 | 벗어나는 `Update` 하나 | Ordered |
| 구역을 넘는다 | `Update` | Ordered |

- 진입 메시지는 두지 않는다. `Update`가 전체 상태여서 halo에 든 뒤 처음 닿는 `Update`가 ghost를 만들고, 잃으면 다음 tick의 것이 메운다.
- 이탈은 벗어나는 `Update`를 직전 위치만 담던 node에 Ordered로 넘겨 알린다. 받은 node는 위치가 자기 구역+halo 밖이면 그 entity를 지운다. 알리지 않으면 ghost가 마지막 위치에 남는다.
- hub와 node 사이의 UDP는 순서를 바꿀 수 있어, 벗어나는 `Update`(tick k+1) 뒤에 halo 안의 옛 `Update`(tick k)가 닿을 수 있다. 그것이 ghost를 다시 만들면 hub는 그 node에 그 entity의 `Update`를 더 보내지 않아 `Despawn`까지 남는다. 그래서 node는 entity id마다 hub가 보낸 `Update`(`Welcome` 스냅샷의 것 포함) 가운데 가장 큰 tick을 적어 두고, 그 tick 이하의 `Update`를 버린다. 그 `Update`가 ghost를 만들었든 지웠든, `Welcome` 전에 받아 `Welcome`이 지웠든 적어 둔다. 더 큰 tick의 `Update`는 적어 둔 것을 올리고 평소처럼 반영한다. `Despawn`이 오면 지운다. hub는 entity마다 tick이 커지는 `Update`만 넘기므로, 버리는 것은 순서가 바뀌어 늦게 닿은 것뿐이다. 든 상태의 tick과는 견주지 않는다. 그것은 이 node가 움직인 tick일 수 있어(넘겨받는 tick에 옛 권한 node의 마지막 `Update`보다 먼저 움직인 새 node), 견주면 진짜 권한 node의 `Update`를 모두 버려 이탈도 놓치고 그 entity를 계속 움직인다.
- join 중인 node는 from_tick 전에도 생길 구역+halo의 `Update`를 받는다. 교체, 분할, 병합의 새 node가 옛 node의 마지막 상태에서 이어 움직인다(0010, 0020).
- halo의 폭은 hub 설정 `halo`이고, 빠지면 16이다. node는 `Welcome`으로 받아 값이 hub 한 곳에만 있다. `Welcome`의 스냅샷도 구역+halo의 entity를 싣는다.

## Considered Options

- 권한 node가 받을 node를 골라 직접 보내기: node마다 구역 배치와 다른 node의 주소를 알아야 하고, 구역 배치가 바뀌는 순간을 node들이 함께 맞춰야 한다. hub는 이미 구역 배치를 들고 모든 `Update`를 받는다.
- 진입을 따로 알리기: `Update`가 전체 상태라 처음 닿는 것이 곧 진입이다. 메시지가 하나 늘 뿐이다.
- node가 오래 받지 못한 ghost를 스스로 지우기: 멈춰 선 entity는 `Update`가 와도 같은 자리라, 받지 못한 시간으로는 떠난 것과 멈춘 것을 가르지 못한다.
- halo의 폭을 node 설정에도 두기: 두 값이 어긋나면 hub가 넘긴 ghost를 node가 지우거나, hub가 넘기지 않는 곳을 node가 halo로 안다.

## Consequences

- 게임이 이웃을 읽는 반경(0013의 월드 뷰)은 halo의 폭보다 좁게 잡는다.
- `Despawn`은 지금처럼 모든 node에 보낸다. hub가 `Update`를 받아들이는 검사, gw로 가는 `EntityState`, 입력 전달은 바뀌지 않는다.
- hub가 받을 node를 고르는 일은 `Zones::receivers`(`src/bin/hub/zones.rs`)가, 구역+halo를 읽는 뜻은 hub와 node가 함께 쓰는 `world::reaches`가 맡는다. node별 entity 수(`node_entities`)는 halo의 ghost를 포함하고, 구역별 entity 수(`zone_entities`)는 제외한다.
