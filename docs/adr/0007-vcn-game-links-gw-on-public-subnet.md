# hub·gw·node를 단일 호스트에 두고, loopback 격리와 gw 단일 게임 진입 창구를 유지한다

Status: active

`hub`·`gw`·`node`를 단일 운영 호스트(`x2`)에 함께 둔다. `hub`(운영자 TCP `9004` 포함)와 `node`는 loopback(`127.0.0.1`)으로 격리하고, 상태 없는 `gw`의 UDP `9003` 하나만 외부 게임 진입 창구로 둔다. 관리 경로(SSH·`ship.sh`·SSH 터널 경유 운영자 TCP `9004`)와 현재 클라이언트 접속은 Tailscale 사설망을 유지한다. 공개 경로는 Connect Token·AEAD([0035](0035-unified-aead-and-stateless-connect-token-handshake.md)) 완료 뒤 호스트 내부 설정을 바꾸지 않은 채 앞단(OCI NLB 또는 별도 public `gw`)으로 연다.

## Considered Options

- 별도 public `gw` 호스트(OCI E2.1.Micro) + VCN 사설망: Micro 인스턴스의 네트워크·패킷 성능 한계에 먼저 막히고 추가 `x86_64` 빌드 타깃과 호스트 관리 비용이 든다.
- Connect Token·AEAD 도입 전 `gw` UDP `9003`을 공인 인터넷에 즉시 개방: 인증·암호화 없는 평문 UDP 창구가 외부에 노출된다.

## Consequences

- `hub` bind 주소와 `gw`·`node`가 찾는 `hub` 주소는 설정으로 받아, 추후 앞단 OCI NLB나 별도 public `gw`로 전환해도 코드 변경이 없다.
- `gw`는 `hub` 상태를 클라이언트마다 보내므로 총 송신 대역이 `gw` 호스트 인터넷 대역 상한 안에 들어야 한다([0031](0031-clients-get-game-state-in-their-interest-range-and-hub-picks-the-receivers.md)의 관심 범위 도입 배경).
- 현재 호스트 방화벽은 `gw` UDP `9003`과 관리 포트(SSH)를 공인으로 열지 않으며, 운영자 TCP `9004`는 loopback에만 바인딩한다.
