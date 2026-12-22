# 자체 UDP 링크

`x2`의 게임 경로(클라이언트↔`gw`, `gw`↔`hub`, `hub`↔`node`)가 사용하는 자체 UDP 전송 계층의 설계 의도와 동작 흐름을 정리한 문서다.

세부 스펙은 [reference.md](reference.md)에서, 관련 테스트 기록은 [벤치마크·트러블슈팅](../../benchmarks/README.md)에서 확인할 수 있다.

## 1. UDP를 사용하는 이유

TCP를 사용하면 패킷의 재전송, 중복 제거, 혼잡 제어 등을 커널에서 제공하기 때문에 애플리케이션에서는 네트워크 통신의 세부 내용을 신경쓰지 않아도 된다. 대신 바이트 스트림의 경계를 구분하기 위한 프레이밍 작업과 HOL(head-of-line) 블로킹은 피할 수 없다.

게임과 같이 매 tick마다 갱신되는 최신 상태가 이전 상태를 덮어도 되는 유형의 애플리케이션에서는 TCP의 안락함이 UX 관점에서 불필요하다고 볼 수 있다. 그래서 `x2`에서는 UDP/TCP를 모두 지원하되, 게임 경로에서는 자체 UDP 링크를 사용한다.

- 필요한 신뢰·순서·분할 계층은 직접 구현한다([ADR 0001](../../adr/0001-udp-only-game-links.md)).
- 컨트롤러의 구역 변경 요청 등 비게임 경로에서만 TCP를 사용한다.
- 애플리케이션(`gw`·`hub`·`node`)은 공통 인터페이스(`Event`, `PeerSender`, `PeerId`, `Channel`)를 사용한다([ADR 0002](../../adr/0002-net-common-interface.md)).

## 2. virtual connection을 위한 4단계 handshake와 패킷 검증

```mermaid
sequenceDiagram
    participant C as 클라이언트
    participant S as 서버 (gw / hub)

    C->>S: Request (client_salt, 1024 B)
    Note over S: server_salt = hash(secret, epoch, addr, client_salt) 생성
    S-->>C: Challenge (client_salt, server_salt, 21 B)
    C->>S: Response (client_salt, server_salt, 1024 B)
    Note over S: epoch 검증 · max_peers 확인 후 Peer 생성
    S-->>C: Accept (token = client_salt ^ server_salt, 13 B)
```

- **무상태 검증**
    - 서버는 `secret`과 `(epoch, addr, client_salt)`를 해싱해 `server_salt`를 만들어 `Challenge`로 클라이언트에게 전달하고, `Response`에서 받은 `client_salt`를 이용해 다시 `server_salt`를 계산한다. 이 값을 `Response`의 `server_salt`와 비교해 무상태로 virtual connection 검증을 수행한다.
    - 현재·직전 `epoch`(5초 단위 구간)로 클라이언트의 virtual connection 요청이 유효 구간에 포함되는지 검증한다.
- **증폭 방지**: `Request`와 `Response`는 1,024 B 고정 패딩을 강제해 서버 응답(`Challenge` 21 B, `Accept` 13 B)보다 항상 크게 만든다.
- **프로토콜·세션 검증**: 모든 datagram은 앞 4 B에 `PROTOCOL_ID`를 포함한 CRC32를 싣는다. 연결 후 패킷은 `token`(`client_salt ^ server_salt`)이 일치할 때만 처리하고 생존 시각(`last_seen`)을 갱신한다.
- **상한 제어**: `gw`에 연결되는 클라이언트 상한값 `max_peers`를 초과하면 `Response`를 버린다.

```text
# virtual connection 이전(Request/Challenge/Response)
[crc32: 4 B][type: 1 B][salt... (padding)]

# virtual connection 이후(Accept/이후 통신)
[crc32: 4 B][type: 1 B][token: 8 B][...]
```

`Request`·`Challenge`·`Response`는 연결 전이라 `token` 없이 `salt`만 싣고, `Accept`부터 이후 모든 패킷(`Data`·`Slice`·`SliceAck`·`Fragment`·`Disconnect`)은 `type` 바로 뒤에 `token`(8 B)을 붙인다.

## 3. 3링크-5채널

애플리케이션은 5개의 `Channel`을 사용해 메시지를 보내고, `net::udp` 레이어에서는 이를 3개의 독립 파이프라인(링크)로 나누어 처리한다.

| 링크 | 담당 `Channel` | 전달 보장 | 최대 크기 | 전송·재전송 방식 |
| --- | --- | --- | --- | --- |
| `DataLink` | `Ordered`, `Unordered`, `Unreliable` | 신뢰+순서 / 신뢰+중복 제거 / 비신뢰 | 1,174 B | 한 datagram(최대 1,200 B)에 여러 메시지를 묶어 전송, 32비트 `ack_bits` 윈도우·지수 백오프 재전송 |
| `LargeLink` | `Large` | 신뢰+순서 | 1 MiB | 10 ms 별도 tick으로 슬라이스 예산만큼 분할 전송, `SliceAck` 비트필드·독립 RTT/RTO |
| `FragmentLink` | `Fragment` | 비신뢰 (1조각 손실 시 폐기) | 4 KiB | 최대 4조각 분할, 수신 측은 최신 `group` 하나만 조립 |

```text
# 모든 패킷 공통 부분
[crc32: 4 B][type: 1 B][token: 8 B]

# DataLink
[공통][seq: 2 B][ack: 2 B][ack_bits: 4 B][메시지 묶음...]

# LargeLink
[공통][chunk_id: 2 B][slice_id: 2 B][num_slices: 2 B][slice]
# LargeLink SliceAck
[공통][chunk_id: 2 B][received 비트필드]

# FragmentLink
[공통][group: 2 B][index: 1 B][count: 1 B][data]
```

`DataLink`와 `LargeLink`·`FragmentLink`가 같은 `seq`를 공유하면 대용량 슬라이스나 조각이 32비트 `ack_bits` 윈도우를 빠르게 밀어내 불필요한 재전송을 유발한다. 이를 방지하기 위해 링크를 분리했다.

`DataLink` 안에서도 마지막으로 ACK를 보낸 뒤 최신 수신 `seq`가 윈도우의 절반 이상 전진해 있다면 ACK 전용 패킷을 즉시 보내, 수신 기록이 윈도우 밖으로 밀려나기 전에 다시 송신측에 알린다.
