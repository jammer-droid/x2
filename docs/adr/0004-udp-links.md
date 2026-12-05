# UDP는 Data, Large, Fragment를 각자의 Link로 보낸다

`net::udp`는 연결 하나 안에서 패킷을 세 파이프라인(Link)으로 나눠 보낸다. `DataLink`는 seq/ack 위에서 Ordered, Unordered, Unreliable 메시지를 묶어 보내고, `LargeLink`는 큰 신뢰 메시지를 슬라이스와 SLICE_ACK으로, `FragmentLink`는 한 패킷을 넘는 비신뢰 메시지를 조각으로 보낸다. 슬라이스와 조각은 거의 꽉 찬 패킷이라, Data 메시지로 실으면 조각마다 seq를 하나씩 쓰고 32칸 `ack_bits` 창이 몇 tick 만에 지나간다. 창 밖으로 밀린 패킷에 함께 실린 Ordered 메시지는 받았어도 ack되지 않아 다시 나간다. 연결(소켓, token, timeout, crc32)은 세 Link가 같이 쓴다.

## Considered Options

- Large와 Fragment를 Data 메시지 채널로 싣기: 위의 문제. 1MiB Large 하나가 약 900패킷이다.
- Link 사이의 공통 trait: 받는 것(헤더와 메시지, 슬라이스와 ack, 조각), poll 주기(Data tick, Large tick, Data tick에 얹힘), 실패(`RetriesExceeded`, 없음)가 서로 달라 줄일 코드가 없다. 받는 쪽 분기는 `serve`의 `match packet`이 이미 한다.
- 앱 API를 Link마다 나누기(`send_large`): UDP의 파이프라인 구조가 앱으로 샌다. TCP에는 그 구분이 없다([0002](0002-net-common-interface.md)).

## Consequences

- 앱은 `Channel` 하나로 전달 방식을 고르고, `Peer::send`가 어느 Link로 갈지 정한다. Data 코덱은 자기 채널만 담은 `MsgChannel`을 쓴다. 이름은 `Channel`이 앱이 고르는 전달 방식, Link가 파이프라인, `MsgChannel`이 Data 메시지의 채널, `Chan`이 채널 하나의 상태다.
- Large는 Data tick과 따로 도는 `LARGE_TICK`에서 tick 예산(`SLICE_BUDGET`, `BURST_CAP`)만큼 보낸다. Large를 보내는 동안의 Ordered 지연이 보내지 않을 때와 같아서(`large_latency_check`), 송신 속도 제한(바이트 누적기)을 따로 두지 않는다.
- Large RTO는 `LargeLink`가 SLICE_ACK으로 직접 잰다. Data RTO는 슬라이스의 왕복을 보지 못한다.
- Data 메시지만으로도 받는 쪽이 헤더를 한 번 보내기 전에 33개 넘게 받으면 같은 창 문제가 생긴다. 그래서 받는 쪽은 마지막으로 헤더를 보낸 뒤 `latest`가 16칸 전진하면 받는 경로에서 ack만 담은 패킷을 보낸다. 16칸이면 받은 패킷이 창 밖으로 밀리기 전에 헤더 두 개에 실려, ack 패킷 하나를 잃어도 다음 것이 덮는다. 유실이 섞이면 받은 개수보다 `latest`가 멀리 가므로 seq 거리로 세고, 16칸 넘게 건너뛰는 seq는 기록하기 전에 지금 상태를 먼저 보낸다. ack 창은 채널을 가리지 않고 패킷을 세므로 Unreliable만 든 패킷도 센다. flush나 tick이 헤더를 보내면 셈을 0으로 돌린다.
