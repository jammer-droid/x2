# 연결은 상태 없는 challenge로 4단계에 맺는다

Status: amended by 0035

`udp::connect`와 `udp::serve`는 request → challenge → response → accept 4단계로 연결을 맺고, 서버는 challenge와 response 사이에 상태를 저장하지 않는다. 서버는 시작 비밀값과 `(epoch, 송신 주소, client_salt)` 해시로 `server_salt`를 계산해 response에서 재검증한다. 그래서 응답을 받을 수 없는 위조 주소는 연결을 맺지 못하고 서버 메모리도 소모하지 않는다.

## Considered Options

- 서버 대기 테이블에 challenge 보관: 위조 request마다 항목이 쌓여 만료·정리 로직과 메모리 공격 면이 생긴다.
- connect → accept 2단계: 위조 주소 패킷 하나로 서버에 peer가 생성된다.

## Consequences

- 연결 후 모든 datagram은 `PROTOCOL_ID`를 포함한 crc32와 연결 token(`client_salt ^ server_salt`)을 검사해 손상·타 프로토콜·이전 연결 패킷을 거른다.
- request·response는 challenge보다 큰 고정 크기 패딩을 요구해 UDP 증폭 공격을 막는다.
- challenge는 epoch 단위로 만료돼 과거 연결의 늦은 response가 새 연결을 끊지 못한다.
- 공개 노출되는 gw client serve는 peer 수 상한을 두고 초과 response를 조용히 버린다(사설망의 hub serve는 상한 없음, [0007](0007-vcn-game-links-gw-on-public-subnet.md)).
