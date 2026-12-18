# net은 공통 인터페이스 하나와 전송별 구현으로 나눈다

Status: active

앱(gw·hub·node)은 `Event`, `PeerSender`, `PeerId`, `Channel`만 보고, 소켓 처리는 `net::tcp`와 `net::udp`에 따로 둔다. 두 소켓은 상대 관리(상대별 소켓 vs 소켓 하나), 데이터 단위(스트림 vs datagram), 신뢰성이 달라 소켓 수준에서 합치면 한쪽을 억지로 맞추게 된다. 게임 경로는 UDP만 쓰지만([0001](0001-udp-only-game-links.md)), 운영자 입구([0024](0024-zone-change-requests-use-a-private-tcp-entrance.md)) 등에서 쓰는 TCP도 같은 경계 아래 둔다.

## Considered Options

- I/O를 메시지 단위로 맞추고 신뢰 계층을 공용 단계로 얹기: 신뢰 계층을 얹을 I/O가 UDP뿐이라 추상화가 줄이는 코드가 없다.
- `trait Transport`: 전송 종류가 TCP·UDP로 닫혀 있어 내부 enum으로 충분하다.

## Consequences

- 전달 방식(`Ordered`, `Unordered`, `Unreliable`, `Large`, `Fragment`)은 채널 속성이고 크기 상한은 `PeerSender` 진입점에서 검사한다. TCP는 채널을 무시하고 모두 신뢰·순서 보장으로 보내며 수신 채널을 항상 `Ordered`로 올린다.
- 두 구현 모두 peer당 `Connected` → `Message`/`LargeAcked` → `Disconnected` 순서를 지킨다. `LargeAcked`는 상대 수신 완료를 알 수 있는 UDP만 보낸다.
- UDP는 앱이 `flush`할 때 쌓인 메시지를 묶어 즉시 보내 tick 간 추가 대기를 없애고, net tick은 재전송·heartbeat·timeout을 맡는다. sim tick이 없는 hub·gw도 타이머가 아니라 이벤트 배치 직후 즉시 flush해 hop당 추가 대기와 `ZoneOwner` 송신 지연([0010](0010-zone-handoff-at-a-future-tick.md))을 막는다. 다수 peer 브로드캐스트(`send_many`)와 엔벨로프 결합(`send_with_head`)은 소켓 task 채널 병목과 payload 재복사를 피하기 위해 `PeerSender` 경계에 둔다.
