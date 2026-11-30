# x2

## Language

**entity table**:
hub가 보관하는 entity 상태의 모음. entity마다 최신 상태와 권한을 가진 node를 담는다.
_Avoid_: 표, 상태 표, entity 목록, world state

**sim tick**:
node가 시뮬레이션을 한 걸음 진행하는 주기. 그 끝에 바뀐 상태를 보낸다.
_Avoid_: game tick, frame

**net tick**:
net이 재전송, heartbeat, timeout을 처리하는 주기. sim tick과 따로 돈다.
_Avoid_: 송신 tick
