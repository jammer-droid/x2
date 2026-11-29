# 대용량 채널 계획

작성: 2026-11-28. 메시지 하나를 여러 패킷으로 나눠 보내고 받는 쪽에서 다시 잇는 채널(`Large`)을 더한다. 그 앞에 메시지 헤더의 `msg_id`를 채널 쪽으로 옮긴다(채널별 메시지 헤더). 둘 다 당시 `docs/backlog.md`에서 옮겼다.

갱신: 2026-11-28. Large를 Data 패킷의 메시지로 싣지 않고 별도 파이프라인(`LargeLink`, KB의 chunk/slice 방식)으로 보낸다. 신뢰 없이 보내는 분할(Fragment)을 L3로 더한다.

갱신: 2026-11-29. L3 앞에 L2d(Large 재전송 간격)를 더한다. L2c가 빌려 쓰는 Data RTO는 Large의 전송 모양과 맞지 않는다.

갱신: 2026-11-29. L3를 L3a(Data 송신을 tick으로 통합)와 L3b(Fragment)로 나눈다. Fragment는 Data 파이프라인 안의 메시지 채널이 아니라 별도 패킷과 `FragmentLink`로 보내고, Data tick에서 내보낸다.

## 범위

- 넣는 것
  - 채널별 메시지 헤더(L1, 끝남).
  - `Peer`의 Data 파이프라인을 `DataLink`로 분리.
  - `Channel::Large`와 `LargeLink`: SLICE/SLICE_ACK 패킷, 슬라이스 단위 ack와 재전송.
  - Data 메시지용 채널 타입 `MsgChannel`, 채널별 크기 검사.
  - Data 송신을 tick으로 통합(L3a).
  - Fragment: 별도 패킷(`FragmentLink`)으로 보내는 신뢰 없는 분할(L3b).
- 뺀 것
  - 송신 속도 제한(바이트 누적기). L4에서 Large 중 Ordered 지연이 기준과 같았고, Large 송신은 tick 예산(`SLICE_BUDGET`, `BURST_CAP`)으로 이미 묶여 있다.
  - chunk 여러 개를 동시에 보내기. in-flight는 1개다.
  - Link 사이의 공통 트레이트. Link가 셋(Data, Large, Fragment)이 됐지만 받는 것, poll 주기, 실패가 서로 달라 줄일 코드가 없다(정한 것).
  - Fragment의 완성 여부 보고(받는 쪽의 "마지막으로 완성한 group"). 델타 압축처럼 기준 스냅샷이 필요한 쓰임이 생길 때 넣는다.

## 진행 방법

- 한 단계는 실행해서 확인할 수 있는 상태로 끝난다.
- 단계마다 먼저 실패를 본다. L2a는 동작이 바뀌지 않는 리팩터라 실패가 없고, 테스트와 `loss_check`가 그대로 통과하는지로 확인한다.
- 상세 계획은 L2까지 잡는다. L3, L4는 방향과 확인 방법만 적고 들어갈 때 구체화한다.
- 모든 단계에서 `cargo test`와 손실 아래 `loss_check`가 [채널 계획](channel.md)(CH1, CH2)과 같은 기준으로 통과한다.

## 지금 (L1 뒤)

- Data 패킷은 `[type][token][seq][ack][ack_bits]`(17B) 뒤에 `[channel][len][채널 바이트]` 메시지를 잇는다. Ordered·Unordered의 채널 바이트는 `[msg_id][payload]`, Unreliable은 `[payload]`다.
- `Peer`가 연결 상태(`addr`, `token`, `last_seen`)와 Data 파이프라인 상태(`recv_ack`, `send_ack`, `channels`)를 함께 갖는다.
- `net::Channel` 하나가 앱이 고르는 전달 방식과 Data 메시지의 wire 채널을 같이 맡는다.
- 크기 상한은 `MAX_MESSAGE_LEN`(1174) 하나이고 `PeerSender::send`가 검사한다(ADR 0002). TCP는 `Channel`을 무시하고 `MAX_FRAME_LEN`(1MiB)까지 보낸다.
- Large를 Data 메시지로 실으면 1MiB가 약 900개 패킷으로 seq 공간과 32칸 `ack_bits` 창을 채운다. 같은 때 보내는 Ordered 메시지는 그 뒤에 서고, ack가 창 밖으로 밀리면 받은 패킷도 잃은 것으로 보고 다시 보낸다(재지 않았다). 용도와 대역폭이 다른 전송이 seq와 ack를 같이 쓰는 것이 분리하는 이유다.

## 모양

L2가 끝났을 때의 wire와 구조다. 이름은 쓰면서 바꿀 수 있다.

```text
data       [type=0][token: u64][seq: u16][ack: u16][ack_bits: u32]                       // 그대로
           [channel: u8][len: u16][채널 바이트] 반복
slice      [type=6][token: u64][chunk_id: u16][slice_id: u16][num_slices: u16][slice]   // 15B + slice(1181B 이하)
slice_ack  [type=7][token: u64][chunk_id: u16][received: num_slices 비트]               // 1MiB면 111B
```

- 슬라이스 크기 `SLICE_LEN`은 1200 - crc32 4 - 15 = 1181B다. 마지막 슬라이스만 짧다. 1MiB는 888조각이다.
- 0B 메시지도 빈 슬라이스 하나(`num_slices` 1)로 보낸다.
- SLICE와 SLICE_ACK에는 seq/ack/ack_bits가 없다. Data 쪽 `ack_bits` 창과 `SentPacket`을 쓰지 않는다. 연결(소켓, token, timeout, crc)은 Data와 같이 쓴다.

```rust
// net.rs: 앱이 메시지마다 고르는 전달 방식. 하나로 둔다.
pub enum Channel { Ordered, Unordered, Unreliable, Large }

// udp/packet.rs: Data 패킷에 실리는 메시지의 채널. 코덱, Msg, MsgKey, Chan이 쓴다.
pub enum MsgChannel { Ordered, Unordered, Unreliable }

pub struct Peer {
    addr: SocketAddr,
    pub token: u64,
    last_seen: Instant,
    data: DataLink,   // recv_ack, send_ack, channels: [Chan; 3]. 지금 Peer에 있는 것
    large: LargeLink, // ChunkSender + ChunkReceiver
}

impl Peer {
    // 앱 채널을 더하면 여기서 컴파일이 멈춘다. 어느 Link로 갈지 정하라는 뜻이다.
    pub fn send(&mut self, channel: Channel, payload: Bytes) {
        match channel {
            Channel::Ordered => self.data.enqueue(MsgChannel::Ordered, payload),
            Channel::Unordered => self.data.enqueue(MsgChannel::Unordered, payload),
            Channel::Unreliable => self.data.enqueue(MsgChannel::Unreliable, payload),
            Channel::Large => self.large.enqueue(payload),
        }
    }
    // poll: self.data.poll(..)? 뒤에 self.large.poll(now, self.data.rto(), ..)
    // receive → data, receive_slice / on_slice_ack → large
}

struct ChunkSender {
    queue: VecDeque<Bytes>,   // 기다리는 큰 메시지
    current: Option<Sending>, // in-flight 1개
    next_chunk_id: u16,
}
struct Sending {
    chunk_id: u16,
    payload: Bytes,                  // payload.slice(i * SLICE_LEN..)로 조각을 만든다. 복사 없음
    acked: Vec<bool>,                // false → true 한 방향으로만 바꾼다
    last_sent: Vec<Option<Instant>>,
}
struct ChunkReceiver {
    chunk_id: u16,      // 지금 기다리는 chunk
    buf: BytesMut,      // slice_id * SLICE_LEN 위치에 쓴다
    received: Vec<bool>,
    num_received: u16,
}
```

## 단계

| 단계 | 만드는 것 | 확인 방법 |
|---|---|---|
| L1 | 채널별 메시지 헤더: `msg_id`를 `[channel][len]` 뒤의 채널 바이트로 옮긴다 | wire 테스트, `cargo test`, 손실 아래 `loss_check` |
| L2a | `Peer`의 Data 파이프라인을 `DataLink`로 옮긴다. 동작은 그대로다 | `cargo test`, 손실 아래 `loss_check`가 그대로 통과 |
| L2b | SLICE/SLICE_ACK 코덱과 검사 | 왕복 wire 테스트, `Malformed` 경계 |
| L2c | `LargeLink`, `Channel::Large`, `MsgChannel`, 채널별 크기 검사, ADR 0002 | 손실 아래 1MiB 여러 개가 바이트 그대로, 보낸 순서로 도착 |
| L2d | Large 재전송 간격: Data RTO 대신 `LargeLink`가 직접 잰 RTT | 손실 없이 지연만 있을 때 재전송 0, 손실 아래 재전송 수와 걸린 시간을 L2c와 비교 |
| L3a | Data 송신을 tick으로 통합: 받을 때와 앱이 보낼 때 poll하지 않는다 | tick 사이에 보낸 메시지가 다음 tick에 한 패킷으로 나감, `cargo test`, 손실 아래 `loss_check` |
| L3b | Fragment: 별도 패킷의 신뢰 없는 분할 | 손실 아래 완성 비율이 $(1-0.3)^N$ 근처, 중복 전달 0 |
| L4 | 1MiB 송신 측정. 문제가 보이면 송신 속도 제한 | 재전송 슬라이스 수, 걸린 시간, 같은 때 Ordered 지연, SLICE_ACK 바이트 |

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

L2a `DataLink` 분리

- `Peer`의 `recv_ack`, `send_ack`, `channels`와 `receive`, `poll`의 본문을 `DataLink`로 옮긴다. `Peer`에는 연결 상태와 위임만 남는다.
- ack-only 패킷 판단(`out.len() == before`)은 `DataLink::poll` 안으로 간다. L2c에서 SLICE 패킷이 같은 `out`에 들어와도 Data 패킷 수만 센다.
- 이미 정한 방향을 옮기는 일이라 위임할 수 있다.

L2b SLICE/SLICE_ACK 코덱

- 먼저 볼 실패: SLICE와 SLICE_ACK의 wire를 적은 왕복 테스트가 지금 코덱에서 `unknown packet type`으로 실패한다.
- `Packet`에 `Slice { token, chunk_id, slice_id, num_slices, data: Bytes }`, `SliceAck { token, chunk_id, received: Bytes }`를 더한다. `data`와 `received`는 datagram 안을 가리킨다.
- 검사. 받는 쪽이 `num_slices`로 버퍼를 잡고 `slice_id`로 위치를 정하므로, 상대가 보낸 값으로 메모리를 잡거나 버퍼 밖에 쓰지 않게 한다.
  - `num_slices`가 0이거나 1MiB의 조각 수(888)를 넘으면 `Malformed`.
  - `slice_id >= num_slices`면 `Malformed`.
  - 마지막이 아닌 슬라이스가 정확히 `SLICE_LEN`이 아니거나, 마지막 슬라이스가 `SLICE_LEN`을 넘으면 `Malformed`.
- SLICE_ACK의 `received` 길이가 현재 chunk와 맞는지는 코덱이 모른다. `LargeLink`가 보고 버린다.

L2c `LargeLink`

- 먼저 볼 실패: 1MiB를 `send`하면 `TooLarge`.
- 보내는 쪽(`ChunkSender::poll`)
  - 아직 ack되지 않았고, 보낸 적이 없거나 마지막 전송에서 재전송 간격이 지난 슬라이스를 SLICE로 만든다. 첫 회차는 모든 슬라이스가 한 번에 나간다(초기 버스트).
  - 재전송 간격은 `DataLink`의 RTO를 그대로 쓴다. 측정에서 문제가 보이면 Large만의 값을 둔다. → L2d에서 바꾼다.
  - 모든 슬라이스가 ack되면 `current`를 비우고 `queue`에서 다음 메시지를 꺼낸다.
  - SLICE_ACK는 `chunk_id`가 `current`의 것일 때만 받아 `acked`에 OR한다. 지난 chunk의 ack는 버린다.
- 받는 쪽(`ChunkReceiver`)
  - SLICE를 받을 때마다 전체 비트필드를 담은 SLICE_ACK을 바로 보낸다.
  - 기다리는 chunk의 첫 슬라이스에서 `buf`를 `num_slices * SLICE_LEN`으로 잡는다. 슬라이스는 `slice_id * SLICE_LEN`에 쓰고, 이미 받은 `slice_id`는 무시한다.
  - 다 모이면 마지막 슬라이스 길이에 맞춰 잘라 `out`에 넣고 다음 `chunk_id`를 기다린다.
  - 바로 앞 chunk의 슬라이스가 다시 오면 모든 비트를 켠 SLICE_ACK을 보낸다. 보내는 쪽이 아직 완료를 모르는 것이다. 그 밖의 chunk는 버린다.
- `Peer`, `serve`, `connect`
  - `Peer::send`는 `Channel::Large`를 `large`로 보낸다. `Peer::poll`은 `data.poll` 뒤에 `large.poll`을 부른다.
  - `serve`와 `connect`의 `match packet`에 `Slice`, `SliceAck` 분기를 더한다. token 확인과 `touch`는 Data와 같다. Slice에는 바로 SLICE_ACK으로 답하고, SliceAck 뒤에는 `poll`해서 다음 chunk를 바로 내보낸다.
- `MsgChannel`: `Channel::Large`를 더하면 Data 코덱의 빠짐없는 match(`encode_channel`, `has_msg_id`)가 멈춘다. 이때 Data 쪽(`packet.rs`, `ack.rs`의 `MsgKey`, `channel.rs`)을 `MsgChannel`로 바꾼다. `udp.rs`의 앱 송신 채널과 `loss_check`는 `net::Channel` 그대로다.
- 크기 상한
  - `PeerSender::send`의 크기 검사가 채널별이 된다. Large는 TCP의 `MAX_FRAME_LEN`(1MiB)과 같게 둔다. TCP는 `Channel`을 무시하므로, 상한이 다르면 같은 `send`가 전송에 따라 달리 실패한다. 나머지는 `MAX_MESSAGE_LEN` 그대로다.
    - TCP의 1MiB는 rnet T3 길이 접두 프레이밍 과제(rnet `753507e`)에서 왔다. 길이 헤더에 `u32::MAX`를 보내면 받는 쪽이 그만큼 잡으려 해서 넣은 방어값이고, 메시지 크기 요구에서 나온 값이 아니다. rnet `src/frame.rs`를 거쳐 x2 포팅(`94188ed`) 때 그대로 왔다.
  - ADR 0002의 "메시지 최대 크기는 `MAX_MESSAGE_LEN` 하나"와 채널 목록을 고친다.
- 채널을 더할 때 고칠 곳(`Channel` variant, `Peer::send`, 크기 검사, `loss_check`의 `CHANNELS`)을 직접 고쳐 보고, 부담이 보이면 `Channel::ALL`과 `#[repr(u8)]`로 모은다.
- 확인 예제: `loss_check`의 5B 태그 payload로는 1MiB를 볼 수 없어 예제를 따로 둔다. 손실 프록시(`proxy`, `LossySender`)를 복사할지 `examples/common`으로 빼서 같이 쓸지는 들어갈 때 정한다. 위임할 수 있다.
- 확인: 손실 아래에서 1MiB 메시지 여러 개가 바이트 그대로, 보낸 순서로 도착한다. 경계는 0B, 1181B, 1182B, 1MiB, 1MiB+1B(`TooLarge`). 기존 `loss_check`도 L1과 같은 기준으로 통과한다.

L2d Large 재전송 간격

- 왜: L2c는 `Peer::poll`에서 `data.send_ack.rto()`를 빌려 쓴다. 이 RTO는 `2 × SRTT`를 50ms–1s 범위로 자른 값이다. SRTT 샘플은 메시지를 실은 Data 패킷이 직접 ack될 때만 생긴다(`SendAckState::on_ack`). 코드에서 본 문제는 셋이다.
  1. Large만 보내면 샘플이 생기지 않는다. ack-only heartbeat는 `sent_packets`에 오르지 않는다. 그래서 RTO가 초기값 150ms에 머문다. `large_check`의 프록시는 방향마다 10–80ms를 늦추므로 RTT가 최대 160ms쯤이고, ack가 돌아오기 전에 다시 보낼 수 있다.
  2. RTO는 패킷 하나의 왕복이다. 첫 회차는 888개를 한 번에 내보내는데 `last_sent`에는 모두 같은 `now`가 찍힌다. 실제로 선로에 나가는 시각은 뒤로 갈수록 늦다. 대역폭이 좁은 링크(10Mbps면 1MiB에 약 0.84초)에서는 아직 날아가는 슬라이스까지 다시 보낸다. 계산으로 본 것이고 재지 않았다.
  3. 버스트 뒤에 줄 선 Data 패킷의 RTT 샘플이 부풀어 Ordered의 RTO도 커진다. 이것은 L4에서 "같은 때 Ordered 지연"으로 잰다.
- 먼저 볼 실패: 손실 없이 지연만 있는 프록시에서 `large_check`를 돌려 재전송한 슬라이스 수를 센다. 잃은 슬라이스가 없으므로 재전송은 모두 불필요한 것이다. 0보다 크면 1이 실제로 일어나는 것이다. 손실 아래(지금 설정)의 재전송 수와 걸린 시간도 같이 남겨 고친 뒤와 비교한다.
  - 세는 방법은 들어갈 때 정한다. Data 채널의 `debug!(.., "retransmit")`처럼 이벤트를 찍고 세는 방법이 기존 방식과 같다.
- 방향: `LargeLink`가 SLICE_ACK으로 직접 RTT를 잰다. `ack.rs`의 `RttEstimator`를 하나 더 둔다.
  - 샘플은 한 번만 보낸 슬라이스의 비트가 SLICE_ACK에서 처음 켜졌을 때 `now - last_sent`다. 재전송한 슬라이스는 어느 전송에 대한 ack인지 모르므로 뺀다(Karn 규칙).
  - 버스트 안에서 줄 선 시간이 샘플에 들어가므로 2도 어느 정도 반영된다. 버스트 자체를 나눠 보내는 송신 속도 제한은 L4 그대로다.
- 들어갈 때 정할 것: 첫 샘플 전의 초기값(Data와 같은 150ms로 둘지), SLICE_ACK 하나에서 새로 켜진 비트가 여럿일 때 샘플을 몇 개 넣을지, 재전송 간격에 지금처럼 `2 × SRTT`를 쓸지.
- 확인: 지연만 있는 조건에서 재전송이 0(또는 그 근처)이다. 손실 아래 재전송 수가 줄고 걸린 시간은 L2c(1MiB 4개 3.78초)보다 길어지지 않는다. `large_check`와 `loss_check`가 L2c와 같은 기준으로 통과한다.

L3a Data 송신을 tick으로 통합

- 왜: Data는 패킷을 받을 때(메시지가 든 패킷에 즉시 ack)와 앱이 메시지를 보낼 때마다 poll했다. 그래서 한 tick 안에 보낸 메시지가 메시지마다 패킷 하나로 나가고, 배칭은 재전송 때만 일어났다. tick당 일의 양도 들어오는 패킷 수에 따라 달랐다. Large tick과 같은 기준으로 맞추고, L3b의 Fragment도 이 tick에서 보낸다.
- 먼저 볼 실패: `serve_connect_message_and_reply`에서 tick 사이에 앱이 이어 보낸 Unreliable 메시지 두 개가 다음 tick에 한 패킷으로 오는지 본다. 지금은 첫 패킷에 하나만 있다.
- 수신 arm과 `out_rx` arm은 상태만 바꾸고 poll하지 않는다. `need_ack`을 지운다. tick은 보낼 메시지가 없으면 늘 ack만 담은 패킷(heartbeat)을 보내므로 따로 표시할 것이 없다.
- 잃는 것: 송신과 ack가 최대 1 tick 늦다. ack 지연이 SRTT에 들어가 Data RTO가 그만큼 커진다.
- 확인: `cargo test`, 손실 아래 `loss_check`가 L1과 같은 기준으로 통과한다.

L3b Fragment

- 별도 패킷과 `FragmentLink`로 보낸다. 조각은 거의 꽉 찬 패킷이라, Data 메시지로 실으면 조각마다 seq를 하나씩 쓰고 32칸 `ack_bits` 창이 몇 tick 만에 지나간다. 창 밖으로 밀린 패킷에 함께 실린 Ordered 메시지는 받았어도 ack되지 않아 다시 나간다. Large를 분리한 이유와 같다. Data 코덱, `Msg`, `MsgChannel`은 바뀌지 않는다.
- wire: `fragment [type=8][token: u64][group: u16][index: u8][count: u8][조각]`. 헤더 13B, 조각은 1200 - crc32 4 - 13 = 1183B 이하.
- 보내는 쪽: 따로 tick을 두지 않는다. ack와 재전송이 없어 tick마다 판단할 상태가 없다. Data tick의 `Peer::poll`에서 `data.poll` 뒤에 큐의 메시지를 모두 조각으로 내보낸다.
- 받는 쪽은 group 하나만 들고 있다. 더 새 group이 오면 하던 것을 버리고, 끝냈거나 옛 group의 조각은 버린다. 같은 `index`가 두 번 와도 세지 않는다(`loss_check`가 datagram을 복제한다). `index >= count`는 `Malformed`.
- 들어갈 때 정할 것: 조각 수 상한(KB 기준 2~4조각). Fragment의 크기 상한은 조각 수 상한 × 1183B다.
- 확인: `drop_rate` 0.3에서 완성 비율이 $(0.7)^N$ 근처($N=2$면 약 49%, $N=4$면 약 24%)이고 중복 전달이 없다. `loss_check`의 지연(10–80ms)으로 group이 뒤섞여 완성 비율이 이보다 낮게 나오면, group 여러 개를 함께 드는 sequence buffer를 넣을 이유가 된다.

L4 측정과 송신 속도 제한

- 1MiB를 보내며 재전송한 슬라이스 수, 걸린 시간, 같은 때 Ordered로 보낸 메시지의 지연, SLICE_ACK이 쓴 바이트를 잰다.
- 문제가 보이면 `LargeLink`에 송신 속도 제한(바이트 누적기)을 넣거나 SLICE_ACK을 묶고, 같은 값을 다시 잰다. 보이지 않으면 넣지 않고 잰 값만 남긴다.

## 정한 것

- `len`은 채널 바이트 전체를 센다. 패킷 계층은 채널이 무엇을 싣는지 몰라도 메시지를 끊고 배칭할 수 있다.
- msg_id는 코덱이 encode 때 payload 앞에 쓴다. 채널이 `[msg_id][payload]`를 미리 이어 붙여 두지 않는다. chat처럼 같은 `Bytes`를 여러 peer에 보내면 peer마다 payload를 복사하게 된다.
- 어느 채널이 msg_id를 갖는지는 코덱의 `has_msg_id` 하나가 channel로 정한다.
  - `Msg.msg_id`를 `Option<u16>`으로 두지 않는다. 그러면 msg_id가 있는지를 `Option`과 channel 두 곳이 말한다. `Unreliable`에 `Some`이 실리면 encode는 msg_id를 쓰고 decode는 읽지 않아 payload 앞 2바이트가 어긋난다. 받는 쪽 `Reliable`도 일어날 수 없는 `None`을 풀어야 한다.
  - 패킷 계층은 `[channel][len][바이트]`만 넘기고 채널이 바이트를 읽게 하는 방법도 있다. 그러면 코덱이 채널을 덜 알지만, 보내는 `Msg`와 받는 `Msg`의 모양이 달라진다. 채널 바이트가 정해진 필드(msg_id)로 끝나는 동안은 코덱에 둔다.
- 크기 검사는 L1에서 바꾸지 않았다(1174 하나). 채널별 검사는 L2c에서 한다.
- Large는 Data와 다른 파이프라인(`LargeLink`)으로 보낸다. 큰 블록은 용도와 대역폭이 일반 메시지와 다르고, Data 메시지로 실으면 seq 공간과 `ack_bits` 창을 같이 쓴다. 연결(소켓, token, timeout, crc)은 같이 쓴다.
  - 공유 파이프라인 위의 Large로 기준선을 먼저 재는 안도 있었으나 바로 분리했다. 그래서 L4는 분리 전후 비교가 아니라 Large를 보내는 동안의 Ordered 지연 자체를 잰다.
  - KB의 chunk 방식을 따른다. in-flight chunk는 1개이고, SLICE_ACK은 전체 비트필드를 싣는다. 보내는 쪽은 ack를 false → true 한 방향으로만 반영한다.
  - Large의 일은 모두 Data tick과 따로 도는 Large tick(`LARGE_TICK` 10ms, `Peer::poll_large`)에서 한다. 밀린 tick은 몰아서 돌지 않는다(`MissedTickBehavior::Skip`). 받는 쪽은 슬라이스를 받은 tick마다 SLICE_ACK 하나를 보낸다. 보내는 쪽은 마지막 SLICE_ACK만 들고, ack 커서가 tick마다 `ACK_BUDGET`칸 반영하고 송신 커서가 `SLICE_BUDGET`(32)칸을 보거나 보낸다. tick당 일의 양이 ack 도착 수와 상관없이 정해진다. 앱이 Large를 보내도 Data poll을 돌리지 않는다. 처음에는 SLICE마다 바로 ack하고 ack마다 다음 chunk를 poll했다.
  - Large tick을 나누기 전(Data tick 20ms를 같이 쓰고 `SLICE_BUDGET` 64), `large_check`의 손실 0.3에서 1MiB chunk 하나에 SLICE_ACK 56–61개, 재전송 337–366개였다. 0.3 손실에서 필요한 재전송 기댓값은 888 × 0.3/0.7 ≈ 380이다.
  - Large RTO는 `LargeLink`가 직접 잰다(`RttEstimator`, 150ms / 50ms / 1s, `2 × SRTT`). Large tick의 ack 반영에서 처음 ack된 슬라이스 중 한 번만 보낸 것(Karn)의 `now - last_sent` 최댓값을 tick당 하나 넣는다. 반영 시점에 재므로 tick 지연이 샘플에 들어간다. 최댓값을 쓰는 것은 Large가 드문 대량 전송이라 재전송 빈도를 낮추는 쪽을 골랐기 때문이다.
  - 초기 burst는 credit으로 한다. 보낼 chunk가 없는 Large tick마다 `SLICE_BUDGET`씩 `BURST_CAP`(128)까지 쌓고, 쉬다가 시작한 chunk의 첫 tick은 쌓인 만큼 보낸다. 보내는 중에는 tick마다 `SLICE_BUDGET`이고 남은 몫은 쌓지 않는다. 그래서 큐에 이어 있는 chunk에는 burst가 없다. 송신 커서도 credit만큼 전진한다.
- Link 사이에 공통 트레이트를 두지 않는다. 받는 것(헤더와 메시지 vs 슬라이스와 ack vs 조각), poll의 주기와 입력(Data tick과 작업 공간 vs Large tick vs poll 없음), 실패(`RetriesExceeded` vs 없음)가 달라서 트레이트가 줄이는 코드가 없다. 받는 쪽 분기는 `serve`의 `match packet`이 이미 한다.
- 앱의 `Channel`은 하나로 두고, Data 메시지 채널은 `MsgChannel`로 따로 둔다. 한 타입이 두 역할을 하면 Data 코덱이 Large에 `unreachable!`을 둬야 한다. 앱 API까지 나누면(`send_large`) UDP의 파이프라인 구조가 앱으로 새어 나온다. TCP에는 그 구분이 없다(ADR 0002).
- 이름: Link는 파이프라인, `Channel`은 앱이 고르는 전달 방식, `MsgChannel`은 Data 메시지의 채널, `Chan`은 채널 하나의 상태다.
- Fragment는 신뢰 없이 보내고, Data와 다른 패킷(`FragmentLink`)으로 Data tick에서 보낸다. 조각 하나만 잃어도 메시지 전체를 잃으므로, 나눠 쓸 수 있는 데이터는 Unreliable 메시지 여러 개로 보내는 편이 낫다. Fragment는 상한을 넘고, 나눠서는 쓸 수 없고, 다음 것이 덮어쓰는 데이터(통째로 델타 압축한 스냅샷 같은 것)를 위한 것이다.
  - 처음에는 Data 파이프라인 안의 메시지 채널(`MsgChannel::Fragment`, `Msg`에 조각 필드)로 두려 했다. 조각이 Data seq와 `ack_bits` 창을 쓰는 것이 Large와 같은 문제라 바꿨다.
  - 받는 쪽은 group 하나만 든다. sequence buffer로 group 여러 개를 함께 모으지 않는다. Fragment는 최신 데이터만 반영하는 용도라, 순서가 뒤바뀌어 늦게 온 옛 group은 완성될 수 있어도 버린다. 대가로 새 group이 조각을 잃으면 그 사이에 완성할 수 있던 옛 group도 받지 못한다(`fragment_check`의 1조각 완성 0.44, 진행 기록 L3b).

## 알고 두는 것

이번에 고치지 않는다.

- 재조립은 슬라이스를 `buf`에 복사한다. 앱에 이어진 `Bytes` 하나로 올리는 동안은 피할 수 없다.
- `LargeLink`에는 재시도 상한이 없다. 상대가 살아 있는데 ack만 오지 않으면 계속 보낸다. 죽은 상대는 peer timeout이 끊는다.
- in-flight가 1개라 큰 메시지 여러 개는 chunk 사이에 최소 1 RTT를 쉬고 하나씩 나간다.

## 진행 기록

| 단계 | 상태 | 코드 | 확인한 것 |
|---|---|---|---|
| L1 | 완료 | `8114109`(헤더, 수신 메시지 `Vec` 재사용), `0b3e2bb`(나머지 작업용 `Vec` 재사용) | `cargo test` 84개 통과, 새 clippy 경고 없음(`channel.rs`의 `Default` 경고 1개는 전부터 있다). 새 `expected_wire`가 옛 코덱에서 실패하는 것을 먼저 봤다(Unreliable에 `0, 0`, 신뢰 채널 `len`에 msg_id 빠짐). 잘린 헤더·payload 테스트는 옛 바이트로도 통과했는데, 새 형식에서는 `missing msg_id`로 `Malformed`가 나서였다. 바이트를 새 형식으로 고치고 `Malformed`의 메시지까지 확인하게 했다. 새 테스트: 신뢰 채널의 `len` 0·1은 `missing msg_id`, Unreliable의 `len` 0은 빈 메시지. 헤더 변경에서 `Msg`, `MsgKey`, `Chan`은 바뀌지 않았다. 손실 아래 `loss_check`: Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 703/1000(전체 786), 5.32초. 작업용 `Vec` 재사용: `serve`·`connect` 루프가 `msgs`(받은 메시지, `MAX_MSGS_PER_PACKET` 393으로 미리 잡음), `payloads`, `sendable`, `packets`를 한 벌 들고 peer들이 같이 쓴다. 루프가 peer를 하나씩 처리해서 한 벌이면 되고, peer마다 두면 Large 한 번에 커진 용량(약 72KB)이 peer마다 남는다. `Packet::decode(buf, &mut msgs)`, `Peer::receive(.., out)`, `Peer::poll(.., msgs, out)`, `SendAckState::send(&[Msg], .., out)`, `SendAckState::on_ack`은 `Vec` 대신 콜백. `send`는 인자 8개라 `too_many_arguments`를 허용했다. 보낸 패킷마다의 `SentPacket.msg_ids`는 그대로 둔다. 디코딩 순서(전부 디코딩한 뒤 token 확인)는 그대로다. 테스트 84개 통과, 손실 아래 `loss_check` Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 719/1000(전체 825), 5.31초 |
| L2a | 완료 | `055a6fe` | `peer.rs` 안에 `DataLink`(`recv_ack`, `send_ack`, `channels`, RTO·재시도 상수)를 두고 `Peer`에는 `addr`, `token`, `last_seen`과 위임만 남겼다. `token`은 `DataLink::poll`의 인자로 넘긴다(L2c의 `LargeLink`도 같은 token을 쓴다). `debug_span`은 `addr`을 가진 `Peer::poll`에 남겼다. ack-only 판단은 `DataLink::poll` 안에서 이번에 넣은 Data 패킷만 센다. `rto()` 접근자는 L2c에서 만든다. `cargo test` 84개 통과, 새 clippy 경고 없음. 손실 아래 `loss_check`: Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 696/1000(전체 792), 5.18초 |
| L2b | 완료 | `ea48efc` | 새 왕복 테스트가 옛 코덱에서 `unknown packet type`으로 실패하는 것을 먼저 봤다. `Packet::Slice(Slice)`, `Packet::SliceAck { token, chunk_id, received: SliceBits }`. `Slice`를 구조체로 둔 것은 L2c의 `receive_slice`가 필드를 하나씩 받으면 인자가 8개가 되어서다. `SliceBits`는 비트필드를 `Bytes`로 드러내지 않으려고 두었다. 비트 순서(슬라이스 i는 바이트 i / 8의 비트 i % 8, LSB부터)는 `SliceBits::get`과 `encode_slice_ack`(`&[bool]`을 받아 packing)만 안다. 계획에 없던 검사 하나: `(num_slices - 1) * SLICE_LEN + len > MAX_LARGE_LEN`이면 `large message too long`. 없으면 888조각에 마지막 슬라이스를 꽉 채운 1MiB+152B가 통과한다. 이 검사는 마지막이 아닌 슬라이스에도 걸리는 버그가 있었고 L2c에서 고쳤다. `serve`·`connect`의 `match packet`은 Slice·SliceAck을 버리는 분기로 컴파일만 맞췄다. 테스트 86개 통과. 새 테스트: 왕복(이어 쓴 두 패킷의 crc32 포함, 비트 순서), 경계(0B, 1181B, 1MiB 마지막 1029B 통과, `num_slices` 0·889, `slice_id == num_slices`, 1180·1182B, 1030B, 헤더 1B 모자람). 손실 아래 `loss_check`: Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 697/1000(전체 805), 5.26초 |
| L2c | 완료 | `0726139`, `8c4677a`(주석) | 먼저 `large_check`에서 1MiB `send`가 `TooLarge`로 실패하는 것을 봤다. `net::Channel::Large`, `MAX_LARGE_LEN`(`net.rs`, TCP `MAX_FRAME_LEN`이 이 값을 쓴다). Data 쪽(`packet.rs`, `ack.rs`의 `MsgKey`, `channel.rs`, `udp.rs` 테스트)은 `MsgChannel`로 바꿨다. `PeerSender::send`는 채널별 상한을 쓴다(Large 1MiB, 나머지 1174). ADR 0002를 고쳤다. `udp/large.rs`에 `LargeLink`(`ChunkSender`, `ChunkReceiver`)를 계획의 모양대로 두었다. `DataLink`는 `peer.rs`에 남겼다. RTO는 `Peer::poll`이 `data.send_ack.rto()`로 넘기므로 접근자를 따로 두지 않았다. 계획에 더한 것: (1) 받는 쪽은 chunk를 끝낸 뒤에도 `received`를 비우지 않는다. 다음 chunk의 첫 슬라이스가 올 때까지 이 값이 "바로 앞 chunk는 모두 받음" SLICE_ACK이 된다. 다음 chunk가 시작됐으면 보내는 쪽은 앞 chunk를 이미 끝낸 것이라 답하지 않는다. (2) 같은 chunk인데 `num_slices`가 첫 슬라이스와 다르면 버린다. 버퍼 밖에 쓰지 않기 위해서다. (3) 마지막 슬라이스가 오면 `buf`를 그 길이로 줄인다. 그래서 끝 길이를 따로 들지 않는다. `serve`·`connect`: Slice는 token을 확인하고 `touch`한 뒤 SLICE_ACK으로 바로 답한다. SliceAck 뒤에는 `poll`해서 다음 chunk를 내보낸다. 손실 프록시와 연결 준비는 `examples/common/mod.rs`로 빼서 `loss_check`와 `large_check`가 같이 쓴다. 처음 돌렸을 때 L2b에서 더한 전체 길이 검사가 1MiB의 마지막이 아닌 슬라이스를 모두 `large message too long`으로 버렸다(887 × 1181 + 1181 > 1MiB). 검사를 마지막 슬라이스에만 걸도록 고쳤고, 경계 테스트에 "1MiB의 마지막이 아닌 슬라이스 통과"를 더했다. `large_check`(손실 프록시: drop 0.3, dup 0.15, 10–80ms): 1MiB+1B는 `TooLarge`. 0B, 1181B, 1182B, 1MiB ×4가 7/7 보낸 순서로, 바이트 그대로 왔다. 1MiB 도착 시각은 0.99s, 2.19s, 2.91s, 3.78s(하나에 0.7–1.2초), 전체 4.3초. 테스트 86개 통과, 새 clippy 경고 없음. 손실 아래 `loss_check`: Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 701/1000(전체 809), 5.16초 |
| L2d | 완료 | `144bd93`(SLICE_ACK을 tick당 하나로), `027fa96`(Large tick 10ms), `38623eb`(Large RTO), `e56eec5`(credit burst) | Large RTO 샘플을 임시로 찍어 SRTT 111–146ms, RTO 222–292ms로 움직이는 것을 봤다(초기값 150ms에 머물지 않음). `large_check` 7/7 순서·바이트 일치. 1MiB 4개 도착 마지막 시각은 Large tick 분리 뒤 7.22s, Large RTO 뒤 12.55s로 늘었다. 최댓값 샘플로 RTO가 커져 손실 아래 복구가 늦어진 것으로 본다. 쉬다가 시작한 chunk만 credit 128을 받고 이어진 chunk는 tick당 32개인 것을 임시 출력으로 봤다. 계획의 "지연만 있을 때 재전송 0"은 재지 않았다. 테스트 86개 통과 |
| L3a | 완료 | `a5bf873` | 새 기대값(tick 사이에 보낸 두 메시지가 한 패킷)이 옛 코드에서 첫 패킷에 `reply` 하나만 와서 실패하는 것을 먼저 봤다. `serve`·`connect`의 수신 arm과 `out_rx` arm에서 poll을 지우고, `Peer::poll`·`DataLink::poll`의 `need_ack`을 지웠다. 테스트 86개 통과. 손실 아래 `loss_check`: Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 721/1000(전체 825), 5.38초. `large_check` 7/7 순서·바이트 일치(Large 경로는 바뀌지 않았다) |
| L3b | 완료 | `f02d777`(코덱), `e9cede0`(`FragmentLink`, `Channel::Fragment`, `fragment_check`) | 코덱: 왕복·경계 테스트가 옛 코덱에서 `unknown packet type`으로 실패하는 것을 먼저 봤다. `MAX_FRAGMENT_LEN` 4KiB, `FRAGMENT_LEN` 1183, `MAX_FRAGMENTS` 4(4KiB의 마지막 조각 547B). `count`가 4여도 마지막 조각을 꽉 채우면 4732B라 `fragment message too long` 검사를 둔다. `FragmentLink`(`udp/fragment.rs`): 보내는 쪽은 Data tick의 `Peer::poll`에서 `data.poll` 뒤에 큐를 모두 조각으로 내보낸다. 받는 쪽은 `Option<Assembling>` 하나만 들고, 옛 group은 버리고 새 group이 오면 바꾼다. 같은 group인데 `count`가 다르면 버린다. 끝낸 뒤에도 `received`를 두어 늦은 복제 조각을 버린다. `fragment_check`(1–4조각을 20ms마다 하나씩 250개씩): 받는 arm을 붙이기 전 0/250을 먼저 봤다. 붙인 뒤 1조각 0.44, 2조각 0.20, 3조각 0.09, 4조각 0.12, 중복 0, 깨짐 0, 4097B `TooLarge`. 기대값($0.72^N$: 0.72, 0.52, 0.37, 0.27)보다 낮다. 조립이 없는 1조각도 0.44라, 0.72와의 차이는 손실이 아니라 지연(10–80ms)으로 뒤바뀐 순서에서 더 새 group이 먼저 와 옛 group을 버린 몫이다. 최신만 반영하는 용도라 sequence buffer는 넣지 않았다(정한 것). 테스트 88개 통과. `loss_check`: Ordered 1000/1000 순서 유지, Unordered 1000/1000 한 번씩, Unreliable 중복 제외 724/1000(전체 828) |
| L4 | 완료 | `abcb105` | `large_latency_check`: 손실 프록시 아래 Ordered를 20ms마다 보내 앱 send → 서버 앱 수신 지연을 잰다. Large 없이 200개, 1MiB ×4를 Large로 보내는 동안 627개. 기준 p50 258ms·p95 627ms·max 797ms, Large 중 p50 272ms·p95 624ms·max 824ms로 차이가 없다. Ordered는 모두 도착했다. 1MiB 도착 7.13s, 10.29s, 13.37s, 16.51s. Data와 Large가 tick과 예산을 따로 쓰고, Large 송신은 tick당 `SLICE_BUDGET`·`BURST_CAP`으로 이미 제한되어 있어 바이트 누적기는 넣지 않는다. 기준 지연 자체가 큰 것은 손실 0.3에서 Ordered가 빠진 메시지의 재전송(RTO)을 기다리기 때문으로 본다(나눠 재지 않았다) |
