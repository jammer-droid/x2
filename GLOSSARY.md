# x2

## Language

**entity table**:
hub가 보관하는 entity 상태의 모음. entity마다 최신 상태와 권한을 가진 node를 담는다.
_Avoid_: 표, 상태 표, entity 목록, world state

**sim tick**:
node가 시뮬레이션을 한 걸음 진행하는 주기. 그 끝에 바뀐 상태를 보낸다.
_Avoid_: game tick, frame

**tick 번호**:
sim tick에 붙는 번호. hub 시각 ÷ sim tick 길이로 세어, node들이 같은 순간을 같은 번호로 부른다.
_Avoid_: frame 번호, sequence

**net tick**:
net이 재전송, heartbeat, timeout을 처리하는 주기. sim tick과 따로 돈다.
_Avoid_: 송신 tick
