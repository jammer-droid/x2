# net은 공통 인터페이스 하나와 전송별 구현으로 나눈다

앱(gw·hub·node)은 `Event`, `PeerSender::send(Channel, Bytes)`, `PeerId`, `Channel`만 보고, 소켓을 다루는 코드는 `net::tcp`와 `net::udp`에 따로 둔다. 두 소켓은 상대 관리(상대마다 소켓 vs 소켓 하나), 데이터 단위(스트림 vs datagram), 신뢰성이 달라서 소켓 수준에서 합치면 한쪽을 억지로 맞추게 된다. Mirror의 `Transport`와 같은 방식이다. 게임 경로에 TCP 상대는 아직 없지만([0001](0001-udp-only-game-links.md)), rnet에서 검증한 TCP 코드를 같은 경계 아래 둔다.

## Considered Options

- I/O를 메시지 단위로 맞추고 신뢰 계층을 공용 단계로 얹기(Unity Transport): 신뢰 계층을 얹을 I/O가 UDP 하나뿐이라 단계 추상화가 지우는 코드가 없다.
- `trait Transport`: 전송 종류가 TCP·UDP로 닫혀 있어 `PeerSender` 내부 enum으로 충분하다. 바깥에서 전송을 추가해야 할 때 다시 본다.
- 구간 목록을 커널에 넘기는 송신: 작은 메시지 묶음에서 구간 수가 메시지 수의 두 배가 되어 손해일 수 있다.

## Consequences

- 메시지 최대 크기는 채널이 정하고 `PeerSender::send`에서 검사한다. `Large`는 `MAX_LARGE_LEN`(1MiB), `Fragment`는 `MAX_FRAGMENT_LEN`(4KiB), 나머지는 `MAX_MESSAGE_LEN`(1174)이다. 전송마다 따로 검사하면 같은 `send`가 전송에 따라 소켓 task 안에서 조용히 실패한다. TCP의 frame 상한 `MAX_FRAME_LEN`은 `MAX_LARGE_LEN`과 같은 값으로 둔다.
- peer마다 `Connected` 1번 → `Message`·`LargeAcked` 0번 이상 → `Disconnected` 1번 순서를 두 `serve`가 모두 지킨다. shutdown으로 끝날 때도 남은 peer마다 `Disconnected`를 보낸다.
- `LargeAcked`는 그 peer에 `Large`로 보낸 메시지 하나를 상대가 모두 받았다는 뜻이고, 보낸 순서대로 온다. UDP만 보낸다. TCP는 상대가 받았는지 알 수 없다.
- `Disconnected`는 이쪽이 그 peer를 더 이상 연결로 보지 않는다는 뜻이고, 상대가 그 사실을 안다는 보장은 없다. TCP는 소켓을 닫아 FIN이 간다. UDP는 상대의 disconnect가 아닌 이유(shutdown, timeout, 재시도 한도)로 끊을 때 disconnect 패킷을 10번 연달아 보내고, 모두 유실되면 상대는 자기 timeout으로 알게 된다.
- 전달 방식은 채널의 속성이다. 앱은 메시지마다 `Channel { Ordered, Unordered, Unreliable, Large, Fragment }` 중 하나를 고르고, 신뢰와 순서는 그 채널이 정한다. `Large`는 큰 메시지를 위한 신뢰·순서 채널이고, `Fragment`는 한 패킷을 넘는 비신뢰 메시지 채널이다. UDP는 둘을 Data와 다른 파이프라인으로 나눠 보내지만 앱은 그 구분을 모른다.
- TCP는 `Channel`을 무시한다. 다섯 채널 모두 신뢰·순서 보장으로 보낸다. `Ordered`보다 약한 보장을 요청해도 더 강하게 보내는 것이라 계약을 어기지 않는다.
- 받는 쪽은 `Event::Message`의 `channel`로 보낸 쪽이 고른 채널을 안다. gw는 이 값으로 hub의 메시지를 같은 채널로 클라이언트에게 넘겨, 클라이언트까지 다섯 채널이 모두 이어진다. TCP frame에는 채널이 없어 TCP는 늘 `Ordered`를 올린다. 그래서 TCP로 받은 `MAX_MESSAGE_LEN`보다 큰 메시지를 UDP로 넘기면 `TooLarge`가 난다.
- 송신 시점은 앱이 `PeerSender::flush`로 정한다. 앱이 tick을 마치며 flush하면 UDP는 그 사이 `send`한 메시지를 바로 패킷으로 묶어 보낸다. 메시지마다 보내지 않아서 묶임이 유지되고, net tick을 기다리지 않아서 구간마다 최대 한 tick씩 쌓이던 대기가 없다. net tick은 재전송, heartbeat, timeout과 flush하지 않은 메시지를 맡는다. TCP는 `send`가 바로 쓰므로 flush에 할 일이 없다.
- flush는 마지막으로 그 peer의 패킷을 만든 뒤 Data 채널(`Ordered`, `Unordered`, `Unreliable`)이나 `Fragment`에 새 메시지가 들어온 peer에만 패킷을 만든다. 새 메시지가 없으면 ack 전용 패킷도 보내지 않으므로, 앱은 누구에게 보냈는지 기억하지 않고 모든 peer에 flush한다. `Large`는 따로 도는 주기에만 나가서 새 메시지로 치지 않는다.
- sim tick이 없는 hub와 gw는 이벤트 흐름 하나가 깨우면 그 흐름에 쌓인 이벤트를 `MAX_EVENT_BATCH`(1024)까지 처리한 뒤 모든 peer에 flush한다. 타이머에서 flush하면 hop마다 최대 한 주기의 대기가 붙고, 소유를 바꾸는 tick 번호의 여유([0010](0010-zone-handoff-at-a-future-tick.md))가 `ZoneOwner`가 정해진 즉시 떠난다는 전제로 잡혀 있어 쓰지 않는다. 상한은 패킷 하나에 실리는 메시지 수(393)보다 커서 패킷 하나의 묶음이 두 번의 flush로 갈리지 않는다.
- 메시지 하나를 바로 보낼 때는 `PeerSender::send_now`를 쓴다. send와 flush를 net에 메시지 하나로 넘겨, UDP는 net 채널을 한 번만 거친다. 서버에서는 대기가 측정값에 섞이는 메시지(`TimeSync`, `TimeSyncReply`, `Probe`와 그 회신)에만 쓴다.
- 같은 메시지 묶음을 여러 peer에 보낼 때는 `PeerSender::send_many`로 묶음을 한 번에 넘긴다. UDP는 peer 하나에 net 채널을 메시지 수가 아니라 한 번만 거치고, 묶음은 peer들이 같이 쓴다. gw가 hub의 메시지를 클라이언트 수만큼 메시지마다 넘기자, 봇 100개에서 소켓 task가 꺼내는 속도를 넘어 송신 채널에 755만 개가 쌓였다(X2-237). 크기 상한은 메시지마다 검사하고, 하나라도 넘으면 아무것도 넘기지 않는다.
- 받은 payload를 엔벨로프(`FromClient`, `ToClient`, `EntityState`)로 감쌀 때는 `PeerSender::send_with_head`로 머리와 payload를 따로 넘긴다. 받는 쪽에는 둘을 이어 붙인 메시지 하나로 가고, 크기 상한은 둘의 합으로 검사한다. UDP Data 채널은 신뢰 채널이 재전송하려고 보관할 때도 둘을 따로 들고 패킷을 조립할 때 차례로 써서, payload를 엔벨로프에 다시 쓰는 복사가 없다. 패킷은 한 덩어리로 만들어 소켓 호출 하나로 보낸다. 메시지를 한 덩어리로만 보내는 `Large`, `Fragment`와 TCP는 둘을 이어 붙여 넘긴다. 게임 경로의 엔벨로프는 Data 채널로 가서 이 복사는 드물다.
