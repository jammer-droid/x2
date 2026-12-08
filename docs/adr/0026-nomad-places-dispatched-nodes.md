# 여러 호스트의 대기 node는 Nomad batch job으로 띄운다

[0025](0025-hub-fills-standby-nodes-through-process-compose.md)처럼 몇 개가 필요한지는 hub가 정한다. 어느 호스트에서 실행할지는 Nomad가 정한다. process-compose를 호스트마다 제어하면 hub가 호스트별 CPU·메모리·포트의 빈자리까지 관리해야 하지만, Nomad의 `exec`는 그 자리에 기존 Linux 바이너리를 놓을 수 있다.

- hub는 모자란 node 하나마다 미리 등록한 parameterized batch job을 한 번 dispatch한다. service job과 달리 구역을 넘기고 정상 종료한 node가 다시 뜨지 않아 다음 node가 그 자리를 쓴다.
- hub가 다시 떠도 배치를 기다리는 node까지 중복 요청하지 않도록 접속 수 대신 아직 끝나지 않은 dispatch child를 센다. 구역은 호스트를 정할 때가 아니라 node가 hub에 붙을 때 배정한다.
- 한 호스트에서 여러 node가 지표를 내므로 Nomad가 allocation마다 포트를 예약한다. 교체 뒤에도 컨트롤러가 같은 구역별 지표를 읽도록 Prometheus는 고정 주소 대신 Nomad 서비스 목록을 쓴다.
