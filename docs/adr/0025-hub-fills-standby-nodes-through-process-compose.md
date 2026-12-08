# 대기 node는 hub가 process-compose로 채우고, 구역을 넘긴 node는 다시 뜨지 않는다

0024는 구역을 넘기고 끝난 node를 supervisor가 다시 띄워 대기 node로 돌린다. 그러면 node 수가 설정의 replica 수로 고정되고, 분할할 수 있는 횟수도 거기에 묶인다. 대신 hub가 바라는 node 프로세스 수를 정하고, 같은 호스트의 process-compose에 REST로 모자란 만큼 띄우게 한다. 구역을 넘긴 node는 `on_failure`라 다시 뜨지 않는다.

- 바라는 수는 구역을 맡은 node, 대기 node를 기다리는 자리(생길 구역, 소유 node가 없는 구역), 대기 node 목표(`standby`)의 합이고 `max_nodes`를 넘지 않는다. 대기 node와 자리를 아는 곳이 hub뿐이라 판단을 hub에 둔다. hub의 부하가 문제가 되면 운영자 입구에서 `ZoneLayout`을 받는 프로세스로 옮긴다.
- process-compose(v1.124.0)는 Completed로 끝난 replica도 replica 수에 센다. hub는 Completed인 node replica를 같은 이름으로 다시 시작하고, 모자랄 때만 replica 수를 늘린다. replica 목록이 `max_nodes`를 넘지 않는다.
- replica 수는 줄이지 않는다. process-compose는 번호가 큰 replica부터 지워 구역을 맡은 node를 내릴 수 있다. node는 구역을 넘기고 스스로 끝난다.
- `max_nodes`는 호스트의 코어 수로 정한다. node의 sim tick은 스레드 하나에서 돌아, 코어보다 많은 node는 처리량을 늘리지 못한다.

## Considered Options

- Nomad: 여러 호스트 가운데 node를 놓을 곳을 고를 때 값을 한다. 호스트가 하나라 고를 곳이 없고, service job은 0으로 끝난 task도 다시 띄워 node를 dispatch job으로 내야 한다. 언제 몇 개를 띄울지는 그때도 hub가 정한다. 호스트가 늘면 hub가 process-compose 대신 Nomad에 요청한다.
- hub가 node를 자식 프로세스로 직접 실행: HTTP와 토큰이 없지만, node 로그가 hub의 stdout으로 나가 journald와 Grafana에서 어느 node의 줄인지 가를 수 없다.
- 서버도 부하 시험 환경처럼 Docker compose: hub가 Docker 소켓, 곧 호스트 root 권한을 쥐고, 컨테이너에 연 포트는 호스트 iptables를 거치지 않는다(0007).
- 대기 node를 고정 개수로 띄워 두기(0024): 분할할 수 있는 횟수가 replica 수에 묶인다.

## Consequences

- hub 설정의 `[launcher]`에 방식(`mode`), `standby`, `max_nodes`를 둔다. 없으면 hub는 node를 띄우지 않는다. 로컬과 운영은 process-compose를 쓴다.
- 부하 시험 환경은 node마다 자원 한도를 걸기 위해 컨테이너를 나눈다. hub는 Docker 소켓으로 compose가 미리 만든 node 중 멈춘 것만 시작한다. 소켓은 VM의 root 권한과 같아 부하 시험 환경의 hub에만 마운트한다.
- 운영 환경의 hub는 process-compose와 같은 토큰 파일(`PC_API_TOKEN_PATH`)을 읽는다. hub는 process-compose의 자식이라 같은 환경 변수를 받는다.
- node의 재시작은 세 환경 모두 `on_failure`다. hub를 잃고 0이 아닌 코드로 끝난 node만 다시 뜬다.
- 로컬에서 새로 늘린 replica는 번호별 설정 파일(`config/node-N.toml`)이 없어 기본 설정으로 돌고 지표를 열지 않는다.
- 요청이 실패하면 로그만 남기고, 바라는 수가 다시 바뀔 때 다시 맞춘다.
