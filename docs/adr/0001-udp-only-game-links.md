# 게임 경로는 UDP만 쓴다

Status: active

클라이언트↔gw, gw↔hub, hub↔node는 모두 UDP로 통신하고, ack·재전송·순서 보장은 자체 신뢰 계층을 쓴다. 실시간 게임 서버는 메시지마다 전달 방식을 골라야 하며, 상태 스냅샷이 손실돼도 다음 스냅샷이 앞지르면 되는데 TCP는 head-of-line blocking으로 뒤 스트림 전체를 막는다. TCP는 운영자 입구([0024](0024-zone-change-requests-use-a-private-tcp-entrance.md))나 외부 HTTP처럼 게임 경로 밖에서만 쓴다.

## Consequences

- 큰 메시지 분할·재조립, 송신 제어, 연결 수립 등 TCP가 기본 제공하는 기능을 직접 구현한다([0004](0004-udp-links.md), [0005](0005-stateless-handshake.md)).
