## 부하 테스트 환경

hub, gw, node, 컨트롤러를 프로세스마다 Linux 컨테이너로 실행한다.

- 바이너리는 `cargo zigbuild`로 만든 `target/aarch64-unknown-linux-gnu/release`를 컨테이너에 마운트한다. 처음 한 번 `rustup target add aarch64-unknown-linux-gnu`.
- 설정은 `loadtest/config/`에 있다. bind는 `0.0.0.0`, 붙는 주소의 호스트 이름은 compose 서비스 이름이다.
- 같은 compose에서 Prometheus(`loadtest/prometheus.yml`)와 Grafana가 뜬다. 주소는 로컬 지표와 같다(`docs/guide/monitoring.md`). `monitoring/compose.yaml`과 포트가 겹쳐 하나씩 띄운다.
- 호스트의 Unity 클라이언트와 봇 발생기는 `<VM 주소>:9003`으로 연결된다. VM 주소는 `colima start --network-address`로 띄운 VM의 `colima list` ADDRESS다.
- [분할]과 [병합]은 게임 주소 대신 hub의 TCP 관리자용 경로를 쓴다. [병합]은 합칠 두 구역의 줄에서 차례로 누른다. compose는 이 포트를 루프백에만 열며, Unity의 Operator Host와 Operator Port 기본값은 `127.0.0.1`, `9004`다.
- gw는 로컬 실행과 같은 맵(`config/map.bin`)을 보낸다. hub는 기본으로 `config/spawns.bin`을 읽는다. `batch_check`가 세는 EntityState에는 그 NPC와 몬스터의 것도 들어간다.
- hub는 Docker 소켓으로 미리 만든 node-0~7 가운데 멈춘 것을 시작한다. 처음에는 구역 하나의 소유 node와 대기 node 둘을 띄우고, 분할/병합 뒤에도 이 여덟 안에서 대기 node를 채운다([node-lifecycle](../docs/specs/world/node-lifecycle.md)).
- 서버(hub, gw, node)는 UDP 수신 버퍼를 4 MiB로 잡으려 2 MiB를 요청하고, 커널은 그 요청을 `net.core.rmem_max`로 깎은 뒤 두 배로 잡는다. 배포 호스트(x2)는 4,194,304다. colima VM의 기본값은 212,992라 손으로 띄울 때는 먼저 `colima ssh -- sudo sysctl -w net.core.rmem_max=4194304`를 넣는다. 실행기는 실행마다 `--rmem-max`(기본 4,194,304)를 넣는다. 깎였으면 서버가 시작할 때 `UDP receive buffer capped by net.core.rmem_max`를 남긴다.
- 맥북의 봇 발생기와 Unity도 소켓마다 UDP 수신 버퍼를 4 MiB로 잡는다. macOS는 요청대로 잡고, 한도는 `kern.ipc.maxsockbuf`(기본 8,388,608)에서 정해진다. 한도가 모자라면 연결이 소켓을 열 때 실패한다.
- 서버는 net tick마다 수신 버퍼의 크기(`rcvbuf_bytes`)와 버퍼가 차서 커널이 버린 datagram의 누계(`rcvbuf_drops_total`)를 낸다. 버퍼가 찬 정도(`rcvbuf_peak_bytes`)는 datagram마다 시스템 호출이 하나 늘어 받는 속도를 늦추므로, `--features x2/rcvbuf-peak`로 빌드한 진단 빌드만 낸다.
- 컨트롤러는 구역별 entity 수(`zone_entities`)가 분할 임계를 넘거나 한 변을 맞댄 두 구역의 합이 병합 임계를 밑도는 상태가 유지되면 자동으로 요청한다. 임계와 유지 시간은 `loadtest/config/controller.toml`에서 바꾼다. 수동 테스트만 할 때는 컨트롤러를 시작하지 않는다.

```sh
# zig를 링커로 사용해 aarch64 Linux용 release 바이너리 생성
cargo zigbuild --release --target aarch64-unknown-linux-gnu --bins --example batch_check

# node까지 모두 만들되 시작하지 않는다. node를 시작하는 쪽은 hub뿐이다.
docker compose -f loadtest/compose.yaml create
docker compose -f loadtest/compose.yaml start hub gw prometheus grafana controller

# batch_check 컨테이너를 실행하고 끝나면 바로 지운다.
docker compose -f loadtest/compose.yaml run --rm batch_check gw   # 또는 client

# hub가 시작한 node까지 함께 내린다.
docker compose -f loadtest/compose.yaml down
```

## 시나리오 실행

시나리오 파일(`loadtest/scenarios/*.toml`) 하나를 사람 없이 돌리고 실행 디렉터리(`loadtest/runs/<시각>-<시나리오>/`, 시각은 `261209_1050`처럼 연월일_시분)에 원본, 실행 요약(`run.json`), `report.html`을 남긴다. 판정이 실패면 종료 코드가 1이다. 시나리오 파일의 꼴은 `loadtest/runner.py`, 실행 요약의 꼴은 `loadtest/lt.py`의 머리에 있다.

- VM은 6 CPU, 2 GiB로 띄운다(`colima start --cpu 6 --memory 2 --network-address`). hub, gw, node는 각각 CPU 1로 제한한다. 6은 hub 1, gw 1, 부하를 받는 node 2에 Prometheus와 Grafana의 여유 2를 더한 수다.
- VM 시계는 실행 도중에도 맥북 시계와 어긋난다. 실행기는 단계의 시작과 끝마다 두 시계의 차이를 재서 Prometheus 시각으로 지표를 읽고, 그 차이의 최소·최대(초)를 `run.json`의 `run.prometheus_offset_s`에 남긴다. 대시보드는 맥북 브라우저의 시계를 쓰고 1초마다 다시 그리므로, 녹화의 "충족" 자막에만 이 차이와 1초를 더한다.
- 클라이언트는 Unity Editor를 연 채로 `unity command build run --output-path Build/x2.app --confirm`으로 빌드한다. 다른 자리의 빌드는 `--client`로 가리킨다.
- 시나리오의 `[run]`에 `spawns = "spawns-crowd.bin"`을 적으면 hub가 마을마다 NPC 100개인 목록으로 시작한다. `spawns`에는 `config/` 아래 파일 이름을 적고, 생략하면 `spawns.bin`을 쓴다. 실행기는 `run.json`의 `run.initial`에 파일 이름을 남긴다.
- `spawn N`은 Unity 하나가 NPC N개를 더한다. `bots N`은 실행기가 Unity에 `POST /bots?total=N`을 보내 목표 동접 수(0~1023)를 맞춘다. Unity는 새 봇을 맵 전체에 고르게 놓고 호스트의 봇 발생기를 관리한다. 실행기는 `-bots`로 발생기 경로를, `-bots-log`로 실행 디렉터리의 `logs/bots.log` 경로를 넘긴다. 실행기는 `wait`뿐 아니라 spawn과 시계 맞추기를 마친 봇 수(`bots_ready`)가 N인지 확인한다.
- 시나리오의 `[run]`에 `bots_at = [x, y]`를 적으면 Unity가 새 봇을 그 자리 둘레 반경 40에 놓는다. `bots_ground = 사냥터 id`를 적으면 실행기가 Unity에 `-bots-ground`로 넘기고, 모든 봇이 그 사냥터로 간다. `3-2-bots-gathered.toml`은 이 둘로 봇을 사냥터 7에 모은다.
- 수량 탐색(`kind = "capacity"`)에서 `[run]`의 `quantity`는 최대 수량으로 기록할 지표명이다. 생략하면 전체 entity 수를 기록한다. `3-1-bots-spread.toml`은 마을마다 NPC 100개가 있는 구역 하나에서 봇을 25개씩 늘리고, 250개 다음에는 255개를 시험한다. gw의 1024자리 중 하나는 관측용 Unity가 쓴다.
- 부하 테스트의 Prometheus는 호스트의 봇 발생기(`host.docker.internal:9120`)를 매초 읽는다. 시나리오의 지표 식에서 `rate(process_cpu_seconds_total{process="bots"}[$window]) * 100`으로 CPU 사용률을, `bot_entity_states_received_total`로 받은 `EntityState` 누계를 읽는다.
- 실행기는 환경을 내렸다가 다시 띄우며 시작하고, 끝난 뒤에는 띄워 둔다.
- 실행기는 클라이언트, Grafana 키오스크, `logs/compose.log`를 따라가는 Terminal을 맥북 내장 화면에 나눠 놓고(실행 화면) 실행이 끝나면 닫는다. 실행하는 동안 내장 화면은 시험이 차지한다. 실행기를 띄우는 터미널 앱에 손쉬운 사용과 화면 기록 권한을 한 번 준다.
- 시나리오 단계에 `capture = ["화면", "클라이언트", "대시보드", "로그"]` 가운데 대상을 적으면, 그 단계의 측정 구간이 끝난 때 대상을 찍어 `captures/<단계 번호>-<대상>.png`로 남기고 리포트의 "단계 · 캡처와 그래프"에 싣는다. `charts = ["지표명"]`을 적으면 그 지표를 측정 구간 동안 초마다 읽어 같은 자리에 측정 구간의 시작부터 끝까지 그래프로 싣는다.
- `--record`를 주면 실행 화면을 `recording.mp4`로 찍는다. 시나리오 단계의 자막(`[[steps.captions]]`)을 녹화의 초로 바꿔 `captions.toml`에 쓰고, 자막과 멈춤을 입힌 `annotated.mp4`를 만든다. `captions.toml`을 고친 뒤 `annotate`로 다시 만든다.

```sh
cargo zigbuild --release --target aarch64-unknown-linux-gnu --bins
cargo build --release --example gw_client   # load 요청이 띄우는 부하 전용 클라이언트(호스트용)
cargo build --release -p x2-game --bin bots # bots 요청이 띄우는 봇 발생기(호스트용)
python3 loadtest/lt.py run loadtest/scenarios/1-1-split-merge.toml
python3 loadtest/lt.py run loadtest/scenarios/1-1-split-merge.toml --record   # 화면 녹화를 함께 남긴다
python3 loadtest/lt.py report loadtest/runs/<실행 디렉터리>   # 리포트만 다시 만든다
python3 loadtest/lt.py annotate loadtest/runs/<실행 디렉터리> # captions.toml로 annotated.mp4를 다시 만든다
```

## Nomad 호스트 둘에 node 배치하기 (지금 쓰지 않음)

지금 단계에서는 이 설정을 쓰지 않는다. 부하 테스트와 확인은 모두 위의 Docker Compose 부하 시험 환경에서 한다. 아래는 hub가 Nomad로 node를 띄우던([node-lifecycle](../docs/specs/world/node-lifecycle.md)) 때의 절차로 남겨 둔다.

Apple Silicon Colima VM 한 대에서 `a`(server 겸 client), `b`(client)를 각각 privileged 컨테이너로 실행한다. 두 client의 allocation 자리와 지표 주소는 독립적이지만 CPU와 커널은 공유한다.
hub의 TCP 관리자용 경로는 호스트의 `127.0.0.1:19004`에서만 닿는다.

repo 루트에서 Linux 바이너리와 Nomad 2.1.1을 준비한다.

```sh
cargo zigbuild --release --target aarch64-unknown-linux-gnu --bins
mkdir -p target/nomad
(
  set -e
  cd target/nomad
  url=https://releases.hashicorp.com/nomad/2.1.1
  file=nomad_2.1.1_linux_arm64.zip
  curl -fsSLO "$url/$file"
  curl -fsSL "$url/nomad_2.1.1_SHA256SUMS" | grep " $file\$" | shasum -a 256 -c -
  unzip -o "$file" nomad
)
tar czf target/nomad/node.tgz -C target/aarch64-unknown-linux-gnu/release node
```

```sh
dc() { docker compose -f loadtest/nomad/compose.yaml "$@"; }
nom() { dc exec -T a nomad "$@"; }
dc up -d a b artifacts prometheus
nom node status                     # a와 b가 모두 ready가 된 뒤 진행
nom job run /etc/x2/node.nomad.hcl
dc up -d hub
dc up -d gw controller
nom service info x2-node            # allocation별 지표 주소
dc logs hub controller
```

처음에는 구역 하나에 소유 node 하나와 대기 node 둘이 붙는다. 아래 명령으로 한 구역에 entity 220개를 더하고 접속을 유지한다. 컨트롤러는 기존 부하 테스트와 같은 설정으로 분할을 요청한다. `http://127.0.0.1:19090`의 `max by (zone) (zone_entities)`와 `dc logs hub controller`에서 새 구역을 확인한다. `nom alloc status <ID>`로 옛 allocation의 종료와 어느 client의 자리를 새 allocation이 썼는지 대조한다.

```sh
for i in $(seq 0 219); do echo "spawn $((20+3*i)) $((100+3*i))"; done |
  cargo run --example gw_client -- "$(colima list | awk '$1 == "default" {print $NF}')":19003
```

`dc down -v`로 allocation과 테스트용 Prometheus 데이터까지 내린다.
