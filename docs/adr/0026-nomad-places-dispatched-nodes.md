# 여러 호스트의 대기 node는 Nomad batch job으로 띄운다

Status: deferred

여러 호스트로 확장할 때 몇 개의 node가 필요한지는 [0025](0025-hub-fills-standby-nodes-through-process-compose.md)처럼 hub가 정하고, 어느 호스트에 배치할지는 Nomad에 위임한다. hub가 호스트별 CPU·메모리·포트 빈자리를 직접 관리하는 대신, 모자란 node마다 parameterized batch job을 dispatch하면 구역을 넘기고 정상 종료한 node가 재시작되지 않고 자원을 반환한다. 현재는 단일 호스트/Docker Compose 단계라 사용하지 않고 다중 호스트 전환 시 재개한다.

## Consequences

- hub 재시작 시 중복 dispatch를 막기 위해 접속 수 대신 미완료 dispatch child 수를 센다.
- 한 호스트의 여러 node 지표는 Nomad 동적 포트 예약과 서비스 디스커버리로 Prometheus가 수집한다.
