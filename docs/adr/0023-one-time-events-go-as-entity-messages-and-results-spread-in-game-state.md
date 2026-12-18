# 한 번뿐인 사건은 entity 메시지로 보내고, 그 결과는 게임 상태로 퍼뜨린다

Status: active

공격과 피해처럼 한 번 일어나고 손실 시 다음 상태로 메워지지 않는 사건은 Unreliable 상태 스트림(`Update`, 입력)으로 처리할 수 없다. 따라서 [0013](0013-game-step-per-entity-writes-only-itself.md)의 읽기 전용 상호작용을 보완해, 받는 entity id와 게임 정의 payload(`bytes`)를 싣는 Unordered `entity 메시지`를 둔다. hub는 내용을 풀지 않고([0009](0009-world-layer-and-game-layer.md)) 대상 entity의 `hub tick + 1` 권한 node로 넘기며(조금 앞선 node가 이양 tick에 되돌린 메시지는 hub의 `이양 tick−1`에 닿아 현재 tick 권한 node로 보내면 종료 중인 옛 node로 유실된다, [0006](0006-hub-clock-tick-sync.md)), 사건의 결과(HP·경험치·죽음)는 게임 상태에 반영돼 기존 `Update`/`EntityState`로 퍼진다.

- 클라이언트도 같은 채널로 공격 등을 보내되, hub가 자기가 spawn한 entity 대상만 허용하고 클라이언트 출처 표시를 강제 덮어쓴다(자해·경험치 조작 방지).
- 권한 node가 아니거나 이미 처리한 tick에 닿은 메시지는 버리지 않고 hub로 되돌려 최신 권한 node로 재전달한다(despawn된 대상은 hub가 폐기).
- 공격 적중 판정은 공격자의 권한 node가 월드 뷰에서 수행해 대상에게 피해 메시지를 보내고, 피격자의 권한 node만 자기 게임 상태를 수정한다.

## Considered Options

- 피격자가 월드 뷰로 공격 상태를 읽기: 경계 너머 Unreliable `Update` 하나만 잃어도 공격이 사라진다.
- 공격을 방향 입력에 싣기: 한 번 누름이 정확히 한 번의 공격이 되지 않는다.
- 사건 결과도 신뢰 채널로 별도 전파: 최신 tick보다 늦은 신뢰 패킷은 hub가 버리므로, 매 tick 전체 상태인 `Update`로 퍼뜨리는 편이 단순하다.
- 비권한 node가 받은 메시지를 버리기: 입력과 달리 1회성 사건은 다음 tick 메시지가 메우지 못한다.

## Consequences

- 적중 판정은 ghost 전파만큼 약 1 tick 늦은 위치 기준이며, 권한 node가 비정상 종료하면 그 node로 가던 메시지는 유실된다.
- Unordered 채널이므로 게임 로직은 메시지 도착 순서에 의존하지 않는다.
- [0013](0013-game-step-per-entity-writes-only-itself.md)의 "받는 쪽이 상대 상태를 읽기" 규칙은 지속 효과에만 남는다.
