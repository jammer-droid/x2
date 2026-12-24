# UDP 연결 수립

서버는 `request → challenge → response → accept` 순서로 주소에 응답할 수 있는 상대인지 확인한다. 요청만으로 peer를 만들거나 challenge를 보관하면 위조 주소마다 서버 메모리와 정리 비용이 든다. 따라서 서버 시작 비밀값과 epoch·송신 주소·`client_salt`로 `server_salt`를 계산하고 응답이 왔을 때 다시 검증한다.

## 검증과 한계

- `request`와 `response`는 각각 서버가 돌려보내는 패킷보다 길도록 고정 크기로 채워 트래픽 증폭을 막는다. 서버는 현재 또는 직전 epoch의 challenge만 인정해 오래된 응답이 새 연결을 끊지 못하게 한다.
- 모든 datagram은 전송하지 않는 `PROTOCOL_ID`를 포함해 CRC32를 계산한다. 연결 후에는 연결별 token(`client_salt ^ server_salt`)도 확인해 손상·다른 프로토콜·이전 연결의 패킷을 거른다.
- gw는 클라이언트 peer 수에 상한을 두고 초과하는 신규 연결 응답을 조용히 버린다. 사설망의 hub에는 이 상한이 없다.

이 검사는 사용자 인증이나 암호화를 제공하지 않는다. [운영 접속](../deployment.md)은 사설망에 제한한다.

## 재접속과 종료

같은 주소에서 같은 token으로 응답하면 accept를 다시 보내고, 새 token이면 기존 연결을 교체한다. 유휴 연결은 heartbeat로 유지하되 유효한 패킷 없이 timeout을 넘기면 끊는다. 종료 통지는 수신 확인을 기다리지 않으므로 반복 송신해 상대가 timeout까지 기다릴 가능성을 줄인다.
