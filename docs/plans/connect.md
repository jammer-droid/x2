# 연결 수립(핸드셰이크) 계획

작성: 2026-11-28. 지금의 connect → accept 2단계를 request → challenge → response → accept 4단계로 바꾸고, salt로 상대를 확인하고, 모든 패킷에 CRC32를 붙인다. 연결 수립을 직접 만든다는 결정은 [ADR 0001](../adr/0001-udp-only-game-links.md)에 있고, 절차는 kb의 `udp-virtual-connection`과 `crc32-implicit-protocol-id`를 따른다.

## 범위

- 넣는 것: 4단계 절차, salt(`client_salt`, `server_salt`)로 주소 소유 확인, 데이터 패킷의 세션 식별(token), CRC32와 암묵적 `protocol_id`.
- 뺀 것: 요청 패딩, 암호화(Connect Token, AEAD), disconnect 반복 전송, 슬롯 상한, challenge 만료. "이 뒤"에 적는다.

## 진행 방법

- 한 단계는 실행해서 확인할 수 있는 상태로 끝난다.
- 단계마다 그 단계가 고칠 실패를 테스트로 먼저 본다.
- 서버의 분기, 클라이언트의 상태, 검증 코드는 직접 쓴다. 코덱의 variant 추가와 테스트 helper 고치기는 새로 배울 것이 없어 위임할 수 있다.

## 지금

- 제어 패킷은 `[type: u8][conn_id: u32]` 5바이트이고 type은 1 connect, 2 accept, 3 disconnect다. seq와 ack가 없다.
- 클라이언트(`udp::connect`)는 accept를 받을 때까지 tick마다 connect를 보낸다. `timeout` 안에 못 받으면 `Error::Timeout`이다.
- 서버(`run`)는 connect 하나를 받으면 바로 `Peer`를 만들고 `Connected`를 올린 뒤 accept로 답한다. 같은 `conn_id`가 다시 오면 accept만 다시 보내고, 같은 주소에서 다른 `conn_id`가 오면 이전 연결을 `Replaced`로 끊는다.
- 데이터 패킷은 `conn_id`를 싣지 않고, 서버는 보낸 주소만으로 `Peer`를 찾는다.
- 걸리는 점
  - 응답을 받을 수 없는 주소에서 5바이트 하나만 와도 서버에 `Peer`가 생기고 앱이 `Connected`를 받는다.
  - 이전 연결의 늦은 데이터 패킷이 같은 주소의 새 연결에 들어간다.
  - 첫 바이트가 0~3이고 길이가 맞으면 무엇이든 우리 패킷으로 읽는다.

## 모양

끝났을 때의 wire다. 단계마다 여기까지 조금씩 간다.

```text
0 data        양쪽  [crc32: u32][type=0][token: u64][seq][ack][ack_bits]  메시지 반복
1 request     C→S  [crc32: u32][type=1][client_salt: u64]
2 challenge   S→C  [crc32: u32][type=2][client_salt: u64][server_salt: u64]
3 response    C→S  [crc32: u32][type=3][client_salt: u64][server_salt: u64]
4 accept      S→C  [crc32: u32][type=4][token: u64]
5 disconnect  양쪽  [crc32: u32][type=5][token: u64]
```

- `token`은 `client_salt ^ server_salt`다. 지금의 `conn_id`를 대신하고, `Peer`가 갖는다.
- `crc32`는 `protocol_id`(4바이트 상수)와 crc32 뒤의 나머지 바이트를 이어 계산한 값이다. `protocol_id`는 wire에 싣지 않는다.
- `server_salt`는 서버가 시작할 때 뽑은 비밀값으로 `(보낸 주소, client_salt)`를 해시한 값이다. 서버는 challenge와 response 사이에 아무것도 기억하지 않고, response가 오면 같은 계산을 다시 해서 비교한다. 그래서 response가 두 salt를 모두 싣는다(kb의 response는 XOR 값만 싣고 서버가 대기 테이블에서 찾는다).

`Control`은 종류마다 필드가 다른 enum이 된다. 이름과 모양은 쓰면서 바꿀 수 있다.

```rust
enum Control {
    Request { client_salt: u64 },
    Challenge { client_salt: u64, server_salt: u64 },
    Response { client_salt: u64, server_salt: u64 },
    Accept { token: u64 },
    Disconnect { token: u64 },
}
```

클라이언트. 지금 반복해서 보내는 패킷이 곧 상태다.

```rust
// udp::connect
let mut sending = Control::Request { client_salt };
loop {
    tokio::select! {
        _ = interval.tick() => { /* 기한 확인 뒤 sending을 보낸다 */ }
        res = socket.recv_from(&mut buf) => {
            // server에서 온 제어 패킷만 본다.
            match (sending, control) {
                // 내 client_salt가 실린 challenge면 response로 넘어간다.
                (Control::Request { .. }, Control::Challenge { .. }) => sending = Control::Response { .. },
                // 내 token이 실린 accept면 연결됐다.
                (Control::Response { .. }, Control::Accept { .. }) => break,
                _ => {} // 상태에 맞지 않는 패킷은 버린다
            }
        }
        _ = &mut shutdown => return Ok(()),
    }
}
```

서버(`serve`).

| 받은 패킷 | 하는 일 |
|---|---|
| request | `server_salt`를 계산해 challenge로 답한다. `Peer`를 만들지 않고 이벤트도 내지 않는다. 그 주소에 연결이 이미 있어도 같다 |
| response, `server_salt`가 계산과 다름 | 버린다 |
| response, 그 주소에 연결 없음 | `Peer`를 만들고 `Connected`를 올린 뒤 accept로 답한다 |
| response, 같은 token의 연결 있음 | accept만 다시 보낸다(accept 유실) |
| response, 다른 token의 연결 있음 | 이전 연결을 `Replaced`로 끊고 새로 만든 뒤 accept로 답한다 |
| disconnect | token이 그 주소의 연결과 같으면 끊는다 |
| data | token이 그 주소의 연결과 같을 때만 처리한다 |
| challenge, accept | 버린다 |

## 단계

| 단계 | 만드는 것 | 확인 방법 |
|---|---|---|
| C1 | 4단계 절차. 네 패킷이 지금의 `conn_id`를 그대로 싣는다 | `cargo test`, `chat` + `chat_client` |
| C2 | salt. response를 검증하고 `conn_id`를 token으로 바꾼다 | `cargo test` |
| C3 | 데이터 패킷에 token | `cargo test`, `chat` + `chat_client` |
| C4 | CRC32와 `protocol_id` | `cargo test` |
| C5 | 손실 아래 확인 | 손실 아래 `loss_check` |

순서를 이렇게 둔 이유

- C1은 절차만 넣는다. challenge가 싣는 값이 클라이언트가 이미 아는 `conn_id`뿐이라 아무것도 검증하지 않고, request 없이 response만 보내도 연결된다. C2가 이 실패를 테스트로 먼저 보고 고친다.
- C3과 C4는 모든 데이터 패킷의 바이트를 바꾼다. 핸드셰이크(C1, C2)가 끝난 뒤에 따로 둔다.
- C4는 다른 단계와 독립이다. 패킷 맨 앞에 붙고 다른 필드를 건드리지 않아서 마지막에 둔다.

C1 4단계 절차

- wire는 다섯 모두 지금과 같은 5바이트다. type만 1 request, 2 challenge, 3 response, 4 accept, 5 disconnect로 다시 매긴다. `Control`은 값 없는 enum 그대로 variant가 다섯이 된다.
- 작은 단계
  1. 실패를 본다. `udp.rs`에 테스트를 쓴다: connect 하나를 보내고 이벤트가 없는지 본다(`assert_no_event`). 지금은 `Connected`가 나와 실패한다.
  2. 코덱. `Control`에 `Challenge`, `Response`를 더하고 `Connect`를 `Request`로 바꾼다.
  3. 서버. request 분기를 새로 쓰고, 지금의 connect 분기를 response로 옮긴다.
  4. 클라이언트. `connect`의 루프에 상태를 넣는다.
  5. `run`을 `serve`와 `connect`로 나눈다. 동작은 바꾸지 않는다. 클라이언트는 표 없이 `Peer` 하나를 갖는다.
  6. 테스트를 맞춘다.
- 테스트
  - 1의 테스트는 request를 보내 challenge를 받고 이벤트가 없는 것을 본다. 연결이 있는 주소에서 다른 `conn_id`로 request만 보냈을 때 `Replaced`가 나오지 않는 것도 본다.
  - 새 테스트: 손으로 움직이는 서버 소켓이 첫 request와 첫 response를 버리고 두 번째에만 답한다. `connect`가 `Connected`를 내는지 본다. 답이 올 때까지 반복하는 것을 손실 주입 없이 확인한다.
  - helper `handshake`는 request → challenge 대기 → response → accept 대기가 된다. 이 helper를 쓰는 테스트는 그대로 통과해야 한다.
  - `serve_exits_when_events_receiver_dropped`는 response를 보내도록 고친다. request는 이벤트를 내지 않는다.
- 확인: `cargo test`가 기존 74개와 새 테스트 2개를 통과한다. `chat` + `chat_client` 두 개로 메시지 전달, stdin 종료에 `left reason=Remote`, 서버 SIGINT에 클라이언트 `Remote`, 서버 없이 띄우면 10초 뒤 `Timeout`.

C2 salt

- 작은 단계
  1. 실패를 본다. request를 보내지 않은 소켓이 response만 보내면 `Connected`가 나오지 않아야 한다는 테스트를 쓴다. C1 끝의 코드에서 실패한다.
  2. 코덱. `Control`이 "모양"의 필드를 갖고, 종류마다 길이가 달라진다. `Packet::Control(Control)`이 된다.
  3. 서버. `serve`가 시작할 때 비밀값을 하나 뽑는다. request에는 계산한 `server_salt`로 답하고, response는 다시 계산해 비교한다. `Peer`의 `conn_id: u32`가 `token: u64`가 된다.
  4. 클라이언트. `client_salt`를 뽑고, challenge에서 받은 `server_salt`로 response와 token을 만든다.
  5. 테스트를 맞춘다.
- 테스트
  - 틀린 `server_salt`의 response는 이벤트를 내지 않는다.
  - 소켓 A가 받은 challenge의 두 salt를 소켓 B가 response로 보내면 연결되지 않는다. 해시에 주소가 들어가서다.
  - 같은 request를 두 번 보내면 같은 challenge가 온다. 먼저 보낸 challenge가 늦게 도착해도 클라이언트의 response가 틀리지 않는다.
  - 코덱은 종류마다 왕복과 틀린 길이 거절을 본다.
- 확인: `cargo test` 통과. `src`에 `conn_id`가 남지 않는다.

C3 데이터 패킷에 token

- 패킷 헤더가 `[type][token: u64][seq][ack][ack_bits]`로 17바이트가 되고, `MAX_MESSAGE_LEN`이 1186에서 1178이 된다.
- 작은 단계
  1. 실패를 본다. 연결하고, 같은 주소에서 새로 연결한 뒤, 이전 연결의 Ordered `msg_id` 1을 보내고 새 연결의 `msg_id` 0과 1을 보낸다. 앱이 새 연결의 둘만 받아야 한다. 지금은 이전 연결의 payload가 `msg_id` 1 자리에 올라와 실패한다.
  2. 코덱과 `SendAckState`가 token을 싣는다.
  3. `serve`는 주소로 찾은 `Peer`의 token과 다른 데이터 패킷을 버린다. `connect`는 자기 token과 다른 데이터 패킷을 버린다. 버린 패킷으로는 `last_seen`을 갱신하지 않는다.
  4. 보내는 쪽도 같다. 지금은 `PeerSender`가 주소만 들고 있어서, 앱이 이전 연결의 `tx`로 보낸 메시지가 같은 주소의 새 연결로 나간다. 실패를 먼저 본다: 재연결 뒤 이전 `tx`로 보낸 메시지는 클라이언트에 오지 않고, 새 `tx`로 보낸 메시지가 `msg_id` 0으로 온다. `PeerSender`가 token을 들고, `serve`는 token이 `Peer`와 다른 메시지를 버린다. `connect`는 호출마다 채널을 새로 만들어 이전 `tx`가 `Closed`가 되므로 확인하지 않는다.
- 확인: `cargo test` 통과. `chat` + `chat_client`가 C1과 같이 돈다.

C4 CRC32와 `protocol_id`

- 모든 datagram의 맨 앞에 `crc32: u32`가 붙는다. `MAX_MESSAGE_LEN`이 1178에서 1174가 된다.
- CRC32는 `crc32fast`(IEEE)를 쓴다. 원리는 이 단계의 목표가 아니고, 직접 쓰면 표준 검사값 테스트만 늘어난다.
- 작은 단계
  1. 실패를 본다. `packet.rs`에 테스트를 쓴다: 인코딩한 패킷의 payload 비트 하나를 뒤집으면 `Malformed`. 지금은 다른 payload로 읽혀 통과한다.
  2. 코덱. 인코딩이 crc32를 붙이고, `Packet::decode`가 다른 것을 읽기 전에 crc32부터 본다. crc32는 `protocol_id`를 먼저 넣고 패킷을 이어 넣어 계산하며, `protocol_id`는 싣지 않는다. 다른 `protocol_id`로 만든 패킷이 `Malformed`인 테스트를 여기서 쓴다.
  3. 바이트를 직접 쓴 테스트를 맞춘다. 형식이 틀린 패킷을 보는 테스트는 crc32가 맞아야 그 검사까지 간다.
- 확인: `cargo test` 통과.

C5 손실 아래 확인

- `loss_check`의 프록시는 제어 패킷에도 손실을 넣는다(N3-4). 핸드셰이크 패킷이 둘에서 넷으로 늘었고 모든 패킷에 token과 crc32가 붙었으므로 손실 아래에서 다시 본다. 코드는 고치지 않는다.
- 확인: 손실 아래(drop 0.3, dup 0.15, 10–80ms) `loss_check`를 다섯 번 돌려 매번 연결되고, 세 채널이 N3-5와 같은 기준을 통과한다(Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩). 복제되거나 늦게 온 제어 패킷이 연결을 깨지 않는지도 여기서 본다.

## 정한 것

- 서버는 challenge를 기억하지 않고 해시로 되찾는다. 대기 테이블을 두면 위조 request마다 항목이 쌓여 정리가 따로 필요하다.
- 해시는 std의 `RandomState`를 쓴다. `serve`가 시작할 때 하나 만들어 끝날 때까지 쓴다. 암호화가 들어오면 그때의 키와 MAC으로 바뀐다.
- crc32는 모든 패킷에 붙인다. 받는 쪽이 type을 읽기 전에 우리 패킷인지부터 가려야 해서, 일부에만 붙일 수 없다.
- token은 모든 패킷에 붙인다(request, challenge, response는 token이 생기기 전이라 salt를 싣는다).
- `Connected`는 서버가 response를 검증했을 때, 클라이언트가 accept를 받았을 때 낸다.
- 클라이언트만 반복해서 보낸다. 서버는 받은 패킷에 답만 한다.
- 반복 주기는 `tick_interval`, 기한은 `timeout` 그대로다. 기한은 핸드셰이크 전체에 하나다.
- 상태가 바뀌어도 바로 보내지 않고 다음 tick에 보낸다. 연결에 tick 하나가 더 든다. 연결 시간이 문제가 되면 그때 바꾼다.
- 서버와 클라이언트는 루프를 따로 갖는다(C1-5). 하나의 `run`을 `server: Option`으로 가르면 가드와 나머지 받기 arm에 두 쪽의 경우가 섞여 읽기 어려웠다. 공통 레이어는 두지 않는다. 공통 동작은 이미 `Peer`와 코덱에 있다.
- 연결 수립 코드를 `serve`와 `connect`에서 떼어 내지 않는다. 서버가 갖는 것이 비밀값 하나와 계산 하나라서 나눌 것이 없다. 대기 상태나 만료가 생길 때 본다.

## 알고 두는 것

이번에 고치지 않는다.

- 이전 연결의 response가 늦게 오면 새 연결을 `Replaced`로 끊는다. `server_salt`에 만료가 없어서 옛 response가 서버가 떠 있는 동안 계속 유효하다.
- CRC32는 손상과 다른 프로토콜의 패킷을 거를 뿐 위조를 막지 않는다. 경로 중간에서 패킷을 볼 수 있는 상대는 token도 본다.
- request와 challenge의 크기가 비슷해, 위조 주소로 request를 보내면 서버가 같은 크기로 그 주소에 답한다. 패딩이 막는다.

## 이 뒤

- 폴리싱: 요청 패딩, challenge 만료, disconnect 반복 전송, 슬롯 상한, 암호화(Connect Token, AEAD). 암호화가 들어오면 crc32와 token은 MAC으로 대체된다.
- 채널 구조 개편: 이 계획이 끝나면 시작한다. 방향은 [백로그](../backlog.md)에 있고, 시작할 때 계획 문서를 따로 만든다.

## 진행 기록

| 단계 | 상태 | 코드 | 확인한 것 |
|---|---|---|---|
| C1 | 완료 | `79a5d60`, `9eb9349`, `ab40565`, `693f063` | `cargo test` 76개 통과, 경고 없음. 새 테스트는 request만으로 연결되지 않음(이미 연결된 주소의 다른 `conn_id` request도 `Replaced`를 내지 않음)과, 첫 request와 첫 response에 답하지 않는 서버에도 `connect`가 다시 보내 연결됨. 작은 단계 사이에 `run`을 `serve`와 `connect`로 나눴다(5). 클라이언트 루프의 timeout, 재시도 초과, shutdown 경로는 테스트가 없다. `chat` + `chat_client`: 메시지 전달, stdin 닫기에 서버 `left reason=Remote`, 서버 SIGINT에 클라이언트 `Remote`, 서버 없이 10.1초 뒤 `Timeout`. 서버 SIGINT 뒤 `chat_client`가 stdin 입력까지 끝나지 않던 것은 C1 이전(`838415b`)에도 있었다. `tokio::io::stdin`의 취소할 수 없는 read를 런타임 종료가 기다려서였고, stdin을 std 스레드에서 읽도록 고친 뒤 0.00초에 끝남. |
| C2 | 완료 | `f4b8cba` | `cargo test` 79개 통과, 경고 없음, `src`와 `examples`에 `conn_id` 없음. response만 보낸 소켓은 C1 코드에서 `Connected`를 받아 실패하는 것을 먼저 봤다. 새 테스트: challenge 없이 보낸 response와 틀린 `server_salt`(`^ 1`)의 response는 이벤트가 없고 맞는 값에는 `Connected`, 소켓 A의 두 salt를 소켓 B가 보내면 연결되지 않음, 같은 request에 같은 challenge, 제어 패킷 다섯 종류의 길이(9/17B)·왕복·1바이트 짧거나 긴 본문 거절. 해시에서 주소를 뺀 변이에서 다른 주소 테스트가 실패하는 것을 확인했다. `chat`은 돌리지 않았다(확인 기준이 `cargo test`). |
| C3 | 완료 | `254b141` | `cargo test` 81개 통과, 경고 없음. 새 테스트 둘을 먼저 실패로 봤다: 재연결 뒤 이전 연결의 Ordered `msg_id` 1이 새 연결의 1 자리에 올라옴, 이전 `tx`로 보낸 `old`가 새 연결의 `msg_id` 0으로 나감. 작은 단계 4(보내는 쪽)를 계획에 더했다. `PeerTable::touch` 테스트에 다른 token이 `last_seen`을 갱신하지 않음을 더했다. `connect`가 다른 token의 데이터를 버리는 경로는 테스트가 없다. `chat` + `chat_client`: 다른 클라이언트에 메시지 전달, stdin 닫기에 서버 `left reason=Remote`, 서버 SIGINT에 클라이언트 `Remote`, 서버 없이 10.02초 뒤 `Timeout`. |
| C4 | 완료 | `edfa6e2` | `cargo test` 83개 통과, 경고 없음. payload 비트 하나를 뒤집은 패킷이 다른 payload로 읽혀 통과하는 것을 먼저 봤다. CRC32는 `crc32fast`로 바꿨다(작은 단계 1 삭제). 새 테스트: 비트 뒤집기 `Malformed`, `PROTOCOL_ID`로 봉인한 패킷은 `Ok`이고 다른 id는 `Malformed`. 형식 검사 테스트는 맞는 crc32를 붙여 원래 검사까지 가게 했고, serve 테스트는 연결된 token의 손상 패킷 다음 메시지가 먼저 오는지 본다. 변이: crc32 비교를 끄면 3개, crc32에서 `PROTOCOL_ID`를 빼면 protocol_id 테스트가 실패. |
| C5 | 완료 | 코드 변경 없음 | 손실 아래(drop 0.3, dup 0.15, 10–80ms) `loss_check` 5회: 매번 연결, Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 700–720/1000, 5.18–5.38초. seed가 고정이라 5회의 핸드셰이크 손실 패턴이 거의 같아서, 되돌린 임시 계측으로 seed 12개(42, 1–11)를 따로 돌렸다: 모두 연결(159–284ms)하고 세 채널 통과, 끊김 없음. 핸드셰이크 제어 패킷 각 종류가 버려지거나 두 번 가는 경우가 모두 나왔고(request 연속 두 번 유실 포함), 연결 뒤 늦게 온 response는 같은 token이라 accept만 다시 갔다(`Replaced` 없음). disconnect는 `loss_check`가 shutdown하지 않아 보지 않았다. |
