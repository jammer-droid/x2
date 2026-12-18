# UDP는 Data, Large, Fragment를 각자의 Link로 보낸다

Status: active

`net::udp`는 연결 하나 안에서 `DataLink`(Ordered·Unordered·Unreliable 묶음), `LargeLink`(큰 신뢰 메시지 슬라이스), `FragmentLink`(한 패킷을 넘는 비신뢰 조각) 세 파이프라인으로 패킷을 나눠 보낸다. 슬라이스·조각은 패킷을 가득 채워 Data seq를 빠르게 소진하므로, 같은 seq 공간에 실으면 32칸 `ack_bits` 창 밖으로 밀린 Ordered 패킷이 불필요하게 재전송된다. 연결 상태(소켓·token·timeout·crc32)는 세 Link가 공유한다.

## Considered Options

- Large와 Fragment를 Data 채널에 싣기: 큰 메시지 하나가 `ack_bits` 창을 지나가 일반 신뢰 메시지의 재전송을 유발한다.
- Link 간 공통 trait: 입출력 형태, poll 주기, 실패 조건이 서로 달라 줄어드는 코드가 없다.
- 앱 API를 Link별로 분리: UDP 내부 파이프라인 구조가 앱으로 샌다([0002](0002-net-common-interface.md)).

## Consequences

- `LargeLink`는 별도 주기와 슬라이스 예산으로 전송하고 자체 SLICE_ACK으로 RTO를 잰다.
- Data 채널에서도 수신 `latest`가 마지막 헤더 송신 대비 창 절반 이상 앞서면 즉시 ack 전용 패킷을 보내 창 밀림을 막는다.
