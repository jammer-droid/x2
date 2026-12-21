# 구역 배치를 바꾸는 요청은 hub의 사설 TCP 입구에서만 받는다

Status: amended by 0025

게임 클라이언트와 운영자를 구분할 인증이 없고 gw는 payload를 풀지 않으므로([0012](0012-client-spawn-hub-owns-id-and-client.md)), [0020](0020-zone-layout-changes-at-one-tick-and-new-zones-take-new-nodes.md)의 클라이언트 경유 `Split`/`Merge` 요청을 폐기한다. hub는 게임 경로 밖의 사설 TCP 입구(운영 환경은 loopback + Tailscale SSH 터널, 부하 시험은 로컬 전용)로 들어온 `Split`/`Merge`/`Replace`만 처리하고, 거절 사유는 `RequestRejected`로 회신하며 접속·변경 시 `ZoneLayout`을 내려보낸다.

함께 [0010](0010-zone-handoff-at-a-future-tick.md)·[0020](0020-zone-layout-changes-at-one-tick-and-new-zones-take-new-nodes.md)의 구역 번호별 node 설정과 join 기반 교체를 폐기하고 **대기 node 동적 배정**으로 바꾼다. node는 구역 번호 없이 `Join`해 대기하고, hub가 소유 node 없는 구역이나 `Split`/`Merge`/`Replace`로 생길 구역에 대기 node를 배정한다. 필요한 대기 node가 모자라면 요청을 거절해 반쪽짜리 배치를 만들지 않는다.

구역을 넘기고 종료한 node를 채우는 방식은 [0025](0025-hub-fills-standby-nodes-through-process-compose.md)로 대체됐다.

## Consequences

- 운영 제어는 게임 경로 밖이라 UDP heartbeat 없이 [0002](0002-net-common-interface.md)의 TCP frame을 쓴다.
- 구역 번호별 node 설정 파일이 없어져 어느 대기 node나 임의 구역을 맡을 수 있고, hub 재시작 시 변경된 구역 배치는 버리고 초기 설정 배치부터 시작한다.
