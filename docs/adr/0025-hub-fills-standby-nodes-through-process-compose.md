# 대기 node는 hub가 process-compose로 채우고, 구역을 넘긴 node는 다시 뜨지 않는다

Status: active

[0024](0024-zone-change-requests-use-a-private-tcp-entrance.md)처럼 구역을 넘기고 종료한 node를 supervisor가 무조건 재시작하면 총 node 수가 설정의 replica 수에 묶여 분할 횟수가 제한된다. 대신 구역을 넘겨 정상 종료한 node는 재시작하지 않고(`on_failure`), 현재 구역·대기 자리·목표 대기 수를 모두 아는 hub가 필요한 node 수를 계산해 로컬·운영에서는 `process-compose` REST API로, 컨테이너 자원 제한이 필요한 부하 시험에서는 Docker 소켓으로 모자란 만큼 띄운다.

## Considered Options

- Nomad 도입: 다중 호스트 배치에는 유리하지만([0026](0026-nomad-places-dispatched-nodes.md)) 단일 호스트에서는 배치할 대상이 없다.
- hub가 node를 자식 프로세스로 직접 실행: node 로그가 hub stdout에 섞여 프로세스별 로그·관측 분리가 깨진다.
- 운영 서버도 Docker Compose 사용: 운영 hub에 Docker 소켓(호스트 root 권한)을 노출하고 컨테이너 포트가 호스트 방화벽을 우회한다([0007](0007-vcn-game-links-gw-on-public-subnet.md)).

## Consequences

- `max_nodes`는 호스트 CPU 코어 수로 제한한다(node sim tick은 단일 스레드라 코어 초과는 처리량을 늘리지 못한다).
- `process-compose`는 완료된 replica도 수에 포함하고 축소 시 큰 번호부터 내려 활성 node를 끊을 수 있으므로, 완료된 replica를 재시작하거나 모자랄 때만 늘리고 replica 수는 줄이지 않는다.
- hub `[launcher]` 설정이 없으면 자동 보충을 끄며, 비정상 종료(`on_failure`)만 supervisor가 재시작한다.
