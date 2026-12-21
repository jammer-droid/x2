# monitoring

x2 VM의 로그와 지표는 Grafana Cloud(Free)에서 확인한다.

## 구성

```
x2 VM ── Alloy ──▶ Grafana Cloud ─┬─ Loki       (로그)
                                  ├─ Prometheus (지표)
                                  └─ Grafana    (화면: <stack>.grafana.net)
```

- **Alloy**: x2에서 실행되는 로그/지표 수집기. journald의 로그와 `/proc`의 지표를 모아 Grafana Cloud로 보낸다.(outbound only, Grafana Cloud Access Policy 적용된 토큰 사용)
- **설정 파일**: `deploy/alloy/config.alloy`. `release` 브랜치에 push하면 `deploy/ship.sh`가 `deploy/hosts`의 호스트마다 설치한다. 엔드포인트 URL과 `username`은 호스트의 `/etc/x2/grafana-cloud.env`에서 환경변수로 주입한다.
- **토큰**: Alloy가 Grafana Cloud에 쓰기 작업을 할 때 쓰는 토큰이다. 쓰기 권한만 있으며, 토큰은 발급할 때 한 번만 값을 보여주기 때문에 잃어버리면 access policy에서 새로 발급해 사용한다.

## Loki: 로그

- 로그 저장소. journald의 `x2` 유닛 로그(hub, gw, node)를 받는다.
- 현재 로그는 새로운 라인이 추가될 때마다 로그를 Loki에 쓴다.
- 로그 본문에는 색인을 만들지 않고 라벨에만 만든다. 그래서 조회할 때 라벨(`{instance="x2"}`)을 꼭 지정해야 결과가 나온다.
- 라벨은 두 개다.
  - `instance`: 어느 VM인지
  - `process`: 어느 프로세스인지(hub, gw, node-0, ...). process-compose가 줄 앞에 붙인 `[hub ]`를 Alloy가 떼어 라벨로 옮긴다.

## Prometheus: 지표

- Alloy가 60초마다 값을 모아 보낸다.
- 호스트 지표(`node_*`): x2 전체의 CPU, 메모리, 디스크, 네트워크
- 프로세스 지표(`namedprocess_namegroup_*`): hub, gw, node 묶음별 CPU, 메모리, 프로세스 수. node 두 개는 한 묶음으로 센다.

## 확인하는 곳

- Grafana(`<stack>.grafana.net`) → **Explore**에서 data source를 고른다.
  - 로그: `grafanacloud-…-logs`
  - 지표: `grafanacloud-…-prom`
  - 사용량: `grafanacloud-usage`
- 로그나 지표가 들어오지 않으면 x2에서 `alloy` 서비스의 상태와 로그를 본다.

## 대시보드 올리기

운영 대시보드는 `deploy/grafana/*.json`이 원본이다. 배포와 따로 올리며, 같은 uid의 대시보드를 덮어쓴다. 화면에서 고쳤다면 JSON Model을 이 디렉터리에 다시 저장하고 커밋한 뒤 올린다.

```sh
GRAFANA=https://<stack>.grafana.net deploy/grafana/push.sh   # 전제는 스크립트 머리 주석
```

## Free 한도

- 지표: 동시에 값이 들어오는 시계열 1만 개. 시계열마다 1분에 값 1개가 기준이라, 대략 1분에 1만 개까지 보낼 수 있다.
  - PID처럼 계속 바뀌는 값을 라벨로 쓰면 시계열이 끝없이 늘어나므로 쓰지 않는다.
- 로그: 한 달 누적 50 GB. 지금 x2는 한 달에 약 0.5 GB로 예상한다.
- 보존 기간은 둘 다 14일이다.

Grafana Cloud Free의 지표 한도는 활성 시계열 10,000개이다.
한도는 최근 20분을 기준으로 활성 시계열(윈도우) 내부에 서로 다른 라벨 조합의 개수를 의미한다.

- 윈도우 안에 등장하는 서로 다른 조합: 활성 시계열 수
- 같은 조합으로 보낸 값: 몇 번 보내든 1번이다. 대신 1분 1개 주기를 넘어가면 별도 DPM으로 계산된다.
- 20분을 지나간 값: 활성 시계열에서 빠진다. 기록은 14일 동안 남는다.

## 로컬 구성

### 로컬 지표

`monitoring/` 경로에 로컬 지표 수집과 관측을 위한 프로메테우스와 그라파나 설정이 있다.

- 프로세스마다 설정 파일의 주소에서 `metrics_addr/metrics`를 연다. 
- 현재 설정은 hub `9100`, gw `9101`, node `9110-9117`이다.
- Prometheus가 1초마다 지표를 수집하고, Grafana가 `monitoring/grafana/dashboards/`의 대시보드를 그린다.
- Prometheus와 Grafana는 `process-compose up`과 따로 Docker로 띄운다.
- Grafana는 `http://127.0.0.1:3000`(로그인 없음), Prometheus는 `http://127.0.0.1:9090`이다.

```sh
docker compose -f monitoring/compose.yaml up -d   # 끌 때는 down
# or
docker-compose -f monitoring/compose.yaml up -d
curl 127.0.0.1:9100/metrics                       # hub의 지표 확인
```
