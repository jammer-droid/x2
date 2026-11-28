# 대용량 채널 계획

작성: 2026-11-28. 메시지 하나를 여러 패킷으로 나눠 보내고 받는 쪽에서 다시 잇는 채널(`Large`)을 더한다. 그 앞에 메시지 헤더의 `msg_id`를 채널 쪽으로 옮긴다(채널별 메시지 헤더). 둘 다 [백로그](../backlog.md)에서 옮겼다.

## 범위

- 넣는 것: 채널별 메시지 헤더(`[channel][len]` 뒤의 바이트를 채널이 정한다), `Channel::Large`와 분할·재조립, 채널별 크기 검사.
- 뺀 것: 송신 속도 제한은 L3에서 잰 값에 문제가 보일 때만 넣는다. `RecvWindow`의 u16 한계는 고치지 않는다("알고 두는 것").

## 진행 방법

- 한 단계는 실행해서 확인할 수 있는 상태로 끝난다.
- 단계마다 먼저 실패를 본다. L1은 새 wire를 적은 테스트가 지금 코덱에서 실패하는 것, L2는 1174B를 넘는 메시지가 `TooLarge`로 거절되는 것.
- 상세 계획은 L1만 잡는다. L2, L3는 방향과 확인 방법만 적고 들어갈 때 구체화한다.
- 모든 단계에서 `cargo test`와 손실 아래 `loss_check`가 [채널 계획](channel.md)(CH1, CH2)과 같은 기준으로 통과한다.

## 지금

- 메시지 헤더는 모든 채널이 같다. `[channel: u8][msg_id: u16][len: u16][payload]`, 5바이트(`MSG_HEADER_LEN`).
- `len`은 payload만 센다. 패킷 계층의 배칭(`SendAckState::send`)은 `MSG_HEADER_LEN + payload.len()`으로 크기를 센다.
- Unreliable도 `msg_id`를 센다(`Unreliable.next_id`). 받는 쪽은 보지 않는다. 패킷 계층은 그 메시지도 `MsgKey`로 기록하고, ack가 오면 `Chan::on_ack`이 무시한다.
- 크기 상한은 `MAX_MESSAGE_LEN`(1174) 하나이고 `PeerSender::send`가 검사한다(ADR 0002). 넘으면 `TooLarge`.
- TCP는 `Channel`을 무시하고 `MAX_FRAME_LEN`(1MiB)까지 보낸다.

## 모양

L1이 끝났을 때의 wire와 `Msg`다. 이름은 쓰면서 바꿀 수 있다.

```text
[channel: u8][len: u16][채널 바이트]     // len은 채널 바이트 전체를 센다
  Ordered, Unordered:  [msg_id: u16][payload]
  Unreliable:          [payload]
  Large (L2):          [msg_id: u16][조각]
```

```rust
pub const MSG_HEADER_LEN: usize = 3; // channel + len. 패킷 계층이 고정으로 아는 부분

/// msg_id를 싣는 채널인지. encode와 decode가 같이 본다.
/// match를 빠짐없이 써서, 채널을 더하면 여기서 컴파일이 멈춘다.
fn has_msg_id(channel: Channel) -> bool {
    match channel {
        Channel::Ordered | Channel::Unordered => true,
        Channel::Unreliable => false,
    }
}

impl Msg {
    /// 패킷 안에서 차지하는 바이트. 배칭과 encode_packet이 같이 쓴다.
    pub fn wire_len(&self) -> usize {
        MSG_HEADER_LEN + if has_msg_id(self.channel) { 2 } else { 0 } + self.payload.len()
    }
}
```

- `Msg`는 `{ channel, msg_id: u16, payload }` 그대로다. 바뀌는 것은 wire뿐이다.
- encode: `[channel][len]`을 쓰고, `has_msg_id`면 `msg_id`를 쓰고, payload를 쓴다.
- decode: `[channel][len]`을 읽고 `len`만큼 떼어 낸다. `has_msg_id`면 그 안의 앞 2바이트를 `msg_id`로 읽고, 아니면 `msg_id`는 0이다.
- Unreliable의 `msg_id`는 메모리에만 있고 뜻이 없다(지금도 받는 쪽은 보지 않는다). 패킷 계층은 지금처럼 Unreliable도 `MsgKey`로 기록하고, ack가 오면 `Chan::on_ack`이 무시한다. `ack.rs`의 기록과 `Chan`은 바뀌지 않는다.

L2가 끝났을 때 `Large`는 `Reliable` 하나와 재조립 버퍼를 갖는다.

```rust
pub struct Large {
    reliable: Reliable,   // Reliable::new(Channel::Large, true). 조각을 보낸 순서대로 받는다
    assembling: BytesMut, // 마지막 조각이 올 때까지 이은 바이트
}
// enqueue: payload를 MAX_MESSAGE_LEN씩 payload.slice로 잘라(복사 없음) reliable.enqueue에 하나씩 넣는다.
//          길이가 딱 나누어떨어지면(0B 포함) 빈 조각을 하나 더 넣는다.
// receive: reliable이 순서대로 내놓은 조각을 assembling에 잇고,
//          MAX_MESSAGE_LEN보다 짧은 조각이 오면 assembling.split().freeze()를 out에 넣는다.
```

## 단계

| 단계 | 만드는 것 | 확인 방법 |
|---|---|---|
| L1 | 채널별 메시지 헤더: `msg_id`를 `[channel][len]` 뒤의 채널 바이트로 옮긴다 | wire 테스트, `cargo test`, 손실 아래 `loss_check` |
| L2 | `Channel::Large`: 나눠 보내고 다시 잇기, 채널별 크기 검사 | 손실 아래 1MiB가 바이트 그대로 도착 |
| L3 | 1MiB 송신 측정. 문제가 보이면 송신 속도 제한 | 재전송 수, 걸린 시간, 같은 때 Ordered 지연 |

순서를 이렇게 둔 이유

- 백로그는 채널별 메시지 헤더를 대용량 채널 뒤에 두었다(wire가 바뀌는 단계라 따로). 2026-11-28에 앞으로 옮겼다. Large의 코드와 테스트 바이트를 처음부터 새 헤더로 쓰면, 헤더를 옮길 때 Large 쪽을 한 번 더 고치지 않는다.
- 둘 사이에 의존은 없다. Large는 끝을 길이로 표시해 조각 정보가 필요 없고, 조각의 채널 바이트는 Reliable과 같은 `[msg_id][조각]`이다.
- L3를 L2와 나눈다. L2는 한 번에 다 내보내는 가장 단순한 송신으로 맞게 도착하는지만 본다. 빠른지, 다른 채널을 막는지는 L3에서 잰다.

L1 채널별 메시지 헤더

- 먼저 볼 실패: `packet.rs`의 `encode_and_decode_batched_messages_round_trip`에서 `expected_wire`를 새 형식으로 고친다. Ordered·Unordered 메시지는 `[channel][len][msg_id][payload]` 순서로 `len`에 2를 더하고, Unreliable 메시지는 msg_id 2바이트를 뺀다. 지금 코덱에서 실패한다.
- 작은 단계
  1. `packet.rs`: `MSG_HEADER_LEN`을 3으로 바꾸고 `has_msg_id`와 `Msg::wire_len`을 둔다. `encode_packet`의 합산과 쓰기, `decode_message`의 읽기를 바꾸고 포맷 주석을 고친다.
  2. `ack.rs`: 배칭의 `entry_len`을 `msg.wire_len()`으로.
  3. `channel.rs`: `Unreliable`에서 `next_id`를 지우고 큐를 `VecDeque<Bytes>`로. 내놓는 `Msg`의 `msg_id`는 0이다.
  4. `net.rs`: `MAX_MESSAGE_LEN` 주석을 "1200 - crc32 4 - 패킷 헤더 17 - 메시지 헤더 3 - msg_id 2"로. 값 1174는 그대로다.
  5. 잘린 헤더·payload 테스트의 바이트를 새 형식에 맞춘다. 새로 배울 것이 없어 위임할 수 있다.
- 새 테스트: msg_id를 갖는 채널인데 `len`이 2보다 작은 메시지는 `Malformed`. 지금 형식에는 없던 경우이고, 검사를 빠뜨리면 상대가 보낸 바이트로 `get_u16`이 panic한다.
- 확인: `cargo test` 통과. 손실 아래 `loss_check`가 CH2와 같은 기준(Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 700/1000 안팎)을 통과한다. Unreliable 메시지 헤더가 3바이트인 것은 wire 테스트가 본다.
- 끝낼 때 백로그 "메시지 protobuf 비교"의 "메시지 헤더(5B)"를 새 크기로 고친다.

L2 `Channel::Large`

- 먼저 볼 실패: 1MiB를 `send`하면 `TooLarge`.
- `Channel::Large`를 더한다. 앱이 보기에 신뢰·순서 채널이고, 다른 채널과의 순서는 보장하지 않는다.
- 조각 하나를 신뢰 메시지 하나로 싣는다. 조각별 ack와 재전송은 `Reliable`의 것을, 순서는 `RecvWindow`(hold)를 그대로 쓴다.
- 크기 상한
  - Large는 TCP의 `MAX_FRAME_LEN`(1MiB)과 같게 둔다. TCP는 `Channel`을 무시하므로, 상한이 다르면 같은 `send`가 전송에 따라 달리 실패한다.
  - `PeerSender::send`의 크기 검사가 채널별이 된다. Unreliable에 2바이트를 더 줄지(1176) 여기서 정한다.
  - ADR 0002의 "메시지 최대 크기는 `MAX_MESSAGE_LEN` 하나"를 고친다.
- 채널을 더할 때 고칠 곳(`Channel` variant, `COUNT`, `new_all`, `encode_channel`, `decode_channel`, msg_id를 갖는 채널인지, `loss_check`의 `CHANNELS`)을 직접 고쳐 보고, 부담이 보이면 `Channel::ALL`과 `#[repr(u8)]`로 모은다.
- 처음에는 모든 조각을 한 번에 내보낸다. `serve`는 앱이 `send`하면 바로 `poll`하므로, 1MiB는 그 자리에서 894개(1174B × 893 + 194B)로 나간다.
- 확인: 손실 아래에서 1MiB 메시지 여러 개가 바이트 그대로, 보낸 순서로 도착한다. 경계는 0B, 1174B(빈 조각이 붙는다), 1175B, 1MiB, 1MiB+1B(`TooLarge`).

L3 측정과 송신 속도 제한

- 1MiB를 보내며 재전송 수, 걸린 시간, 같은 때 Ordered로 보낸 메시지의 지연을 잰다.
- 문제가 보이면 송신 속도 제한(바이트 누적기)을 넣고 같은 값을 다시 잰다. 보이지 않으면 넣지 않고 잰 값만 남긴다.

## 정한 것

- `len`은 채널 바이트 전체를 센다. 패킷 계층은 채널이 무엇을 싣는지 몰라도 메시지를 끊고 배칭할 수 있다.
- msg_id는 코덱이 encode 때 payload 앞에 쓴다. 채널이 `[msg_id][payload]`를 미리 이어 붙여 두지 않는다. chat처럼 같은 `Bytes`를 여러 peer에 보내면 peer마다 payload를 복사하게 된다.
- 어느 채널이 msg_id를 갖는지는 코덱의 `has_msg_id` 하나가 channel로 정한다.
  - `Msg.msg_id`를 `Option<u16>`으로 두지 않는다. 그러면 msg_id가 있는지를 `Option`과 channel 두 곳이 말한다. `Unreliable`에 `Some`이 실리면 encode는 msg_id를 쓰고 decode는 읽지 않아 payload 앞 2바이트가 어긋난다. 받는 쪽 `Reliable`도 일어날 수 없는 `None`을 풀어야 한다.
  - 패킷 계층은 `[channel][len][바이트]`만 넘기고 채널이 바이트를 읽게 하는 방법도 있다. 그러면 코덱이 채널을 덜 알지만, 보내는 `Msg`와 받는 `Msg`의 모양이 달라진다. 채널 바이트가 msg_id 하나뿐인 동안은 코덱에 둔다.
- 크기 검사는 L1에서 바꾸지 않는다(1174 하나). 채널별 검사는 L2에서 한다.
- Large는 `hold`가 true인 `Reliable`을 감싼다. Unordered 창이면 조각이 순서를 바꿔 올라와 이을 수 없다.

## 알고 두는 것

이번에 고치지 않는다.

- `RecvWindow`의 u16 한계: ack를 받지 못한 메시지가 32768개를 넘으면 받는 쪽이 앞선 번호를 중복으로 보고 버린다([채널 계획](channel.md)의 "알고 두는 것"). Large는 1MiB 메시지 37개를 연달아 넣으면 닿는다.
- 재조립은 조각을 `assembling`에 복사한다. 앱에 이어진 `Bytes` 하나로 올리는 동안은 피할 수 없다.

## 진행 기록

| 단계 | 상태 | 코드 | 확인한 것 |
|---|---|---|---|
| L1 | 완료 | `8114109`(헤더, 수신 메시지 `Vec` 재사용), `0b3e2bb`(나머지 작업용 `Vec` 재사용) | `cargo test` 84개 통과, 새 clippy 경고 없음(`channel.rs`의 `Default` 경고 1개는 전부터 있다). 새 `expected_wire`가 옛 코덱에서 실패하는 것을 먼저 봤다(Unreliable에 `0, 0`, 신뢰 채널 `len`에 msg_id 빠짐). 잘린 헤더·payload 테스트는 옛 바이트로도 통과했는데, 새 형식에서는 `missing msg_id`로 `Malformed`가 나서였다. 바이트를 새 형식으로 고치고 `Malformed`의 메시지까지 확인하게 했다. 새 테스트: 신뢰 채널의 `len` 0·1은 `missing msg_id`, Unreliable의 `len` 0은 빈 메시지. 헤더 변경에서 `Msg`, `MsgKey`, `Chan`은 바뀌지 않았다. 손실 아래 `loss_check`: Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 703/1000(전체 786), 5.32초. 작업용 `Vec` 재사용: `serve`·`connect` 루프가 `msgs`(받은 메시지, `MAX_MSGS_PER_PACKET` 393으로 미리 잡음), `payloads`, `sendable`, `packets`를 한 벌 들고 peer들이 같이 쓴다. 루프가 peer를 하나씩 처리해서 한 벌이면 되고, peer마다 두면 Large 한 번에 커진 용량(약 72KB)이 peer마다 남는다. `Packet::decode(buf, &mut msgs)`, `Peer::receive(.., out)`, `Peer::poll(.., msgs, out)`, `SendAckState::send(&[Msg], .., out)`, `SendAckState::on_ack`은 `Vec` 대신 콜백. `send`는 인자 8개라 `too_many_arguments`를 허용했다. 보낸 패킷마다의 `SentPacket.msg_ids`는 그대로 둔다. 디코딩 순서(전부 디코딩한 뒤 token 확인)는 그대로다. 테스트 84개 통과, 손실 아래 `loss_check` Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 719/1000(전체 825), 5.31초 |
| L2 | 대기 | | |
| L3 | 대기 | | |
