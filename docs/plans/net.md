# net 계층 이관 계획

작성: 2026-11-26. rnet의 TCP/UDP 코드를 x2의 `net` 모듈로 옮기고, 그 위에서 hub가 도는 데까지. 결정 배경은 [ADR 0001](../adr/0001-udp-only-game-links.md), [ADR 0002](../adr/0002-net-common-interface.md).

## 진행 방법

- 상세 계획은 다음 한두 단계만 잡는다. 나머지는 앞 단계를 해 본 뒤에 구체화한다.
- 한 단계는 실행해서 확인할 수 있는 상태로 끝난다.
- rnet 코드는 그 단계에서 실행되는 것만 옮긴다.

## 모양

```text
src/
  lib.rs               pub mod net;
  net.rs               PeerId, Delivery, Event, PeerSender, MAX_MESSAGE_LEN
  net/tcp.rs           serve, FrameReader, FrameWriter        (rnet tcp.rs)
  net/tcp/frame.rs     길이 접두 코덱                         (rnet frame.rs)
  net/udp.rs           serve, Peer, PeerTable                 (rnet udp.rs)
  net/udp/reliable.rs  PacketHeader, ack, ReliableSender ...  (N2에서 rnet udp.rs)
examples/
  chat.rs              확인용 브로드캐스트 서버 + main        (rnet t5-chat)
```

## 단계

| 단계 | 만드는 것 | 확인 방법 |
|---|---|---|
| N1 | 공통 인터페이스(`net.rs`), `net::tcp` 이관, `net::udp`에 지금 모양의 `serve`와 `PeerTable`만 이관, TCP와 UDP를 함께 받아 브로드캐스트하는 확인용 서버 | 아래 |
| N2 | UDP 신뢰 계층을 `udp::serve`에 연결 | 아래 |
| N3 | 분할·재조립 | N2 뒤에 정한다 |

N1

- `net.rs`: `PeerId { Tcp(SocketAddr), Udp(SocketAddr) }`, `Delivery { ReliableOrdered, ReliableUnordered, Unreliable }`, `Event`, `PeerSender`. `PeerSender::send(Delivery, Bytes)`는 `MAX_MESSAGE_LEN`을 넘으면 채널에 넣지 않고 에러를 돌려준다. 값은 UDP 한 메시지(1188B)다.
- `net::tcp`: rnet `tcp.rs`, `frame.rs` 그대로. `Event`에 `PeerId::Tcp`를 쓰고, `Delivery`는 무시한다.
- `net::udp`: rnet `udp::serve`와 `PeerTable`만. 받은 datagram을 그대로 `Message`로 넘긴다. shutdown 때 남은 peer마다 `Disconnected`를 보낸다(rnet에는 없던 것, ADR 0002).
- `examples/chat.rs`: rnet `t5-chat`의 hub. `tcp::serve`와 `udp::serve`가 같은 `events` 채널로 보낸다. README의 hub가 아니라 net을 확인하는 서버라 `examples`에 둔다. 진짜 hub는 hub 작업에서 `src/bin/hub.rs`로 만든다.
- 확인: `cargo run --example chat`으로 띄우고 rnet `t4-client`(TCP)와 `nc -u`(UDP)로 붙는다. 한쪽에서 보낸 메시지가 다른 쪽에 보이고, 끊으면 `left`가 찍힌다. `MAX_MESSAGE_LEN` 경계는 단위 테스트로 본다.

N2

- `Peer`가 `RecvAckState`, `ReliableSender`, `OrderedRecvBuffer`, `MsgDeduplicator`를 갖는다. rnet `u6-ordered`의 송신 루프와 수신 루프를 peer 하나 안에서 양방향으로 합친다.
- 패킷 안 메시지마다 `Delivery` 종류를 표시한다. 지금 포맷은 모든 메시지가 신뢰 메시지라고 가정한다. 수신 쪽은 종류에 따라 `OrderedRecvBuffer`(ReliableOrdered), `MsgDeduplicator`(ReliableUnordered)로 보내거나 바로 올린다(Unreliable).
- msg_id는 ReliableOrdered와 ReliableUnordered가 따로 센다. `OrderedRecvBuffer`와 `MsgDeduplicator`는 msg_id가 빈틈없이 이어진다고 가정해서, 한 카운터를 나눠 쓰면 다른 종류가 가져간 번호를 기다리며 멈춘다. 지금은 `ReliableSender`가 `next_msg_id` 하나를 소유한다.
- Unreliable 패킷도 ack를 받도록 같은 `seq` 공간에서 번호를 받는다. 지금은 `ReliableSender`가 `seq`를 소유한다.
- tick마다 `poll_packets`로 재전송하고, 보낼 것이 없으면 `build_ack_only`를 보내 heartbeat를 겸한다. `MaxRetriesExceeded`는 `Disconnected`로 바꾼다.
- 먼저 말을 거는 쪽(connect)이 필요하다. 지금 `udp::serve`는 받은 쪽만 peer로 만든다. 확인용 클라이언트가 같은 계층을 써야 해서 이 단계에 넣는다.
- connect와 짝으로 disconnect 알림 패킷을 둔다. 지금 UDP의 `Disconnected`는 로컬 이벤트일 뿐이라 상대는 자기 timeout으로만 끊김을 안다(TCP는 소켓을 닫으면 FIN이 간다). shutdown 때 남은 peer에 보내고, 받은 쪽은 timeout을 기다리지 않고 `Disconnected`를 낸다. 손실 대비 재전송 횟수와 종료 대기 시간을 정한다. 알림은 앱이 아니라 `udp::serve` 안에서 보낸다. 앱이 `Disconnected`를 받을 때는 peer가 이미 테이블에서 빠져 송신이 버려진다.
- 확인: macOS dummynet(`dnctl`/`pfctl`)으로 손실을 주고, ReliableOrdered는 송신 수와 수신 수가 같고 순서가 유지되는지, ReliableUnordered는 송신 수와 수신 수가 같고 중복이 없는지 본다.

## 진행 기록

| 단계 | 상태 | 코드 | 확인한 것 |
|---|---|---|---|
| N1 | 완료 | `94188ed`, `bb8f34e`, `724d6db` | `cargo test` 27개 통과(`MAX_MESSAGE_LEN` 경계 포함). `cargo run --example chat`에 `t4-client`와 `nc -u`로 붙어 TCP↔UDP 메시지 전달, 끊을 때 `left` 확인. SIGINT 한 번에 두 serve가 종료되고 UDP peer도 `left`, TCP 클라이언트는 FIN(EOF) 수신. 접두어가 붙어 1188B를 넘는 브로드캐스트는 `TooLarge`로 로그. |
| N2 | 대기 | | |
| N3 | 대기 | | |
