# 게임 경로는 VCN 사설망으로 잇고, gw만 public 서브넷에 둔다

Status: active

hub와 node는 공인 IP 없는 VCN 사설 서브넷에서 돌고, 상태와 게임 로직이 없는 gw만 public 서브넷에 둔다. 클라이언트는 gw에만 붙고, gw↔hub와 node↔hub는 VCN 사설망으로 통신한다. Tailscale은 SSH·CI 배포·관리 경로에만 쓴다. 인터넷 노출 지점을 상태 없는 gw 하나로 좁혀 hub·node를 외부에서 격리하기 위함이다.

## Considered Options

- 호스트 간 게임 경로를 Tailscale로 연결: WireGuard 캡슐화와 MTU 축소·DERP 경유 가능성이 tick 지연 측정을 왜곡한다.
- gw 앞에 OCI NLB 배치: 소규모 검증 단계에서는 설정이 적은 단일 public gw가 단순하다. 대역폭 상한에 닿으면 다시 연다.

## Consequences

- 사설 서브넷 보안 목록과 호스트 방화벽은 VCN 내부의 gw→hub, node→hub UDP 포트만 연다.
- hub bind 주소와 gw·node가 찾는 hub 주소는 하드코딩하지 않고 설정으로 받는다.
- gw는 hub 상태를 클라이언트마다 보내므로, 클라이언트 총 송신 대역이 gw VM 인터넷 대역 상한 안에 들어야 한다([0031](0031-clients-get-game-state-in-their-interest-range-and-hub-picks-the-receivers.md)의 관심 범위 도입 배경).
