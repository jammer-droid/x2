# node는 hub 시계에 tick 번호와 위상을 맞춘다

Status: amended by 0019

tick 번호는 `hub 시각 ÷ SIM_TICK`으로 정한다. node는 앱 계층 `TimeSync`/`TimeSyncReply`(Unreliable) 묶음을 교환해 RTT가 가장 작은 샘플로 offset을 추정하고, 그 위상에 맞춰 sim tick을 돌린다. 대기가 가장 작은 샘플이 편도 비대칭 오차 상한이 가장 작기 때문이다. hub는 도착 시각이 아니라 `Update.tick`으로 판정한다.

클라이언트까지 같은 시계 모듈(`src/clock.rs`)로 확장한 규칙은 [0019](0019-client-syncs-to-hub-clock-through-gw.md)를 따른다.

## Considered Options

- hub가 매 tick 신호를 보내 node를 구동: 네트워크 지터가 곧 tick 지터가 되고 손실 시 tick이 빠진다.
- OS 시계(NTP) 의존: 기준이 x2 밖에 있어 어긋남을 앱이 관측·통제할 수 없다.

## Consequences

- node는 첫 동기화를 마치기 전까지 시뮬레이션을 시작하지 않으며, 주기적 재동기화에서 offset 변화가 문턱을 넘을 때만 조정한다.
- tick 번호는 건너뛰거나 되돌아가지 않고, 밀린 tick은 연달아 돌아 따라잡는다.
- hub는 이미 저장된 tick 이하의 `Update`와 현재 tick보다 과도하게 앞선 `Update`를 버린다.
