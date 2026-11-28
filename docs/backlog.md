# 백로그

앞으로 할 일들을 모아놓은 문서. 종료된 작업과 진행 내역은 `docs/plans/`에 있다.

- 항목마다 기능과 연관 문서를 작성한다. 연관 문서는 없으면 적지 않는다. 순서와 번호는 두지 않는다.
- 작업을 시작하면 `docs/plans/`에 계획 문서를 만들고 여기서 항목을 지운다.

| 항목 | 기능| 연관 문서|
|---|---|---|
| 메시지 protobuf 비교 | 서버를 클라우드에 올려 트래픽을 잴 수 있게 된 뒤 | [net 계획](plans/net.md)의 N3-6 (`15d8594`) |
| 대용량 채널 | [채널 구조 개편 계획](plans/channel.md)이 끝나 지금 시작할 수 있다. 메시지 하나를 여러 패킷으로 나눠 보내고 받는 쪽에서 다시 잇는다 | [채널 계획](plans/channel.md) |
| 채널별 메시지 헤더 | 대용량 채널 뒤. `msg_id`를 공통 메시지 헤더에서 채널 쪽으로 옮긴다 | [채널 계획](plans/channel.md), [net 계획](plans/net.md)의 N3-5 |
| 연결 폴리싱 | 요청 패딩, challenge 만료, disconnect 반복 전송, 슬롯 상한, 암호화 | [연결 계획](plans/connect.md)의 "알고 두는 것" |

## 메시지 protobuf 비교

- N3-6으로 잡았다가 2026-11-28에 뺐다. 그때의 payload 형식과 protobuf를 같은 트래픽에서 비교하는 대상으로 넣는다. 지금은 메시지가 examples의 채팅 한 종류뿐이고 측정도 없어서, 넣어도 무엇이 나아졌는지 볼 수 없다.
- 그때까지 payload는 지금처럼 앱이 정한 바이트 그대로다. `net`은 `Bytes`만 나르므로 protobuf를 넣을 때도 `net`은 바뀌지 않는다.
- 비교는 메시지 payload에만 한다. crc32(4B), 패킷 헤더(17B), 메시지 헤더(5B), 제어 패킷(13B, 21B), TCP 길이 접두(4B)는 직접 만든 코덱을 유지한다. protobuf는 필드 값에 따라 길이가 달라져, 헤더에 쓰면 `MAX_MESSAGE_LEN`과 배칭 계산이 고정값으로 떨어지지 않는다.
- 무엇을 잴지, 어느 메시지로 비교할지, `protoc` 없이 어떻게 빌드할지(`prost-build`는 `protoc`가 필요한데 이 머신에는 없다)는 꺼낼 때 정한다. 뺀 N3-6 계획은 `15d8594`의 net 계획에 있다.

## 연결 폴리싱

2026-11-28 연결 계획(C1–C5)을 닫으며 옮겼다. 지금 필요한 run이 없어 미룬다.

- 요청 패딩: 지금 request(13B)가 challenge(21B)보다 작아, 위조 주소로 보낸 request가 1.6배로 반사된다. request와 response를 challenge보다 크게 채우고 서버가 크기를 검사한다.
- challenge 만료: `server_salt`에 시간이 들어가지 않아, 서버가 떠 있는 동안 이전 연결의 늦은 response가 새 연결을 `Replaced`로 끊을 수 있다. 해시 입력에 시간 구간을 넣고 지금과 바로 앞 구간만 받는다.
- disconnect 반복 전송: 지금은 shutdown에 한 번만 보내 유실되면 상대가 timeout(chat 10초)까지 기다린다. `Timeout`과 `RetriesExceeded`는 상대에게 알리지 않는다.
- 슬롯 상한: `PeerTable`에 연결 수 상한이 없다.
- 암호화(Connect Token, AEAD): 들어오면 crc32와 데이터 패킷의 token은 tag와 연결별 키로 대체된다. 4단계 왕복, 상태를 남기지 않는 challenge, `Peer` 아래는 남는다. nonce용 u64 sequence, replay window, 키를 받는 방법이 새로 필요하다. 테스트는 암호화를 끄는 모드 대신 고정 테스트 키로 같은 경로를 탄다.

## 대용량 채널

2026-11-28에 채널 구조 개편에서 나눴다. 시작할 때 `docs/plans/`에 계획을 따로 쓴다.

- 메시지 하나를 여러 패킷으로 나눠 보내고 받는 쪽에서 다시 잇는다. 지금은 `PeerSender::send`가 `MAX_MESSAGE_LEN`(1174)을 넘는 메시지를 `TooLarge`로 거절한다.
- `Chan`에 처음으로 모양이 다른 variant가 들어온다. 채널 구조 개편에서 정한 enum과 variant 모양이 맞는지 여기서 드러난다.
- 조각 하나를 신뢰 메시지 하나로 싣는다. 조각별 ack와 재전송은 패킷 계층과 채널의 것을 그대로 쓰고, 순서는 수신 창(hold)이 맞춘다. kb의 청크 방식이 따로 만드는 슬라이스 ack와 재조립 버퍼 여럿이 필요 없다.
- 끝 표시는 길이로 한다. 조각 길이의 상한보다 짧은 조각이 마지막이고, 길이가 딱 나누어떨어지면 빈 조각을 하나 더 보낸다. 조각 정보를 따로 실을지는 채널별 메시지 헤더와 함께 본다.
- 상한은 TCP의 `MAX_FRAME_LEN`(1MiB)과 같게 둔다. TCP는 `Channel`을 무시하므로, 상한이 다르면 같은 `send`가 전송에 따라 달리 실패한다. `PeerSender::send`의 크기 검사가 채널별이 되고, ADR 0002의 "메시지 최대 크기는 `MAX_MESSAGE_LEN` 하나"를 고친다.
- 처음에는 모든 조각을 한 번에 내보낸다. `serve`는 앱이 `send`하면 바로 `poll`하므로, 1MiB는 그 자리에서 894개(1174B × 893 + 194B)로 나간다. 1MiB를 보내며 재전송 수, 걸린 시간, 같은 때 Ordered로 보낸 메시지의 지연을 재고, 문제가 보이면 송신 속도 제한(바이트 누적기)을 넣는다.
- 채널을 더할 때 고칠 곳(`Channel` variant, `new_all`, `encode_channel`, `decode_channel`)을 직접 고쳐 보고, 부담이 보이면 `Channel::ALL`과 `#[repr(u8)]`로 모은다.
- `RecvWindow`의 u16 한계(ack 없는 메시지 32768개)에 1MiB 메시지 37개로 닿는다. [채널 계획](plans/channel.md)의 "알고 두는 것"에 있다.

## 채널별 메시지 헤더

2026-11-28에 채널 구조 개편에서 나눴다. wire가 바뀌는 단계라 대용량 채널 뒤에 따로 둔다.

- 공통으로 고정하는 것과 채널이 정하는 것
  - 패킷 헤더는 고정이다. 패킷 하나에 여러 채널의 메시지가 같이 실린다.
  - 메시지의 `[channel][len]`도 고정이다. 패킷 계층이 어느 채널로 넘길지, 어디서 끊을지 알아야 한다.
  - 그 뒤의 바이트는 채널이 정한다.

  ```text
  지금:   [channel][msg_id][len][payload]
  바꾸면: [channel][len][채널이 정한 바이트]
            Unreliable:  [payload]
            Reliable:    [msg_id][payload]
            Large:       [msg_id][조각 정보][조각]
  ```

  지금 Unreliable은 받는 쪽이 보지 않는 `msg_id` 2바이트를 메시지마다 싣는다. 옮기면 그 메시지 헤더가 5바이트에서 3바이트가 된다.
- 패킷 계층이 ack를 알려 줄 때 쓰는 값(`MsgKey`)은 wire의 `msg_id`가 아니라 채널이 내놓은 값이 된다.
- 메시지 크기 상한이 채널마다 달라진다(Unreliable 1176, Reliable 1174). 대용량 채널에서 크기 검사가 채널별이 되므로, Unreliable에 2바이트를 더 줄지 그때 정한다.
