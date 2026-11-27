# net 계층 이관 계획

작성: 2026-11-26. rnet의 TCP/UDP 코드를 x2의 `net` 모듈로 옮기고, 그 위에서 hub가 도는 데까지. 결정 배경은 [ADR 0001](../adr/0001-udp-only-game-links.md), [ADR 0002](../adr/0002-net-common-interface.md).

## 진행 방법

- 상세 계획은 다음 한두 단계만 잡는다. 나머지는 앞 단계를 해 본 뒤에 구체화한다.
- 한 단계는 실행해서 확인할 수 있는 상태로 끝난다.
- rnet 코드는 그 단계에서 실행되는 것만 옮긴다.

## 모양

N3이 끝났을 때의 모양이다. 괄호는 그 파일이 생기거나 바뀌는 단계다.

```text
proto/
  chat.proto           examples가 주고받는 메시지                (N3-6)
build.rs               proto를 Rust 타입으로 만든다              (N3-6)
src/
  lib.rs               pub mod error; log; net; proto; util;
  error.rs             Error, Result                             (N3-1)
  log.rs               init                                      (N3-1)
  util.rs              seq_gt                                    (N3-1)
  proto.rs             prost가 만든 타입                         (N3-6)
  net.rs               PeerId, Channel, Event, DisconnectReason, PeerSender, MAX_MESSAGE_LEN
  net/tcp.rs           serve, FrameReader, FrameWriter
  net/tcp/frame.rs     길이 접두 코덱
  net/udp.rs           serve, connect, run
  net/udp/peer.rs      Peer, PeerTable                           (N3-3)
  net/udp/packet.rs    wire 코덱: PacketHeader, Packet, Control, Msg  (N3-3)
  net/udp/ack.rs       RecvAckState, SendAckState, RttEstimator       (N3-3, N3-5)
  net/udp/channel.rs   채널마다 송신 큐와 수신 상태              (N3-5)
examples/
  chat.rs              확인용 브로드캐스트 서버 + main
  chat_client.rs       chat에 UDP로 붙는 stdin 클라이언트
  loss_check.rs        손실 주입 프록시를 사이에 두고 세 채널을 검사하는 하네스 (N3-4)
```

`net/udp/reliable.rs`는 N3-3에서 줄어들고 N3-5에서 없어진다.

계층은 위에서 아래로 앱 → proto → net 공통 인터페이스 → 전송(`net::udp`, `net::tcp`) → tokio 소켓이다. `net::udp` 안은 연결(`udp.rs`, `peer.rs`) → 채널(`channel.rs`) → 패킷 신뢰성(`ack.rs`) → wire 코덱(`packet.rs`) 순이다. `error`, `log`, `util`은 모든 계층이 쓴다. 위 계층만 아래 계층을 부른다.

## 단계

| 단계 | 만드는 것 | 확인 방법 |
|---|---|---|
| N1 | 공통 인터페이스(`net.rs`), `net::tcp` 이관, `net::udp`에 지금 모양의 `serve`와 `PeerTable`만 이관, TCP와 UDP를 함께 받아 브로드캐스트하는 확인용 서버 | 아래 |
| N2 | UDP 신뢰 계층을 `udp::serve`에 연결 | 아래 |
| N3 | 구조 재정리: 공통 계층(에러 규격, 로깅, 유틸), 역할별 파일 분할, 송신 채널 분리, 메시지 protobuf | 아래 |

N3 다음에 올 것은 분할·재조립(대용량 채널)과, 연결 제어를 신뢰 계층 위로 옮기는 것(제어 채널)이다. N3이 끝난 뒤 단계로 잡는다. 연결 제어의 이전 방향 메모(ENet 방식)는 `03e2557`의 이 문서 N4에 있다.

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
- 먼저 말을 거는 쪽(connect)이 필요하다. 지금 `udp::serve`는 받은 쪽만 peer로 만든다. 확인용 클라이언트가 같은 계층을 써야 해서 이 단계에 넣는다. connect/accept를 주고받은 주소만 peer로 받고, 연결마다 conn_id를 새로 정한다. 같은 주소에서 새 conn_id로 connect가 오면 이전 연결을 끊고 수신 상태를 새로 만든다. 그러지 않으면 한쪽만 상태를 잃었을 때 ReliableOrdered가 오지 않을 msg_id를 기다리며 멈춘다.
- connect와 짝으로 disconnect 알림 패킷을 둔다. 지금 UDP의 `Disconnected`는 로컬 이벤트일 뿐이라 상대는 자기 timeout으로만 끊김을 안다(TCP는 소켓을 닫으면 FIN이 간다). shutdown 때 남은 peer에 한 번 보내고 기다리지 않는다. 유실되면 상대는 timeout으로 끊는다. 받은 쪽은 conn_id가 맞으면 timeout을 기다리지 않고 `Disconnected`를 낸다. 알림은 앱이 아니라 `udp::serve` 안에서 보낸다. 앱이 `Disconnected`를 받을 때는 peer가 이미 테이블에서 빠져 송신이 버려진다.
- 확인: ReliableOrdered는 송신 수와 수신 수가 같고 순서가 유지되는지, ReliableUnordered는 송신 수와 수신 수가 같고 중복이 없는지 본다. `cargo run --example loss_check`가 세 종류를 1000개씩 보내 이를 검사한다. 손실 아래 검증은 미룬다. dummynet은 sudo와 pf 규칙 교체가 필요해서, 송신 경로에 rnet `LossySender` 같은 손실 주입(lossy sender)을 붙인 뒤 같은 하네스로 확인한다.

N3

N2까지의 코드는 rnet의 파일 구성을 그대로 따른다. 기능을 더하기 전에 역할별로 나눈다. 작은 단계 여섯으로 나누고, 단계마다 `cargo test`와 examples가 도는 상태로 끝낸다. N3-1부터 N3-3까지는 상세히 적고, 나머지는 방향과 확인 방법만 적어 그 단계에 들어갈 때 구체화한다.

| 단계 | 만드는 것 | 확인 방법 |
|---|---|---|
| N3-1 | 공통 계층 `error`, `log`, `util`을 새 파일로 만든다. `net`은 건드리지 않는다 | 기존 72개와 새 테스트 통과 |
| N3-2 | 공통 계층을 지금 코드에 반영한다 | 아래 |
| N3-3 | 역할별 파일 분할. 동작은 바꾸지 않는다 | 테스트 수와 결과가 N3-2와 같다 |
| N3-4 | 손실 주입, N2에서 미룬 손실 검증 | `loss_check`가 손실 아래에서 통과 |
| N3-5 | 송신 채널 분리 | N3-4의 `loss_check`가 그대로 통과 |
| N3-6 | 메시지에 protobuf 도입 | `chat`과 `chat_client`가 protobuf 메시지로 대화 |

순서를 이렇게 둔 이유

- 공통 계층을 먼저 만들고(N3-1) 지금 코드에 반영한다(N3-2). 그러면 파일 분할과 채널 분리에서 옮기고 새로 쓰는 코드가 처음부터 공통 `Error`와 `tracing`을 쓴다. 순서를 뒤집으면 나눠 놓은 파일을 에러와 로그 때문에 한 번씩 더 고친다.
- 만드는 것과 반영하는 것을 나눈다. N3-1은 새 파일만 더해서 기존 동작이 바뀔 수 없고, N3-2의 변경은 기존 파일을 공통 계층에 맞추는 것만 남는다.
- N3-4를 N3-5 앞에 둔다. N3-5는 송신기를 다시 짜는 일이라, 손실 아래 검증이 먼저 있어야 재전송이 깨진 것을 알 수 있다.

N3-1 공통 계층 만들기

- 새 파일 셋과 `lib.rs`의 `pub mod`, `Cargo.toml`의 의존성(`tracing`, `tracing-subscriber`)만 바뀐다. `net` 아래 파일과 examples는 고치지 않는다. 이 단계가 끝나도 `net`은 아직 공통 계층을 쓰지 않는다.
- `error.rs`: crate 전체가 쓰는 타입 하나를 둔다.

  ```rust
  pub enum Error {
      Io(io::Error),            // 소켓이 낸 실패
      Malformed(&'static str),  // 상대가 보낸 바이트가 형식에 맞지 않는다
      TooLarge,                 // MAX_MESSAGE_LEN, MAX_FRAME_LEN 초과
      Closed,                   // 받을 쪽이 사라졌다
      Timeout,                  // 기한 안에 응답이 없다
  }
  pub type Result<T> = std::result::Result<T, Error>;
  ```

  `From<io::Error>`, `Display`, `std::error::Error`를 직접 구현한다. variant가 다섯이라 `thiserror`는 넣지 않는다.
- 입출력 규칙
  - 공개 함수는 `x2::error::Result<T>`를 돌려준다. `io::Result`를 공개 시그니처에 쓰지 않는다.
  - 연결 하나가 끊기는 것은 에러가 아니다. 이벤트로 알린다(N3-2의 `DisconnectReason`). `Err`는 그 호출 전체가 더 돌 수 없을 때만 쓴다.
  - 한 곳에서만 쓰는 에러 타입을 새로 만들지 않는다. 필요하면 `Error`에 variant를 더한다.
- `log.rs`: `init()`이 출력 형식과 수준을 정한다(`tracing-subscriber`). 라이브러리 코드는 `tracing` 매크로만 쓰고 `init`을 부르지 않는다. examples와 이후의 bin이 `main` 처음에 부른다.
- 로그 규칙
  - 수준: `error`는 serve가 끝나는 실패, `warn`은 peer 하나에 생긴 실패(형식이 틀린 패킷, 송신 실패), `info`는 연결·끊김·shutdown, `debug`는 재전송 같은 패킷 단위 사건.
  - peer 주소는 메시지 문자열에 넣지 않고 `peer` 필드로 싣는다.
- `util.rs`: `seq_gt`를 `reliable.rs`에서 테스트와 함께 복사한다. 원본은 N3-2에서 지운다.
- 확인: `cargo test`가 기존 72개와 `util`의 `seq_gt` 테스트를 통과한다. `error`는 테스트하지 않는다. 변환과 `Display`만 다시 확인하는 테스트라 잡을 버그가 없고, N3-2에서 기존 테스트가 `Malformed`, `TooLarge`, `Timeout`을 확인한다. `log::init`은 아직 부르는 곳이 없어 N3-2에서 확인한다.

N3-2 공통 계층 반영

- util, error, log 순으로 반영하고 커밋도 그 순서로 나눈다.
- util: `reliable.rs`의 `seq_gt`와 그 테스트를 지우고 `crate::util::seq_gt`를 쓴다.
- error
  - 지금 실패를 알리는 모양이 넷이다. `SendError`(`net.rs`), 단위 구조체 `MaxRetriesExceeded`(`reliable.rs`), 형식이 틀린 패킷의 `io::Error(InvalidData)`, connect 실패의 `io::Error(TimedOut)`. 그리고 `Event::Disconnected`는 왜 끊겼는지 싣지 않는다.
  - `net.rs`에 `DisconnectReason`을 두고 `Event::Disconnected { peer, reason }`으로 싣는다.

    | reason | 언제 |
    |---|---|
    | `Remote` | UDP disconnect 패킷, TCP EOF |
    | `Timeout` | UDP `last_seen` timeout, TCP idle timeout |
    | `RetriesExceeded` | 신뢰 메시지의 재시도 한도 초과 |
    | `Replaced` | 같은 주소에서 새 conn_id로 connect가 왔다 |
    | `Shutdown` | 이쪽이 shutdown으로 끝낸다 |
    | `Error` | TCP 읽기 실패, 형식이 틀린 frame |

  - `SendError`를 없애고 `PeerSender::send`가 `Result<()>`를 돌려준다(`TooLarge`, `Closed`).
  - `MaxRetriesExceeded`를 없앤다. `poll_packets`와 `Peer::poll`은 `Result<Vec<Bytes>, DisconnectReason>`을 돌려주고, `run`은 그 reason을 그대로 `Disconnected`에 싣는다.
  - `reliable.rs`와 `frame.rs`의 decode는 `Error::Malformed`를 돌려준다. `frame::encode`와 `encode_packet`의 크기 초과는 `Error::TooLarge`. `read_frame`이 frame 중간에 EOF를 만나면 `Error::Malformed`다. 끝나지 않은 frame은 형식 오류로 본다.
  - 공개 함수인 `FrameReader::read_frame`, `FrameWriter::write_frame`도 `Result`를 돌려준다.
  - `udp::connect`가 accept를 받지 못하면 `Error::Timeout`.
  - `tcp::serve`, `udp::serve`, `udp::connect`, examples의 `main`은 `Result<()>`를 돌려준다. `chat`의 `left` 출력에 reason을 찍는다.
- log
  - `src`의 `println!`/`eprintln!` 9곳(tcp 7, udp 2)을 `tracing` 매크로로 바꾼다. TCP는 접속 task를 `peer` 필드가 붙은 span으로 감싼다.
  - examples의 `main`이 `log::init()`을 부른다. examples에서 로그인 것(`joined`, `left`, `send failed`)은 `tracing`으로 바꾼다. `chat_client`가 받은 채팅을 찍는 것과 `loss_check`의 결과는 프로그램 출력이라 `println!`으로 둔다.
  - 해 보고 정한 것: 연결·끊김 로그는 `Event`를 받은 앱이 남긴다. reason이 `Disconnected`에 실려 앱이 한 번에 찍을 수 있어서, TCP의 idle·shutdown 출력은 tracing으로 바꾸지 않고 지웠다. 재전송 `debug`는 `ReliableSender`가 peer 주소를 몰라 `peer` 필드 없이 남는다. 패킷 계층이 peer마다 하나가 되는 N3-5에서 붙인다.
- 확인
  - `cargo test` 통과. reason마다 테스트가 하나씩 있다.
  - `chat` + `chat_client`에서 stdin 종료는 `Remote`, 서버 SIGINT는 클라이언트 쪽 `Remote`와 서버 쪽 `Shutdown`, 클라이언트를 강제 종료하면 `Timeout`이 찍힌다(그 클라이언트로 보내던 신뢰 메시지가 있으면 `RetriesExceeded`가 먼저 날 수 있다).
  - 연결·끊김 로그가 같은 형식으로 나오고, 수준을 `debug`로 올리면 재전송이 보인다.
  - `src`에 `println!`, `eprintln!`, `io::Result`, `SendError`, `MaxRetriesExceeded`가 남지 않는다.

N3-3 파일 분할

- 옮기기만 한다. 타입, 함수, 테스트의 내용은 그대로 두고 `use`와 `pub(super)` 같은 공개 범위만 맞춘다.
- `net/udp/packet.rs`: `reliable.rs`의 wire 코덱. 포맷 주석, 패킷 type 상수와 길이 상수, `PacketHeader`, `Control`, `Packet`, `Msg`, `encode_delivery`, `decode_delivery`.
- `net/udp/ack.rs`: `RecvAck`, `RecvAckState`, `RttEstimator`.
- `net/udp/reliable.rs`: `ReliableConfig`, `ReliableSender`, `MsgDeduplicator`, `OrderedRecvBuffer`가 남는다. `ReliableSender`가 패킷 번호와 메시지 큐를 함께 쥐고 있어 여기서는 쪼개지 않는다. N3-5에서 나눈다.
- `net/udp/peer.rs`: `udp.rs`의 `RELIABLE`, `Peer`, `PeerTable`. `udp.rs`에는 `send_packets`, `serve`, `connect`, `run`이 남는다.
- 테스트는 대상 코드를 따라간다. `reliable.rs`의 테스트는 코덱·ack·송신기·수신 버퍼별로, `udp.rs`의 `PeerTable` 테스트는 `peer.rs`로 옮긴다. 소켓을 여는 테스트는 `udp.rs`에 남는다.
- 확인: `cargo test`의 테스트 수와 결과가 N3-2 끝과 같다. `chat` + `chat_client`, `loss_check`가 전과 같이 돈다.

N3-4 손실 주입

- 손실은 net 안이 아니라 `loss_check` 안의 UDP 중계 프록시에서 넣는다. 클라이언트는 서버 대신 프록시에 connect하고, 프록시는 받은 datagram을 반대쪽으로 넘기면서 버리거나, 복제하거나, 늦춘다. dummynet이 하던 일을 프로세스 안에서 한다.
- 이렇게 하는 이유
  - 손실 주입은 확인용 도구라 `serve`와 `connect`의 인터페이스를 거기에 맞춰 바꾸지 않는다. net 코드는 그대로이고, 손실 아래에서 확인하는 코드가 제품 코드와 같다.
  - connect·accept·disconnect 같은 제어 패킷도 손실을 겪는다. connect 송신은 `send_packets`를 거치지 않아서 `send_packets`에 붙이면 빠진다.
  - `rand`는 examples만 쓰므로 dev-dependency다. `LossySender`도 프록시만 쓰므로 `loss_check.rs`에 둔다. `cargo test`에서 손실이 필요해지면 그때 `src`의 `#[cfg(test)]`로 옮긴다.
- 프록시는 소켓 하나로 양방향을 중계한다. 보낸 주소가 서버면 마지막으로 본 클라이언트 주소로, 아니면 서버로 넘긴다. 클라이언트는 하나만 다룬다.
- 손실 설정은 rnet `u6-ordered` 값을 쓴다. drop 0.3, dup 0.15, 지연 10–80ms, seed는 방향마다 42와 99.
- 작은 단계
  1. 이 계획을 고친다.
  2. 손실 없이 넘기기만 하는 프록시를 `loss_check`에 넣고 connect를 프록시로 돌린다. 확인: 세 종류 1000/1000. 배선만 본다.
  3. rnet `LossyConfig`, `LossySender`를 `loss_check.rs`로 옮기고 프록시 송신에 쓴다. `rand`를 dev-dependency로 더한다.
  4. 진행 기록을 쓴다.
- 확인: 손실 아래에서 ReliableOrdered는 1000/1000에 순서 유지, ReliableUnordered는 1000/1000에 중복 없음. Unreliable은 받은 수만 보고한다. dup 때문에 같은 메시지가 두 번 올라올 수 있고 Unreliable은 중복을 거르지 않으므로, 받은 수가 1000을 넘을 수 있다.

N3-5 채널 분리

- 지금 `ReliableSender`가 두 계층의 일을 한다. 패킷 번호(`next_seq`), 보낸 패킷 추적(`sent_packets`), RTT는 패킷의 일이다. 메시지 큐(`pending_msgs`, `pending_order`, `unreliable`)와 msg_id 카운터는 메시지 종류마다의 일이다. 수신 상태(`ordered`, `dedup`)는 또 `Peer`에 따로 있다.
- 그래서 `Delivery`로 갈리는 곳이 네 군데다. `reliable.rs`의 `enqueue`, `flush_batch`, `poll_packets`와 `peer.rs`의 `Peer::receive`. 분리 뒤에는 `channel.rs` 안에만 남는다.
- 패킷 계층(`ack.rs`)은 peer마다 하나다. seq를 매기고, 어느 seq에 어느 채널의 어느 msg_id가 실렸는지 기억하고, ack가 오면 해당 채널에 알린다. 배칭도 여기서 한다.
- 채널(`channel.rs`)은 자기 송신 큐, msg_id 카운터, 재시도 횟수, 수신 상태(`RecvWindow` 또는 없음)를 갖는다. `Peer`는 채널을 종류별로 하나씩 갖는다.
- 공개 API는 `Delivery`를 `Channel { Ordered, Unordered, Unreliable }`로 바꾸고 `PeerSender::send(Channel, Bytes)`가 된다. 전달 방식은 채널의 속성이다. TCP는 `Channel`을 무시한다. ADR 0002를 고친다.
- wire는 메시지 헤더의 `delivery: u8` 자리를 `channel: u8`로 읽는다. 값 0·1·2는 그대로라 바이트는 바뀌지 않는다.
- 채널을 더할 때 고칠 곳이 `Channel` variant와 `channel.rs` 안으로 끝나야 한다. 분할·재조립은 대용량 채널, 연결 제어는 제어 채널로 이 뒤에 들어온다.
- 모양. 이름은 쓰면서 바꿀 수 있다.

  ```rust
  // channel.rs: 채널 하나의 송신 큐와 수신 상태
  struct ChannelState {
      channel: Channel,                   // Msg에 싣는 값
      resend: bool,                       // true: ack가 올 때까지 기억했다가 다시 보낸다. false: 한 번 내놓고 잊는다(Unreliable)
      next_id: u16,
      pending: HashMap<u16, PendingMsg>,  // payload, last_sent_at, retries
      order: VecDeque<u16>,
      recv: Option<RecvWindow>,           // Unreliable은 None
  }
  fn enqueue(&mut self, payload: Bytes)
  // 아직 보내지 않은 메시지와, 보낸 지 rto가 지나도록 ack가 없는 메시지를 out에 넣는다.
  fn take_sendable(&mut self, now: Instant, rto: Duration, max_retries: u32, out: &mut Vec<Msg>) -> Result<(), DisconnectReason>
  fn on_ack(&mut self, msg_id: u16)
  fn is_pending(&self, msg_id: u16) -> bool
  fn receive(&mut self, msg_id: u16, payload: Bytes) -> Vec<Bytes>

  // 신뢰 채널의 수신 창. next 앞은 모두 받았고, ahead는 next를 건너뛰고 먼저 온 것이다.
  struct RecvWindow {
      next: u16,
      ahead: HashMap<u16, Bytes>,
      hold: bool,  // true: 빈 번호가 채워질 때까지 붙잡는다(Ordered). false: 온 대로 올린다(Unordered)
  }

  // ack.rs: 패킷 계층. peer마다 하나. 받은 패킷을 기억하는 RecvAckState와 짝이다.
  struct SendAckState {
      next_seq: u16,
      sent_packets: HashMap<u16, SentPacket>,  // seq → 보낸 시각, 실린 (Channel, msg_id)들
      rtt: RttEstimator,
  }
  fn rto(&self) -> Duration
  fn send(&mut self, msgs: Vec<Msg>, now: Instant, ack: u16, ack_bits: u32) -> Vec<Bytes>  // 배칭, seq 부여, 기록
  fn on_ack(&mut self, ack: u16, ack_bits: u32, now: Instant) -> Vec<(Channel, u16)>       // ack된 패킷에 실렸던 메시지
  fn forget(&mut self, is_pending: impl Fn((Channel, u16)) -> bool)                        // 더 볼 일 없는 패킷 기록 정리

  // peer.rs
  struct Peer { addr, conn_id, last_seen, recv_ack: RecvAckState, send_ack: SendAckState, channels: [ChannelState; channel::COUNT] }
  ```

- `run`은 `peer.sender`와 `peer.recv_ack`를 직접 부르지 않고 `Peer`의 메서드 셋(`send`, `receive`, `poll`)만 부른다.
  - `send`: 해당 채널의 `enqueue`.
  - `receive`: `recv_ack.on_recv`, 패킷 계층의 `on_ack`이 돌려준 `(Channel, msg_id)`마다 그 채널의 `on_ack`, 메시지마다 그 채널의 `receive`.
  - `poll`: 패킷 계층의 rto로 채널마다 `take_sendable`을 부르고, 모인 메시지를 패킷 계층이 패킷으로 만든다. 그 뒤 `forget`으로 패킷 기록을 정리한다. 보낼 것이 없고 need_ack이면 ack만 든 패킷을 만든다.
- 정한 것
  - 채널은 구조체 하나다. 송신은 세 채널이 같은 코드를 쓰고, Unreliable은 내놓은 메시지를 기억하지 않는 것만 다르다. trait이나 채널별 타입은 송신 방식이 다른 채널(대용량)이 들어올 때 본다.
  - 수신 상태는 `RecvWindow` 하나로 합친다. `MsgDeduplicator`와 `OrderedRecvBuffer`는 둘 다 빠짐없이 받은 번호와 그 뒤로 먼저 온 것의 기록이고, 먼저 온 메시지를 바로 올리느냐 붙잡느냐만 다르다. 채널이 무엇을 하는지는 타입 이름이 아니라 `ChannelState::new`가 채널마다 고르는 값에서 읽힌다.
  - 채널 개수와 목록은 `channel.rs`가 갖는다(`COUNT`, `new_all`). `Peer`는 `channel as usize`로 찾는다. 등록 테이블 같은 장치는 앱이 고를 수 없는 채널(제어)이 들어와 공개 `Channel`과 `Peer` 안의 목록이 갈릴 때 본다.
  - 재시도 한도를 넘으면 지금처럼 `RetriesExceeded`로 연결을 끊는다. 채널이 판정하고 `Peer::poll`이 올린다. 동작이 같아야 `loss_check` 결과를 N3-4와 비교할 수 있다. timeout에만 맡길지는 N3 뒤에 본다.
  - 보낸 시각과 재시도 횟수는 채널이 메시지를 내놓을 때 기록한다. 패킷 계층은 패킷을 만든 뒤 채널을 다시 부르지 않는다.
  - 연결 제어는 옮기지 않는다. connect·accept·disconnect는 지금의 제어 패킷 그대로다.
  - 보낸 패킷 기록은 전과 같은 규칙으로 지운다. 실린 메시지 중 ack를 기다리는 것이 없으면 지운다. 패킷 계층은 채널의 대기열을 모르므로 `Peer::poll`이 `forget`에 채널의 `is_pending`을 넘긴다.
  - 패킷 계층은 채널을 가리지 않는다. Unreliable 메시지도 기록하고, `on_ack`은 ack된 패킷에 실렸던 메시지를 전부 돌려준다. 재전송으로 패킷 둘에 실린 메시지는 두 번 나오고 채널의 `on_ack`이 두 번째를 무시한다.
  - 한 패킷 안의 메시지는 채널 순서대로 실린다(Ordered, Unordered, Unreliable). 전에는 Ordered와 Unordered가 넣은 순서대로 섞였다. Unreliable도 msg_id를 세고, 받는 쪽은 그 값을 보지 않는다.
  - 패킷 계층의 이름은 `SendAckState`다. 보낸 패킷을 기억해 상대의 ack를 해석하므로, 받은 패킷을 기억해 ack를 만드는 `RecvAckState`와 짝이 된다.
  - `ReliableConfig`를 없앤다. RTO 셋은 `SendAckState::new`의 인자, 재시도 한도는 `take_sendable`의 인자이고, 값은 둘을 잇는 `peer.rs`에 상수로 둔다.
  - 재전송 `debug`의 `peer` 필드는 `Peer::poll`의 span(`udp{peer=…}`)으로 붙인다. span이 `peer` 모듈에 있어 `RUST_LOG=x2::net::udp=debug`로 켜야 보인다.
- 작은 단계. 단계마다 `cargo test`와 손실 아래 `loss_check`가 통과하는 상태로 끝낸다.
  1. 이 계획을 고친다.
  2. 이름을 바꾼다. `Delivery`를 `Channel { Ordered, Unordered, Unreliable }`로, wire 주석의 `delivery`를 `channel`로. ADR 0002를 고친다. 동작은 바꾸지 않는다.
  3. `channel.rs`를 만들고 수신 상태를 옮긴다. `Peer`가 채널 셋을 갖고, `Peer::receive`의 `match`가 채널의 `receive`로 들어간다. `OrderedRecvBuffer`, `MsgDeduplicator`와 그 테스트가 `channel.rs`로 간다. 옮기기만 하고 내용은 바꾸지 않는다. 송신은 `ReliableSender` 그대로다.
  4. `OrderedRecvBuffer`와 `MsgDeduplicator`를 `RecvWindow` 하나로 합친다. 테스트 8개는 같은 것을 확인하고 필드 이름만 `next`, `ahead`로 바뀐다. Unordered 창은 먼저 온 메시지를 바로 올리므로 `ahead`에 payload 대신 빈 `Bytes`를 둔다.
  5. 송신 큐, msg_id 카운터, 재시도를 채널로 옮긴다. `ReliableSender`에는 seq, 보낸 패킷 추적, rtt, 배칭만 남는다. 송신 테스트는 채널의 것과 패킷 계층의 것으로 나뉜다.
  6. 남은 `ReliableSender`를 `SendAckState`로 이름을 바꿔 `ack.rs`로 옮기고 `reliable.rs`를 지운다. `run`이 `Peer`의 메서드만 부르게 한다. 재전송 `debug`에 `peer` 필드를 붙인다(N3-2에서 미룬 것).
  7. 진행 기록을 쓴다.
- 확인: `cargo test` 통과. N3-4의 손실 아래 `loss_check`가 세 채널에서 그대로 통과(Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩). `Channel`로 갈리는 `match`가 `channel.rs`와 wire 코덱(`packet.rs`)에만 남는다.

N3-6 메시지 protobuf

- protobuf는 메시지 payload에만 쓴다. 패킷 헤더(9B), 메시지 헤더(5B), 제어 패킷(5B), TCP 길이 접두(4B)는 직접 만든 코덱을 유지한다. protobuf는 필드 값에 따라 길이가 달라져, 헤더에 쓰면 `MAX_MESSAGE_LEN`과 배칭 계산이 고정값으로 떨어지지 않는다.
- `net`은 지금처럼 `Bytes`만 나른다. proto 계층이 그 위에서 `Bytes`와 메시지 타입을 오간다. decode 실패는 `Error::Malformed`.
- 지금 protobuf로 바꿀 메시지는 examples의 채팅뿐이다. `proto/chat.proto`에 보낸 이와 본문을 담은 메시지를 두고, `chat`이 붙이던 `"{peer:?}: "` 접두어를 필드로 옮긴다. gw·hub·node 메시지는 hub 작업에서, connect/accept/disconnect는 제어 채널로 옮길 때 더한다.
- `prost`를 쓴다. `prost-build`는 `protoc`가 필요한데 이 머신에는 없다. `protoc`를 설치할지, 순수 Rust 컴파일러(`protox`)를 쓸지, 생성된 코드를 커밋할지는 이 단계에서 정한다.
- 확인: `chat` + `chat_client` 두 개가 protobuf 메시지로 대화한다. encode한 크기가 `MAX_MESSAGE_LEN`을 넘으면 전처럼 `TooLarge`가 난다. 형식이 틀린 payload는 버리고 `warn` 로그를 남긴다.

## 진행 기록

| 단계 | 상태 | 코드 | 확인한 것 |
|---|---|---|---|
| N1 | 완료 | `94188ed`, `bb8f34e`, `724d6db` | `cargo test` 27개 통과(`MAX_MESSAGE_LEN` 경계 포함). `cargo run --example chat`에 `t4-client`와 `nc -u`로 붙어 TCP↔UDP 메시지 전달, 끊을 때 `left` 확인. SIGINT 한 번에 두 serve가 종료되고 UDP peer도 `left`, TCP 클라이언트는 FIN(EOF) 수신. 접두어가 붙어 1188B를 넘는 브로드캐스트는 `TooLarge`로 로그. |
| N2 | 완료 (손실 검증 미룸) | `1707bda`, `3eb57fa`, `2a8d45d`, `f05e0cb` | `cargo test` 72개 통과(패킷 코덱, ack, 재전송, 재시도 한도, 순서·중복 처리, connect/accept/disconnect, conn_id 재연결). `chat` + `chat_client` 두 개로 UDP 메시지 전달, stdin 종료 시 disconnect로 즉시 `left`, 서버 SIGINT 시 클라이언트 즉시 `disconnected`, 서버 없을 때 10초 뒤 `TimedOut`. `loss_check` 손실 없이 세 종류 1000/1000. 손실 아래 검증은 lossy sender 뒤로 미룸. |
| N3-1 | 완료 | `3e7324e` | `cargo test` 73개 통과(기존 72개 + `util`의 `seq_gt`). `net`과 examples는 바뀌지 않음. 경고 없음. |
| N3-2 | 완료 | `4c31eab`, `824fb7a`, `66b4da2` | `cargo test` 73개 통과(util 테스트 이동으로 72, TCP `Error` reason 테스트 추가로 73. UDP 테스트가 `Remote`·`Timeout`·`Replaced`·`Shutdown`·`RetriesExceeded`를 확인). `chat` + `chat_client` 두 개 + TCP `nc`: stdin 종료 `left reason=Remote`, 강제 종료한 클라이언트로 보내던 메시지가 있을 때 `RetriesExceeded`(그 전 `RUST_LOG=debug`에서 `retransmit` 20줄), 메시지가 없을 때 10초 뒤 `Timeout`, `nc`로 보낸 텍스트는 `read failed error=malformed: frame too large` 다음 `left reason=Error`, SIGINT에 서버 쪽 `Shutdown`과 클라이언트 쪽 `Remote`. `loss_check` 손실 없이 세 종류 1000/1000. `src`에 `println!`·`eprintln!`·`io::Result`·`SendError`·`MaxRetriesExceeded` 없음. stdin을 열어 둔 `chat_client`는 `disconnected`를 찍은 뒤에도 프로세스가 끝나지 않았다. tokio stdin의 blocking 읽기가 런타임 종료를 붙잡는 것으로 보이며, 이 단계에서 고치지 않았다. |
| N3-3 | 완료 | `f088966` | `cargo test` 73개 통과, 테스트 이름 73개가 N3-2 끝과 같다(packet 9, ack 10, reliable 15, peer 5, udp 14). 경고 없음. 테스트 helper `msg`, `decode_packet`은 packet과 reliable 테스트에 하나씩 복사했다. `chat` + `chat_client` 두 개로 메시지 전달, stdin 종료 `Remote`, SIGINT에 서버 `Shutdown`·클라이언트 `Remote`. `loss_check` 손실 없이 세 종류 1000/1000. |
| N3-4 | 완료 | `ca93ebd`, `5823289`, `ccd756b` | 손실 없는 프록시로 세 종류 1000/1000(배선 확인). 손실 아래(drop 0.3, dup 0.15, 10–80ms, seed 42/99) `loss_check` 다섯 번: ReliableOrdered 1000/1000 순서 유지, ReliableUnordered 1000/1000 한 번씩, Unreliable 중복 제외 698–719/1000에 전체 800–821, 5.2–5.3초. `RUST_LOG=…reliable=debug`로 본 한 번에 재전송 1743줄, 메시지당 최대 재시도 8(한도 20). net 코드는 바뀌지 않음. 보내기 task가 `tx`를 쥐려던 `pending`은 `run`이 채널과 연결을 유지하므로 지웠다. `cargo test` 73개 통과. |
| N3-5 | 완료 | `6c9d6af`, `f965dda`, `cbfb353` | `cargo test` 74개 통과, 경고 없음. 이름 변경과 수신 이동·합치기에서는 73개의 이름이 그대로였고(경로와 `delivery`가 든 이름 둘만 바뀜), 송신 테스트 7개는 채널 4개와 패킷 계층 4개로 나뉘어 74가 됐다. 재전송 패킷의 새 seq·최신 ack와, 한도 초과 때 seq를 쓰지 않는 것은 두 계층에 걸쳐 단위 테스트로 남기지 않았다. 손실 아래 `loss_check`를 단계마다 돌려 Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 692–730/1000, 5.1–5.3초. `RUST_LOG=x2::net::udp=debug`로 본 한 번에 재전송 1755줄(N3-4는 1743줄), 줄마다 `udp{peer=…}`와 `channel`이 붙는다. `Channel`에 variant를 하나 더하면 컴파일 에러가 전에는 `packet.rs`, `peer.rs`, `reliable.rs` 세 곳(에러가 나지 않는 분기 둘은 따로)이었고 지금은 `packet.rs`와 `channel.rs` 두 곳이다. `chat` + `chat_client` 두 개로 메시지 전달, stdin 종료 `left reason=Remote`, SIGINT에 서버 종료. 3~6단계는 한 커밋이다. 단계별 중간 상태를 따로 커밋하지 않고 이어서 작업했다. |
| N3-6 | 대기 | | |
