# step은 hub에 spawn과 자기 despawn을 요청한다

Status: active

실행 중 투사체·아이템처럼 게임 규칙으로 생기고 사라지는 entity를 다루기 위해([0021](0021-game-spawns-come-from-a-file-hub-reads-at-start.md) 확장), `Game::step`이 entity 메시지·spawn 요청·자기 despawn 여부를 `StepOutput` 하나로 반환한다. 권한 node는 spawn을 Ordered로 hub에 보내 id를 발급받고([0012](0012-client-spawn-hub-owns-id-and-client.md)), 자기 despawn 시에는 그 tick의 entity 메시지를 `Despawn` 요청에 함께 실어 Unordered로 보낸다.

hub는 entity table에 id가 남아 있을 때만 entity와 닉네임을 삭제하고 `Despawn`(Ordered)을 전파하며 동봉된 entity 메시지를 전달한다. 이양([0010](0010-zone-handoff-at-a-future-tick.md)) 경계에서 두 node가 같은 투사체·아이템을 중복 step해도 hub가 첫 despawn만 받아들이므로 효과는 정확히 한 번만 적용된다.

## Considered Options

- node별 id 범위 사전 분할: hub 경유 1~2 tick 지연은 줄지만 node 교체·분할과 함께 id 범위 관리를 따로 둬야 한다.

## Consequences

- `step`이 만든 entity는 요청 클라이언트가 없어 클라이언트·gw 종료로 despawn되지 않는다.
- node는 `Despawn`된 id를 기억해 늦은 `Update`나 `Welcome` 스냅샷이 entity를 되살리지 않게 막는다(id 미재사용으로 구간 압축 가능).
