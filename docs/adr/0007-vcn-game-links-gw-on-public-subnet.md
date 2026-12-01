# 게임 경로는 VCN 사설망으로 잇고, gw만 public 서브넷에 둔다

hub와 node는 `private-subnet`(`10.0.1.0/24`)의 공인 IP 없는 VM에서 돈다. gw는 E2.1.Micro 한 대에 따로 두고, 이 VM은 `public-subnet`(`10.0.0.0/24`)에서 공인 IP를 받는다. 클라이언트는 gw에만 붙는다. gw↔hub와 node↔hub는 VCN 사설 주소로 주고받고, hub는 VCN DNS 이름(`x2.private.slopcannon.oraclevcn.com`)으로 찾는다. Tailscale은 관리 경로(SSH, CI 배포, `process-compose attach`)와 공개 전 개발 클라이언트 접속에만 쓴다.

gw는 상태와 게임 로직이 없고 hub 주소 하나만 안다. 그래서 인터넷에 닿는 자리를 gw 하나로 좁힐 수 있고, 사설망의 hub와 node는 밖에서 닿을 길이 없다. gw는 payload를 풀지 않고 넘기기만 해서 1/8 OCPU Micro에서도 돈다. A1은 PAYG 무료 구간을 이미 다 썼다.

## Considered Options

- 호스트끼리 Tailscale로 잇기: grant만 더하면 되지만, 게임 패킷이 WireGuard로 한 번 더 감싸지고 MTU가 줄어 tick 지연 측정이 왜곡된다. tailscaled나 DERP 장애가 게임 경로를 끊고, 사설 IP 직통인지 NAT를 도는지는 Tailscale이 고른다.
- A1의 gw 앞에 OCI NLB(Always Free 1개): Micro의 인터넷 50 Mbps 상한이 없다. 지금은 검증 규모라 설정이 적은 Micro를 택했고, Micro가 상한에 닿으면 다시 연다.
- Micro에서 UDP 프록시가 여러 gw로 나눠 보내기: 홉이 하나 늘고, 토큰 기준으로 나눌 때만 NLB의 해시보다 낫다.

## Consequences

- `private-sl` Ingress에 `10.0.0.0/24`에서 오는 UDP 9002(gw→hub)를 연다. node를 다른 호스트에 둘 때는 `10.0.1.0/24`에서 오는 UDP 9001(node→hub)도 연다. x2의 iptables도 같은 포트를 연다. OCI Ubuntu 이미지는 22번 외의 새 연결을 `REJECT`하고, Tailscale의 `ts-input` 예외는 `tailscale0`으로 들어온 것에만 적용된다.
- `public-subnet`은 `public-rt`(`0.0.0.0/0 → igw`)를 쓴다. `public-sl` Ingress UDP 9003은 공개 전 보안 조건(슬롯 상한, 요청 패딩, Connect Token)이 생길 때까지 테스터 IP/32만 연다.
- hub의 bind 주소와 gw·node가 찾는 hub 주소를 설정으로 받는다. 지금의 `127.0.0.1` 상수로는 VM을 넘지 못한다.
- gw는 hub에서 받은 payload를 클라이언트마다 따로 보낸다(`src/bin/gw.rs`의 `run`). 그래서 클라이언트 쪽 송신 전체가 Micro의 인터넷 대역 50 Mbps 안에 들어가야 한다. hub→gw는 사설 IP끼리라 480 Mbps 구간이다(OCI Always Free Resources 문서).
- Micro는 x86_64라 CI가 두 번째 타깃을 빌드한다.
- Micro는 한 대만 쓴다. Quota 정책 `free-tier-guard`에 Micro 1대를 연다. 부트 볼륨은 약 150 / 200 GB가 된다.
