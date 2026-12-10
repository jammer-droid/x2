# 연결은 상태 없는 challenge로 4단계에 맺는다

`udp::connect`와 `udp::serve`는 request → challenge → response → accept로 연결을 맺는다. 서버는 challenge와 response 사이에 아무것도 기억하지 않는다. `server_salt`는 서버가 시작할 때 뽑은 비밀값으로 `(epoch, 보낸 주소, client_salt)`를 해시한 값이고, response가 두 salt를 모두 실어 오면 서버가 같은 계산을 다시 해서 비교한다. 그래서 응답을 받을 수 없는 주소는 연결을 맺지 못하고, 위조 request는 서버에 상태를 남기지 않는다. kb의 `udp-virtual-connection`은 response에 XOR 값만 싣고 서버가 대기 테이블에서 찾는다. 이 점이 다르다.

## Considered Options

- 대기 테이블에 challenge를 기억하기: 위조 request마다 항목이 쌓여 만료와 정리가 따로 필요하다.
- connect → accept 2단계(rnet에서 온 첫 모양): 응답을 받을 수 없는 주소에서 패킷 하나만 와도 서버에 peer가 생기고 앱이 `Connected`를 받는다.

## Consequences

- 연결은 token(`client_salt ^ server_salt`)이 가리킨다. 연결 뒤의 모든 패킷이 token을 싣고, token이 다른 패킷은 같은 주소에서 와도 버린다. 같은 주소에서 다른 token의 response가 오면 이전 연결을 `Replaced`로 끊는다. `PeerSender`도 token을 들어, 이전 연결의 sender로 보낸 메시지가 새 연결로 나가지 않는다.
- 모든 datagram 맨 앞에 crc32가 붙는다. crc32는 `PROTOCOL_ID`를 먼저 넣고 계산하고, `PROTOCOL_ID`는 싣지 않는다. 받는 쪽은 type을 읽기 전에 우리 패킷인지부터 가린다. 손상과 다른 프로토콜은 거르지만 위조는 막지 않는다.
- `Connected`는 서버가 response를 검증했을 때, 클라이언트가 accept를 받았을 때 낸다. 클라이언트만 tick마다 다시 보내고 서버는 받은 패킷에 답만 한다. 상태가 바뀌어도 다음 tick에 보내서 연결에 tick 하나가 더 든다.
- request와 response는 datagram 전체를 1024B로 0을 채워 보내고, 서버는 길이가 1024B가 아니면 버린다. 패딩 내용은 보지 않는다. 1024B는 netcode의 request와 같은 크기라 나중에 암호화와 함께 Connect Token이 이 자리를 쓸 수 있다(X2-124). 주소를 위조한 request가 그보다 큰 challenge(21B)를 끌어내지 못해 서버가 증폭기로 쓰이지 않는다. 대신 핸드셰이크 동안 클라이언트가 tick마다 다시 보내는 패킷이 1024B다.
- challenge는 만료된다. epoch는 serve가 시작한 뒤 지난 시간을 5초로 나눈 값이고, 서버는 지금 epoch로 challenge를 만들고 지금이나 바로 앞 epoch로 계산한 값과 맞는 response만 받는다. 그래서 challenge는 만든 뒤 5~10초 동안 쓸 수 있고, 이 창을 지난 이전 연결의 늦은 response는 새 연결을 `Replaced`로 끊지 못한다. `connect`는 10초 timeout까지 같은 response를 다시 보내므로 창을 더 줄이지 않는다. 더 짧으면 accept를 오래 잃은 클라이언트가 받아 주지 않을 response만 보내며 timeout까지 돈다. 같은 request라도 epoch가 바뀌면 다른 challenge가 간다.
- peer 수에 상한을 둘 수 있다. gw의 client serve는 1024이고(X2-268에서 255봇의 gw CPU가 31%라 256에서 올렸다), hub의 node·gw serve는 사설망에만 있어([0007](0007-vcn-game-links-gw-on-public-subnet.md)) 두지 않는다. 상한에 닿으면 새 주소의 response를 버리고 `responses_refused_total`로 센다. 거절 패킷은 따로 없어 막힌 클라이언트는 connect timeout으로 끝난다. 거절 패킷이 위조를 견디려면 `client_salt`를 실어야 하고 `connect`에 새 오류가 생긴다. request에는 계속 challenge로 답하고, 같은 주소의 교체와 accept 재전송은 peer 수가 늘지 않아 막지 않는다.
- 암호화는 X2-124에 있다.
