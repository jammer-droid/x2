# 백로그

앞으로 할 일들을 모아놓은 문서. 종료된 작업과 진행 내역은 `docs/plans/`에 있다.

- 항목마다 기능과 연관 문서를 작성한다. 연관 문서는 없으면 적지 않는다. 순서와 번호는 두지 않는다.
- 작업을 시작하면 `docs/plans/`에 계획 문서를 만들고 여기서 항목을 지운다.

| 항목 | 기능| 연관 문서|
|---|---|---|
| 메시지 protobuf 비교 | 서버를 클라우드에 올려 트래픽을 잴 수 있게 된 뒤 | [net 계획](plans/net.md)의 N3-6 (`15d8594`) |
| 연결 폴리싱 | 요청 패딩, challenge 만료, disconnect 반복 전송, 슬롯 상한, 암호화 | [연결 계획](plans/connect.md)의 "알고 두는 것" |

## 메시지 protobuf 비교

- N3-6으로 잡았다가 2026-11-28에 뺐다. 그때의 payload 형식과 protobuf를 같은 트래픽에서 비교하는 대상으로 넣는다. 지금은 메시지가 examples의 채팅 한 종류뿐이고 측정도 없어서, 넣어도 무엇이 나아졌는지 볼 수 없다.
- 그때까지 payload는 지금처럼 앱이 정한 바이트 그대로다. `net`은 `Bytes`만 나르므로 protobuf를 넣을 때도 `net`은 바뀌지 않는다.
- 비교는 메시지 payload에만 한다. crc32(4B), 패킷 헤더(17B), 메시지 헤더(3B, 신뢰 채널은 msg_id 2B 더), 제어 패킷(13B, 21B), TCP 길이 접두(4B)는 직접 만든 코덱을 유지한다. protobuf는 필드 값에 따라 길이가 달라져, 헤더에 쓰면 `MAX_MESSAGE_LEN`과 배칭 계산이 고정값으로 떨어지지 않는다.
- 무엇을 잴지, 어느 메시지로 비교할지, `protoc` 없이 어떻게 빌드할지(`prost-build`는 `protoc`가 필요한데 이 머신에는 없다)는 꺼낼 때 정한다. 뺀 N3-6 계획은 `15d8594`의 net 계획에 있다.

## 연결 폴리싱

2026-11-28 연결 계획(C1–C5)을 닫으며 옮겼다. 지금 필요한 run이 없어 미룬다.

- 요청 패딩: 지금 request(13B)가 challenge(21B)보다 작아, 위조 주소로 보낸 request가 1.6배로 반사된다. request와 response를 challenge보다 크게 채우고 서버가 크기를 검사한다.
- challenge 만료: `server_salt`에 시간이 들어가지 않아, 서버가 떠 있는 동안 이전 연결의 늦은 response가 새 연결을 `Replaced`로 끊을 수 있다. 해시 입력에 시간 구간을 넣고 지금과 바로 앞 구간만 받는다.
- disconnect 반복 전송: 지금은 shutdown에 한 번만 보내 유실되면 상대가 timeout(chat 10초)까지 기다린다. `Timeout`과 `RetriesExceeded`는 상대에게 알리지 않는다.
- 슬롯 상한: `PeerTable`에 연결 수 상한이 없다.
- 암호화(Connect Token, AEAD): 들어오면 crc32와 데이터 패킷의 token은 tag와 연결별 키로 대체된다. 4단계 왕복, 상태를 남기지 않는 challenge, `Peer` 아래는 남는다. nonce용 u64 sequence, replay window, 키를 받는 방법이 새로 필요하다. 테스트는 암호화를 끄는 모드 대신 고정 테스트 키로 같은 경로를 탄다.
