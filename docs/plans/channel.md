# 채널 구조 개편 계획

작성: 2026-11-28. 지금 구조체 하나(`ChannelState`)가 값으로 가르는 세 채널을, 채널마다 자기 구조체를 갖고 `enum Chan`이 감싸는 모양으로 바꾼다. 동작과 wire는 바꾸지 않는다. 대용량 채널과 채널별 메시지 헤더는 이 계획이 끝난 뒤에 한다([백로그](../backlog.md)).

## 범위

- 넣는 것: 채널별 구조체(`Reliable`, `Unreliable`), 그것을 감싸는 `enum Chan`.
- 뺀 것: 대용량 채널(분할·재조립), `msg_id`를 채널 쪽으로 옮기는 wire 변경, 채널 등록 지점 모으기(`Channel::ALL`). "이 뒤"에 적는다.

## 진행 방법

- 한 단계는 실행해서 확인할 수 있는 상태로 끝난다.
- 동작이 바뀌지 않는 단계라 먼저 볼 실패가 없다. 단계마다 `cargo test`와 손실 아래 `loss_check`가 그대로 통과하는지로 확인한다.
- 구조체와 `Chan`의 위임은 직접 쓴다. 테스트를 새 구조체 쪽으로 옮기는 것은 새로 배울 것이 없어 위임할 수 있다.

## 지금

- `channel.rs`의 `ChannelState` 하나가 세 채널을 맡고, 무엇이 다른지는 값 둘이 정한다.
  - `resend: bool`: true면 ack가 올 때까지 기억했다가 다시 보낸다. Unreliable만 false.
  - `recv: Option<RecvWindow>`: Unreliable은 `None`. `RecvWindow.hold`가 Ordered(true)와 Unordered(false)를 가른다.
- 그래서 채널 종류로 갈리는 곳이 `ChannelState` 안에 셋이다. `new`의 `match channel`, `take_sendable`의 `if self.resend`, `receive`의 `match &mut self.recv`.
- `Peer`는 `[ChannelState; COUNT]`를 `channel as usize`로 찾고, 공개 메서드 다섯(`enqueue`, `take_sendable`, `on_ack`, `is_pending`, `receive`)만 부른다.
- 걸리는 점
  - 송신 방식이 다른 채널(대용량: 나눠 보내고 다시 잇기)을 더하려면 값과 분기를 하나씩 더 늘려야 한다. 그 채널에만 있는 상태(재조립 버퍼)도 모든 채널이 함께 갖게 된다.
  - Unreliable도 `pending`과 `order`를 거친다. 넣고 바로 지우는 것이라 쓰지 않는 상태다.

## 모양

끝났을 때의 `channel.rs`다. 이름은 쓰면서 바꿀 수 있다.

```rust
// Ordered, Unordered가 같이 쓴다. 지금의 ChannelState에서 resend와 Option을 뺀 것이다.
struct Reliable {
    channel: Channel,                   // Msg에 싣는 값과 재전송 로그
    next_id: u16,
    pending: HashMap<u16, PendingMsg>,
    order: VecDeque<u16>,
    window: RecvWindow,                 // hold: true면 Ordered, false면 Unordered
}

// 내놓으면 잊는다. pending, 재시도, 수신 상태가 없다.
struct Unreliable {
    next_id: u16,                       // wire에 msg_id가 있는 동안만. 받는 쪽은 보지 않는다
    queue: VecDeque<(u16, Bytes)>,
}
impl Unreliable {
    fn enqueue(&mut self, payload: Bytes)
    fn take_sendable(&mut self, out: &mut Vec<Msg>)   // rto도 재시도 한도도 실패도 없다
}

enum Chan {
    Reliable(Reliable),
    Unreliable(Unreliable),
}
impl Chan {
    // Peer가 부르는 다섯 메서드. 각 variant에 넘기고, 필요 없는 variant는 여기서 답한다.
    fn on_ack(&mut self, msg_id: u16) {
        match self {
            Chan::Reliable(c) => c.on_ack(msg_id),
            Chan::Unreliable(_) => {}              // 기다리는 메시지가 없다
        }
    }
    // is_pending: Unreliable은 false. receive: Unreliable은 vec![payload].
    // take_sendable: Unreliable은 rto와 한도를 넘기지 않고 Ok(())를 돌려준다.
}

pub fn new_all() -> [Chan; COUNT] {
    [
        Chan::Reliable(Reliable::new(Channel::Ordered, true)),
        Chan::Reliable(Reliable::new(Channel::Unordered, false)),
        Chan::Unreliable(Unreliable::new()),
    ]
}
```

- `Peer`는 `channels: [Chan; COUNT]`가 되고, 호출하는 메서드 다섯과 그 시그니처는 그대로다. `peer.rs`는 필드 타입만 바뀐다.
- 패킷 계층(`ack.rs`)과 wire 코덱(`packet.rs`)은 바뀌지 않는다. `MsgKey`는 `(Channel, u16)` 그대로이고, Unreliable 메시지도 전처럼 기록된다. 그 ack가 오면 `Chan`이 무시한다.

## 단계

| 단계 | 만드는 것 | 확인 방법 |
|---|---|---|
| CH1 | `Unreliable`을 떼어 내고 `Chan`으로 감싼다 | `cargo test`, 손실 아래 `loss_check` |
| CH2 | `ChannelState`를 `Reliable`로 줄인다 | `cargo test`, 손실 아래 `loss_check` |

순서를 이렇게 둔 이유

- CH1이 끝나면 `ChannelState`에는 Ordered와 Unordered만 들어온다. 그래서 `resend`는 늘 true이고 `recv`는 늘 `Some`이다. CH2는 이렇게 쓰이지 않게 된 값과 분기만 지운다.
- 거꾸로 `ChannelState`부터 줄이면, Unreliable이 갈 곳이 아직 없는 상태에서 `resend`를 지워야 한다.

CH1 `Unreliable` 분리와 `Chan`

- 작은 단계
  1. `Unreliable` 구조체와 `enqueue`, `take_sendable`을 만든다. `msg_id`는 지금처럼 `enqueue`에서 매기고, `take_sendable`은 큐를 넣은 순서대로 모두 비운다. `send_unreliable_once_without_resend` 테스트를 `Unreliable` 대상으로 옮긴다.
  2. `enum Chan { Reliable(ChannelState), Unreliable(Unreliable) }`과 위임 메서드 다섯을 만든다. `new_all`이 `[Chan; COUNT]`를 만들고, `Peer.channels`의 타입이 바뀐다.
  3. `ChannelState::new`의 `Channel::Unreliable` arm은 이제 부르는 곳이 없지만 그대로 둔다. CH2에서 `new`의 `match`와 함께 지운다.
- 확인: `cargo test` 통과. 테스트는 옮기기만 하고 새로 더하지 않는다(동작이 같아 새로 잡을 실패가 없다). 손실 아래 `loss_check`가 N3-5·C5와 같은 기준을 통과한다(Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 700/1000 안팎).

CH2 `ChannelState`를 `Reliable`로

- 작은 단계
  1. `ChannelState`를 `Reliable`로 이름을 바꾼다.
  2. `resend`와 `take_sendable`의 `if self.resend` 분기를 지운다. 보낸 메시지는 늘 `order`로 돌아간다.
  3. `recv: Option<RecvWindow>`를 `window: RecvWindow`로 바꾸고, `receive`의 `match`를 지운다.
  4. `new(channel)`의 `match`를 지우고 `new(channel, hold)`로 바꾼다. 채널마다 무엇을 고르는지는 `new_all`에서 읽힌다.
- 확인: CH1과 같다. 그리고 `resend`와 `Option<RecvWindow>`가 남지 않는다. 채널 종류로 갈리는 곳은 `new_all`, `Chan`의 위임 match, wire 코덱(`encode_channel`, `decode_channel`)에만 남는다.

## 정한 것

- trait이 아니라 enum으로 나눈다.
  - 채널 종류는 `net` 안에서 닫혀 있고, 실행 중에 채널을 등록하지 않는다. [ADR 0002](../adr/0002-net-common-interface.md)가 같은 이유(닫힌 집합)로 `trait Transport` 대신 enum을 골랐다.
  - variant마다 시그니처를 맞추지 않아도 된다. `Unreliable`에는 `on_ack`, `is_pending`, `receive`가 없고 `take_sendable`은 실패하지 않는다. trait이었다면 빈 구현을 써야 한다.
  - `Peer`가 `[Chan; COUNT]` 값 배열을 갖는다. `Box<dyn>`도 힙 할당도 필요 없다.
  - 비용은 `Chan`의 위임 match다(메서드 다섯 × variant).
  - 채널별 구조체가 있으면 trait으로 옮기는 것은 기계적이다. run이 그것을 요구할 때 다시 본다.
- 채널은 배열에 둔다. HashMap은 쓰지 않는다.
  - 채널을 더할 때 고칠 곳(`Channel` variant, `new_all`, wire 바이트 둘)은 HashMap이어도 그대로다. 줄어드는 것은 `COUNT` 하나다.
  - std `HashMap`은 순회 순서가 인스턴스마다 다르다. `Peer::poll`은 채널을 Ordered, Unordered, Unreliable 순서로 돌며 패킷을 채운다(N3-5). HashMap이면 이 순서가 peer마다 달라진다.
  - 찾을 때마다 `Option`을 받아 일어날 수 없는 경우를 다뤄야 한다.
- Ordered와 Unordered는 `Reliable` 하나를 같이 쓴다. 송신이 같고 수신 창의 `hold`만 다르다(N3-5에서 수신 창을 합친 이유와 같다).
- `msg_id`는 `Msg`에 그대로 두고, Unreliable도 센다. wire를 바꾸는 일은 채널별 메시지 헤더에서 한다.

## 알고 두는 것

이번에 고치지 않는다.

- `RecvWindow`는 u16 `seq_gt`로 앞뒤를 가린다. ack를 받지 못한 메시지가 32768개를 넘으면, 받는 쪽은 더 앞선 번호를 중복으로 보고 버린다. 그 메시지가 실린 패킷은 ack되므로 보낸 쪽은 다시 보내지 않고, 메시지는 조용히 사라진다. 지금 Ordered에도 있다. 대용량 채널에서는 1MiB 메시지 37개를 연달아 넣으면 여기에 닿는다.

## 이 뒤

- 대용량 채널(분할·재조립): 계획을 닫으며 [백로그](../backlog.md)에 시작할 수 있다고 적었다. 처음으로 모양이 다른 variant가 들어온다. 채널 등록 지점(`Channel` variant, `new_all`, `encode_channel`, `decode_channel`)을 그때 직접 고쳐 보고, 부담이 보이면 `Channel::ALL`과 `#[repr(u8)]`로 모은다.
- 채널별 메시지 헤더: `msg_id`를 공통 메시지 헤더에서 채널 쪽으로 옮긴다. 대용량 채널 뒤에 한다.
- 연결 뒤의 제어(disconnect, ping)를 채널로 옮길지는 따로 본다. 연결 수립은 채널에 올리지 않는다. 채널은 `Peer` 안에 있고 `Peer`는 연결된 뒤에 생긴다. 방향 메모(ENet 방식)는 `03e2557`의 net 계획 N4에 있다.

## 진행 기록

| 단계 | 상태 | 코드 | 확인한 것 |
|---|---|---|---|
| CH1 | 완료 | `533fb66`. 송수신 경로 중복 할당 제거(수신 `BytesMut` 덩어리와 `Bytes` 뷰, `receive`의 out 인자, 송신 패킷을 덩어리 하나에 이어 쓰기)가 같은 커밋에 있다 | `cargo test` 83개 통과, 경고 없음. 손실 아래 `loss_check`: Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 716/1000(전체 815), 5.23초. 할당 제거 뒤 `cargo test` 83개 통과 |
| CH2 | 완료 | `2854f30` | `cargo test` 83개 통과, 새 clippy 경고 없음. `resend`, `Option<RecvWindow>`, `ChannelState`가 남지 않고, 채널 종류로 갈리는 곳은 `new_all`, `Chan`의 위임 match, `encode_channel`·`decode_channel`뿐이다. 손실 아래 `loss_check`: Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 733/1000(전체 846), 5.35초 |
