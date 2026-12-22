# 자체 UDP 링크

`x2`의 게임 경로(클라이언트↔`gw`, `gw`↔`hub`, `hub`↔`node`)가 쓰는 자체 UDP 전송 계층의 설계 의도와 동작 흐름을 정리한 문서다. 와이어 포맷·상수·불변식·지표·모듈 매핑은 [reference.md](reference.md)에, 실측 성능과 트러블슈팅 수치는 [벤치마크·트러블슈팅](../../benchmarks/README.md)에 둔다.

## 1. 게임 경로에 UDP를 쓰는 이유

실시간 게임 서버는 메시지 성격에 따라 신뢰성·순서 보장·크기 처리 방식을 다르게 골라야 한다. 이동 입력이나 상태 스냅샷은 손실돼도 다음 tick의 최신 패킷이 앞지르면 되지만, TCP는 앞선 패킷 하나가 재전송되는 동안 뒤 스트림 전체를 막는다(head-of-line blocking).

`x2`는 모든 게임 경로에 UDP를 쓰고 필요한 신뢰·순서·분할 계층을 직접 구현한다([ADR 0001](../../adr/0001-udp-only-game-links.md)). 컨트롤러의 구역 변경 요청 등 게임 경로 밖에서만 TCP를 쓰며, 앱(`gw`·`hub`·`node`)은 전송 구현을 가린 공통 인터페이스(`Event`, `PeerSender`, `PeerId`, `Channel`)만 본다([ADR 0002](../../adr/0002-net-common-interface.md)).

## 2. 무상태 4단계 Handshake와 패킷 검증

```mermaid
sequenceDiagram
    participant C as 클라이언트 / 발신 측
    participant S as 서버 (gw / hub)

    C->>S: Request (client_salt, 1024 B 고정 패딩)
    Note over S: server_salt = hash(secret, epoch, addr, client_salt)<br/>연결 상태 저장 안 함
    S-->>C: Challenge (client_salt, server_salt, 21 B)
    C->>S: Response (client_salt, server_salt, 1024 B 고정 패딩)
    Note over S: 현재·직전 epoch 재검증 · max_peers 확인 후 Peer 생성
    S-->>C: Accept (token = client_salt ^ server_salt, 13 B)
```

- **무상태 검증**: 서버는 `Request`와 `Response` 사이에 대기 테이블을 두지 않는다. 시작 시 만든 비밀값과 `(epoch, 송신 주소, client_salt)` 해시로 `server_salt`를 다시 계산해 위조 주소의 메모리 소모를 막는다([ADR 0005](../../adr/0005-stateless-handshake.md)).
- **증폭 방지**: `Request`와 `Response`는 1,024 B 고정 패딩을 강제해 서버 응답(`Challenge` 21 B, `Accept` 13 B)보다 항상 크게 만든다.
- **프로토콜·세션 검증**: 모든 datagram은 앞 4 B에 `PROTOCOL_ID`를 포함한 CRC32를 싣는다. 연결 후 패킷은 `token`(`client_salt ^ server_salt`)이 일치할 때만 처리하고 생존 시각(`last_seen`)을 갱신한다.
- **상한 제어**: 공개 노출되는 `gw`의 클라이언트 수신 경로는 `max_peers` 상한(1,024)을 두어 초과 `Response`를 버린다. 사설망 안의 `hub` 경로는 상한을 두지 않는다.

## 3. 5채널과 3개 독립 파이프라인

앱은 5개 `Channel`로 메시지를 보내고, `net::udp`는 연결 하나 안에서 이를 3개 독립 파이프라인으로 나눠 처리한다([ADR 0004](../../adr/0004-udp-links.md)). 세 파이프라인은 소켓·`token`·timeout·CRC32를 공유하되 시퀀스와 ACK 공간을 분리한다.

| 파이프라인 | 담당 `Channel` | 전달 보장 | 최대 크기 | 전송·재전송 방식 |
| --- | --- | --- | --- | --- |
| `DataLink` | `Ordered`, `Unordered`, `Unreliable` | 신뢰+순서 / 신뢰+중복 제거 / 비신뢰 | 1,174 B | 한 datagram(최대 1,200 B)에 묶음 전송, 32비트 `ack_bits` 창·지수 백오프 재전송 |
| `LargeLink` | `Large` | 신뢰+순서 | 1 MiB | 10 ms 별도 tick으로 슬라이스 예산만큼 분할 전송, `SliceAck` 비트필드·독립 RTT/RTO |
| `FragmentLink` | `Fragment` | 비신뢰 (1조각 손실 시 폐기) | 4 KiB | 최대 4조각 분할, 수신 측은 최신 `group` 하나만 조립 |

**파이프라인을 분리한 이유**: `Large` 슬라이스나 `Fragment` 조각은 datagram 하나를 가득 채워 `DataLink`의 `seq`를 빠르게 소진한다. 같은 `seq` 공간을 쓰면 일반 `Ordered`·`Unordered` 패킷이 32칸 `ack_bits` 창 밖으로 밀려 불필요한 재전송을 유발한다. `DataLink` 안에서도 수신 `latest`가 마지막 헤더 송신보다 창 절반(16칸) 이상 앞서면 즉시 ACK 전용 패킷을 보내 창 밀림을 막는다.

## 4. 송수신 경로 최적화

게임 루프의 hop당 지연과 시스템 호출 비용을 줄이기 위해 송수신 경로에 다음 기법을 적용한다.

- **배치 flush와 선택적 `flush`**: 앱은 이벤트 묶음(최대 1,024건)을 처리한 뒤 `flush()`를 한 번 호출해 대기 메시지를 하나의 datagram으로 묶어 즉시 보낸다. net tick(50 ms)은 재전송·heartbeat·timeout만 맡는다. 마지막 poll 이후 새 메시지가 없는 peer는 `flush` 시 poll을 건너뛴다.
- **엔벨로프 헤드 분리**: `Update`·`EntityState`·`FromClient`·`ToClient`·`ToClients`처럼 하위 바이트를 감싸는 메시지는 `encode_head`와 `send_with_head`로 헤드와 본문을 분리해 넘긴다. `DataLink`가 datagram 조립 시 둘을 바로 이어 써 재인코딩과 복사를 없앤다.
- **일괄 큐 전달(`send_many`)**: `gw`는 `hub`에서 받은 묶음을 클라이언트별 `Arc<[(Channel, Bytes)]>` 하나로 모아 소켓 task에 한 번에 넘겨 채널 경합과 송신 큐 적체를 줄인다.
- **OS 일괄 I/O와 4 MiB 수신 버퍼**: Linux에서는 `recvmmsg`·`sendmmsg`(배치 64)로 다수 peer의 datagram을 한 시스템 호출로 처리한다(비-Linux는 단건 호출). 소켓 생성 시 수신 버퍼를 4 MiB로 키워 burst 수신 드롭을 막는다.

## 관련 문서

- [reference.md](reference.md): 와이어 포맷·상수·불변식·Prometheus 지표·모듈 매핑
- [ADR 0001](../../adr/0001-udp-only-game-links.md): 게임 경로 UDP 전용 채택
- [ADR 0002](../../adr/0002-net-common-interface.md): `net` 공통 인터페이스와 전송별 구현 분리
- [ADR 0004](../../adr/0004-udp-links.md): `DataLink`·`LargeLink`·`FragmentLink` 3파이프라인 분리
- [ADR 0005](../../adr/0005-stateless-handshake.md): 무상태 4단계 handshake
- [벤치마크·트러블슈팅](../../benchmarks/README.md): 송수신 경로 최적화·수신 버퍼·외부 인터넷 UDP 실측 수치
