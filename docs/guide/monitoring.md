# monitoring

x2 VM의 로그와 지표는 Grafana Cloud(Free)에 모아서 본다.

## 구성

```
x2 VM ── Alloy ──▶ Grafana Cloud ─┬─ Loki       (로그)
                                  ├─ Prometheus (지표)
                                  └─ Grafana    (화면: x2.grafana.net)
```

- **Alloy**: x2에서 도는 수집 에이전트. journald의 로그와 `/proc`의 지표를 모아 Grafana Cloud로 보낸다. 밖으로 보내기만 하므로 x2에 새로 연 포트는 없다.
- **토큰**: Alloy가 보낼 때 쓰는 비밀번호. 쓰기 권한만 있어서, 새어도 데이터를 읽을 수는 없다. 원본은 x2의 `/etc/x2/grafana-cloud-token`에 있다.
- **설정 파일**: `deploy/alloy/config.alloy`. `release` 브랜치에 push하면 `deploy/ship.sh`가 x2에 설치한다.

## Loki: 로그

- 로그 저장소. journald의 `x2` 유닛 로그(hub, gw, node)를 받는다.
- 로그 본문에는 색인을 만들지 않고 라벨에만 만든다. 그래서 조회할 때 라벨(`{instance="x2"}`)을 꼭 지정해야 결과가 나온다.
- 라벨은 두 개다.
  - `instance`: 어느 VM인지
  - `process`: 어느 프로세스인지(hub, gw, node-0, ...). process-compose가 줄 앞에 붙인 `[hub ]`를 Alloy가 떼어 라벨로 옮긴다.

## Prometheus: 지표

- 숫자 시계열 저장소. Alloy가 60초마다 값을 모아 보낸다.
- 호스트 지표(`node_*`): x2 전체의 CPU, 메모리, 디스크, 네트워크
- 프로세스 지표(`namedprocess_namegroup_*`): hub, gw, node 묶음별 CPU, 메모리, 프로세스 수. node 두 개는 한 묶음으로 센다.

## 확인하는 곳

- Grafana(`x2.grafana.net`) → **Explore**에서 data source를 고른다.
  - 로그: `grafanacloud-…-logs`
  - 지표: `grafanacloud-…-prom`
  - 사용량: `grafanacloud-usage`
- 로그나 지표가 들어오지 않으면 x2에서 `alloy` 서비스의 상태와 로그를 본다.

## Free 한도

- 지표: 동시에 값이 들어오는 시계열 1만 개. 시계열마다 1분에 값 1개가 기준이라, 대략 1분에 1만 개까지 보낼 수 있다. 지금 x2는 약 600개다.
  - PID처럼 계속 바뀌는 값을 라벨로 쓰면 시계열이 끝없이 늘어나므로 쓰지 않는다.
- 로그: 한 달 누적 50 GB. 지금 x2는 한 달에 약 0.5 GB로 예상한다.
- 보존 기간은 둘 다 14일이다.
