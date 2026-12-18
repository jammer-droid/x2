# 클라이언트도 gw를 거쳐 hub 시계에 맞춘다

Status: active

클라이언트가 tick 번호를 붙인 입력을 보내려면([0018](0018-input-carries-its-tick-and-overlaps-recent-ticks.md)) 현재 hub tick 번호를 알아야 한다. 클라이언트도 node와 같은 시계 모듈(`src/clock.rs`, [0006](0006-hub-clock-tick-sync.md))로 `TimeSync`/`TimeSyncReply`를 교환한다. gw는 다른 클라이언트 메시지와 동일하게 `FromClient`/`ToClient`로 감싸 중계만 하므로([0012](0012-client-spawn-hub-owns-id-and-client.md)) 수정이 없다.

시각 측정은 Unity 메인 스레드의 frame 지연이 섞이지 않도록 Rust 플러그인 스레드에서 응답 수신 즉시 수행한다.

## Considered Options

- Unity 메인 스레드에서 추정: frame 간격만큼 수신 시각이 밀린다.
- 받은 `Update.tick`에서 역산하는 별도 클라이언트 추정기: 시계 추정 로직이 두 벌로 갈린다.

## Consequences

- 클라이언트는 접속 후 첫 시계 동기화를 마쳐야 로직 tick을 시작한다.
- 재동기화마다 RTT는 갱신해 앞서는 입력 tick 수를 계산하고, offset은 문턱을 넘을 때만 바꿔 측정 잡음을 걸러낸다.
