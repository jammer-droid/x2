# 클라이언트도 gw를 거쳐 hub 시계에 맞춘다

클라이언트가 tick 번호를 붙인 입력을 보내려면(0018) 지금 hub tick 번호를 알아야 한다. 그래서 클라이언트도 node의 방식(0006)으로 hub 시계에 맞춘다. 클라이언트는 `TimeSync`를 gw에 보내고, gw는 지금처럼 `FromClient`로 감싸 넘기고, hub는 받는 즉시 그 클라이언트에 `ToClient`로 `TimeSyncReply`를 보낸다. gw는 바뀌지 않는다(0012). node와 Unity 플러그인은 `src/clock.rs`를 함께 써서 1초마다 재동기화 묶음을 보내고 마지막 송신 뒤 200ms에 마감한다. `TimeSync`의 시각은 node 말고 클라이언트도 보내므로 `sender_time`이다.

추정은 플러그인(Rust)의 스레드에서 한다. 플러그인은 `TimeSyncReply`를 받는 즉시 시각을 찍고 Unity로 넘기지 않는다. Unity는 `x2_clock`으로 지금 hub tick 번호, 그 tick 안에서 지난 비율, RTT를 읽고, 첫 동기화를 마치기 전에는 `X2_NOT_SYNCED`를 받는다.

## Considered Options

- Unity 메인 스레드에서 추정: 답을 frame마다 꺼내므로 시각이 frame 간격만큼 늦게 찍힌다.
- 클라이언트만의 추정(받은 `Update.tick`에서 거꾸로 세기): 시계 추정 두 가지를 따로 관리한다.

## Consequences

- 클라이언트는 접속한 뒤 첫 동기화(묶음 하나, 약 0.3초)를 마쳐야 로직 tick을 돈다.
- 클라이언트의 RTT는 hub까지의 것이고 앞서는 tick 수 ⌈(RTT/2 + sim tick) ÷ sim tick⌉를 정한다. 그래서 재동기화마다 RTT는 새로 적고, offset은 2ms 문턱을 넘을 때만 바꾼다.
- 0006의 값은 `src/bin/node.rs` 대신 `src/clock.rs`의 상수에 있다.
