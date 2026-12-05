# 로컬 모니터링 수단 조사: Rust 프로젝트가 쓰는 것 (2026-12-05)

로컬(macOS 15, arm64, `process-compose up`)에서 부하를 걸면서 초 단위로 지표를 보려면 무엇을 쓸 수 있는지 조사했다. 버전과 다운로드 수는 2026-12-05에 crates.io API, GitHub releases, formulae.brew.sh에서 읽었다. 1차 자료에서 확인하지 못한 것은 **UNVERIFIED**, 판단은 "의견"으로 표시했다. 세 절(계측 crate, 로컬 백엔드, 런타임·프로파일링)은 따로 조사한 것을 이어 붙였다.

## 요약

지금 x2가 가진 것과 없는 것:

- x2 프로세스는 지표를 내지 않는다. Grafana Cloud의 지표 패널은 모두 `namedprocess_namegroup_*`이고, Alloy의 `prometheus.exporter.process`가 Linux `/proc`에서 읽어 만든다(`deploy/grafana/x2.json`, `deploy/alloy/config.alloy`).
- 이 exporter는 Linux 전용이다. macOS에서는 Prometheus와 Grafana를 띄워도 같은 패널이 빈다. 로컬에서 먼저 정할 것은 화면이 아니라 값이 어디서 나오느냐다.
- Grafana Cloud가 60초인 것은 과금 기준(시계열마다 분당 값 1개) 때문이다. 1초로 모으면 같은 시계열이 60배로 계산된다. 로컬 저장소에는 이 제약이 없다.

Rust 프로젝트가 쓰는 수단은 세 갈래다.

| 갈래 | 주로 쓰는 것 | 근거 | 답하는 질문 |
|---|---|---|---|
| 지표 | 계측은 `prometheus`(tikv) 또는 `metrics`, 내보내기는 Prometheus pull(HTTP `/metrics`) | 조사한 13개 프로젝트 중 8개가 `prometheus`, 3개가 `metrics`. 90일 다운로드는 둘이 같다(33.8M, 34.4M). OpenTelemetry는 trace에 쓴다 | 초당 datagram 수, 연결 수, tick 시간의 추이 |
| 런타임 | `tokio-console`, `tokio-metrics` | Vector, Quickwit, Materialize가 `console-subscriber`를 선택 기능으로 둔다 | 어느 task의 poll이 느린가, 런타임이 밀리는가 |
| 프로파일링 | 게임 쪽은 Tracy(`tracing-tracy`, `tracy-client`), 서버 쪽은 `pprof`, 로컬에서는 `samply` | Bevy, Veloren, Lightyear가 Tracy를 feature로 둔다. TiKV, Quickwit, Neon, Materialize, Quilkin이 `pprof` | sim tick 하나가 단계별로 얼마나 걸리나, CPU가 어디에 쓰이나 |

## 로컬에서 지표가 흐르는 길

```
계측(프로세스 안) ─▶ 노출 ─▶ 수집·저장(1초) ─▶ 화면
```

| 단계 | 역할 | 지금 | 채울 수 있는 것 |
|---|---|---|---|
| 계측 | 값을 센다(counter, gauge, histogram) | 없음 | `metrics` + `metrics-process`(CPU, RSS. macOS 지원) + `tokio-metrics`(런타임 busy, queue) |
| 노출 | 값이 프로세스 밖으로 나간다 | 없음 | `metrics-exporter-prometheus`의 `http-listener`. 프로세스마다 `127.0.0.1` 포트 하나 |
| 수집·저장 | 주기적으로 읽어 시계열로 쌓는다 | 서버는 Alloy가 60초마다. 로컬은 없음 | Prometheus(`scrape_interval: 1s`) 또는 VictoriaMetrics. 둘 다 brew, arm64 네이티브 |
| 화면 | 그래프로 본다 | 서버는 `x2.grafana.net` | Prometheus 내장 그래프, 또는 Grafana에 `x2.json`을 그대로 올린다(datasource uid를 `grafanacloud-prom`으로 맞춘다) |

코드를 바꾸지 않고 지금 볼 수 있는 것도 있다.

- process-compose TUI가 프로세스별 CPU와 RSS를 1초마다 갱신한다. REST(`GET /processes`, 8080)로도 같은 값을 준다.
- `samply record -p <pid>`는 떠 있는 프로세스의 CPU 사용처를 계측 없이 보여 준다. macOS에서는 `samply setup`을 한 번 해야 한다.

## 선택 (의견)

1. **계측 API: `metrics`를 고른다.** `prometheus`(tikv)는 채택한 프로젝트가 가장 많지만 HTTP 응답을 직접 짜야 하고 2025-03 뒤로 릴리스가 없다. `metrics`는 exporter가 HTTP listener를 갖고 있어 x2 코드에 서버 코드가 들어가지 않는다. 대가는 hyper가 x2의 첫 HTTP 의존성이 되고 프로세스 6개에 포트 6개가 생긴다는 것이다. OpenTelemetry 지표는 SDK, OTLP, 수신기가 모두 필요하고 내보내는 주기의 기본값이 60초라 이 목적에는 크다.
   - 지금은 `metrics` 0.24.6, `metrics-exporter-prometheus` 0.18.3으로 맞춘다. `tokio-metrics` 0.5.2와 `metrics-process` 2.4.3이 `metrics ^0.24`를 요구한다. 앞선 조사(2026-12-01)의 0.25, 0.19는 이 둘과 같이 쓸 수 없다.
2. **수집과 화면: Prometheus 하나로 시작한다.** `brew install prometheus`, 설정 파일 하나, 내장 그래프로 본다. 대시보드가 필요해지면 Grafana를 brew로 더하고 `min_refresh_interval = 1s`, datasource `timeInterval: 1s`를 넣는다. `grafana/otel-lgtm` 컨테이너는 한 번에 다 뜨지만 이미지가 887 MB쯤이고, scrape 대상과 datasource를 덮어써야 해서 설정 파일 수는 줄지 않는다.
3. **sim tick 안쪽을 봐야 하면 Tracy를 선택 feature로 둔다.** 1초 지표는 20 Hz tick 하나의 단계별 시간을 보여 주지 못한다. tick 끝의 `frame_mark()` 한 줄과 `log::init`의 layer로 붙는다. Tracy 화면과 `tracy-client`의 버전을 맞춰야 한다(Tracy 0.15.0과 `tracy-client` 0.19.1).
4. **`tokio-console`은 async 병목이 의심될 때만 쓴다.** `--cfg tokio_unstable`로 전체를 다시 빌드해야 하고, `src/log.rs`의 `EnvFilter`를 fmt layer 전용으로 옮겨야 하며, 프로세스마다 `TOKIO_CONSOLE_BIND`를 달리 줘야 한다.

같은 계측과 `/metrics`는 서버에서도 쓸 수 있다. Alloy의 `prometheus.scrape` 대상에 더하면 된다. 그때 시계열 수와 60초 주기는 Free 한도 안에서 따로 정한다.

## 확인하지 못한 것

- `metrics` 0.24와 0.25가 한 바이너리에 섞이면 recorder가 둘이 된다는 것은 semver에서 나온 추론이다.
- `metrics-observer`(터미널에서 지표를 바로 보는 도구)가 macOS에서 도는지, `metrics-exporter-tcp` 0.11과 맞는지 돌려 보지 않았다. 90일 다운로드가 16회다.
- `tracing-tracy`는 다른 스레드에서 끝나는 span을 지원하지 않는다고 문서에 적혀 있다. tokio multi-thread 런타임에서 `.await`를 넘는 span이 실제로 깨지는지는 확인하지 않았다.
- Grafana Cloud Free가 분당 값 1개를 넘는 시계열을 거부하는지 더 세는지는 공식 페이지에서 찾지 못했다.
- 여기 적은 도구는 x2에서 하나도 돌려 보지 않았다.

## Rust in-process metrics crate 조사 (x2 로컬 모니터링용)

조사일 2026-12-05. 다운로드 수는 crates.io API 값이다. `recent`는 crates.io 기준 최근 90일이다. 날짜는 최신 버전 게시일이다.

### 1. Crate 비교표

| Crate | 최신 | 게시일 | 총 DL | 90일 DL | API 모델 | 밖으로 나가는 방식 | 무거운 deps |
|---|---|---|---|---|---|---|---|
| [metrics](https://crates.io/api/v1/crates/metrics) | 0.25.1 | 2026-12-01 | 139.2M | 34.4M | facade + 전역 recorder (`log`와 같은 구조) | 없음. recorder가 결정 | 없음 (portable-atomic, rapidhash) |
| [metrics-exporter-prometheus](https://crates.io/api/v1/crates/metrics-exporter-prometheus) | 0.19.0 | 2026-11-30 | 65.0M | 19.6M | `metrics` recorder | HTTP pull listener / UDS listener / push gateway / `PrometheusHandle::render()` 문자열 | hyper, hyper-util, tokio (feature로 선택). push-gateway는 rustls+aws-lc. protobuf는 prost (opt) |
| [metrics-util](https://crates.io/api/v1/crates/metrics-util) | 0.21.0 | 2026-11-30 | 116.6M | 27.8M | recorder 부품 (registry, layer, debugging) | in-memory snapshot | 없음 |
| [metrics-exporter-tcp](https://crates.io/api/v1/crates/metrics-exporter-tcp) | 0.12.0 | 2026-11-30 | 0.23M | 0.03M | `metrics` recorder | TCP 서버. 개별 이벤트를 protobuf로 stream | mio, prost |
| [metrics-observer](https://crates.io/api/v1/crates/metrics-observer) | 0.5.2 | 2026-11-30 | 5.1K | 16 | 바이너리 (TUI client) | TCP exporter에 접속해 터미널 표시 | ratatui(crossterm), prost |
| [metrics-process](https://crates.io/api/v1/crates/metrics-process) | 2.4.3 | 2026-02-03 | 6.5M | 1.9M | `metrics`에 process gauge를 기록하는 collector | 설치된 recorder를 따른다 | libproc/mach2 (macOS), procfs (Linux) |
| [prometheus](https://crates.io/api/v1/crates/prometheus) (tikv) | 0.14.0 | 2025-03-27 | 175.6M | 33.8M | 명시적 Registry + 정적 metric 객체 | text/protobuf 인코더만. HTTP는 직접. `push` feature는 push gateway | protobuf (default), reqwest (`push`), procfs (`process`) |
| [prometheus-client](https://crates.io/api/v1/crates/prometheus-client) | 0.26.0 | 2026-11-11 | 55.1M | 13.4M | 명시적 Registry (OpenMetrics 공식 Rust client) | 인코더만. HTTP는 직접 | 없음. prost는 protobuf feature에서만 |
| [opentelemetry](https://crates.io/api/v1/crates/opentelemetry) | 0.33.1 | 2026-10-09 | 358.7M | 102.2M | OTel API (Meter/Instrument) | SDK+exporter가 결정 | 없음 |
| [opentelemetry_sdk](https://crates.io/api/v1/crates/opentelemetry_sdk) | 0.33.1 | 2026-10-09 | 306.6M | 94.1M | OTel SDK (MeterProvider, PeriodicReader) | reader/exporter에 위임 | tokio (`rt-tokio`), http (opt) |
| [opentelemetry-otlp](https://crates.io/api/v1/crates/opentelemetry-otlp) | 0.33.1 | 2026-10-09 | 213.0M | 64.7M | OTel exporter | OTLP push (HTTP 또는 gRPC) | default: reqwest(blocking)+prost. `grpc-tonic`: tonic |
| [opentelemetry-prometheus](https://crates.io/api/v1/crates/opentelemetry-prometheus) | 0.33.1 | 2026-10-09 | 17.5M | 3.7M | OTel reader → `prometheus` Registry | 인코딩만. HTTP는 직접 | prometheus 0.14 |
| [tracing-opentelemetry](https://crates.io/api/v1/crates/tracing-opentelemetry) | 0.34.0 | 2026-09-23 | 271.0M | 73.1M | `tracing` Layer → OTel span. `metrics` feature로 event→metric | OTel exporter에 위임 | opentelemetry, tracing-subscriber |
| [tokio-metrics](https://crates.io/api/v1/crates/tokio-metrics) | 0.5.2 | 2026-08-28 | 58.7M | 10.9M | Monitor가 interval 구조체 반환 | in-memory. `metrics-rs-integration` feature면 `metrics` recorder로 보고 | 없음 |
| [autometrics](https://crates.io/api/v1/crates/autometrics) | 3.0.0 | 2025-09-18 | 4.6M | 0.38M | `#[autometrics]` 매크로. backend 선택 | backend에 따라 다름 | backend에 따라 다름 |

deps와 feature는 crates.io `/{crate}/{version}` 및 `/dependencies` API 응답에서 확인했다.

#### 버전 분기 주의
- `metrics` 0.25.0이 2026-11-30에 나왔다. [versions API](https://crates.io/api/v1/crates/metrics/versions).
- `tokio-metrics` 0.5.2는 `metrics ^0.24`, `metrics-util ^0.20`을 요구한다. [deps](https://crates.io/api/v1/crates/tokio-metrics/0.5.2/dependencies).
- `metrics-process` 2.4.3도 `metrics ^0.24.0`을 요구한다. [deps](https://crates.io/api/v1/crates/metrics-process/2.4.3/dependencies).
- `metrics-exporter-prometheus` 0.19는 `metrics ^0.25`를 요구한다. [deps](https://crates.io/api/v1/crates/metrics-exporter-prometheus/0.19.0/dependencies).
- 두 major가 섞이면 전역 recorder가 따로 존재한다. 0.24 쪽 기록은 0.25 exporter에 안 보인다. (semver 상 별개 crate라는 일반 규칙에서 나온 추론. **UNVERIFIED**)
- 지금 묶어 쓰려면 `metrics` 0.24.6 + `metrics-exporter-prometheus` 0.18.3 + `metrics-util` 0.20.4 + `metrics-exporter-tcp` 0.11.2 조합이 맞다.
- `autometrics` README는 "no longer actively maintained"라고 쓴다. [README](https://github.com/autometrics-dev/autometrics-rs/blob/main/README.md). 내부 deps도 opentelemetry 0.30, metrics 0.24에 묶여 있다.

### 2. 문서 확인 사항

**(a) metrics-exporter-prometheus 자체 HTTP listener**
- 가능하다. `PrometheusBuilder::install()`이 recorder를 전역 설치하고 HTTP listener를 띄운다. [lib.rs 문서](https://github.com/metrics-rs/metrics/blob/main/metrics-exporter-prometheus/src/lib.rs).
- Tokio runtime 안이면 그 runtime에 task를 spawn한다. 밖이면 background thread에 current-thread runtime을 만든다. (같은 문서)
- 주소는 `with_http_listener(addr)`로 지정한다. [builder.rs](https://github.com/metrics-rs/metrics/blob/main/metrics-exporter-prometheus/src/exporter/builder.rs).
- feature: `http-listener`(scrape endpoint, default), `push-gateway`(default), `uds-listener`, `protobuf`. 둘 다 끄면 recorder만 만들 수 있다. [lib.rs 문서](https://github.com/metrics-rs/metrics/blob/main/metrics-exporter-prometheus/src/lib.rs).
- `http-listener`는 `hyper/server`, `hyper-util`, `tokio`, `ipnet`, `tracing`을 켠다. `push-gateway`는 hyper client, `hyper-rustls`, `aws-lc-rs`를 켠다. [feature map](https://crates.io/api/v1/crates/metrics-exporter-prometheus/0.19.0).
- `install_recorder()`/`build_recorder()`를 쓰면 upkeep task가 자동으로 돌지 않는다. `PrometheusHandle::run_upkeep()`을 직접 주기 호출해야 한다. (lib.rs 문서)

**(b) metrics-exporter-tcp + metrics-observer**
- `metrics-exporter-tcp`: TCP 서버를 열고, 접속한 client에 개별 metric을 protobuf로 stream한다. 버퍼 기본 1024개. 가득 차면 drop한다. [lib.rs](https://github.com/metrics-rs/metrics/blob/main/metrics-exporter-tcp/src/lib.rs).
- `metrics-observer`: TCP exporter용 텍스트 UI다. `cargo install metrics-observer` 후 실행한다. 기본 접속 주소는 `127.0.0.1:5000`이다. [README](https://github.com/metrics-rs/metrics/blob/main/metrics-observer/README.md).
- observer 표시: counter는 접속 이후 total, gauge는 current, histogram은 min/p50/p99/p999/max. exporter가 저장하지 않으므로 재접속하면 값이 초기화된다. (같은 README)
- 유지보수: 둘 다 metrics-rs 본 저장소에 있다. 2026-11-30에 함께 릴리스됐다. 다만 저장소 README의 crate 목록에는 tcp exporter만 있고 observer는 없다. [repo README](https://github.com/metrics-rs/metrics/blob/main/README.md).
- 사용량: observer 90일 DL 16회, tcp exporter 29K회. 실사용은 적다.
- 플랫폼: tcp exporter는 mio, observer는 ratatui `crossterm` backend를 쓴다. [observer Cargo.toml](https://github.com/metrics-rs/metrics/blob/main/metrics-observer/Cargo.toml). macOS 동작은 deps로 본 추론이다. **UNVERIFIED**.
- observer는 바이너리라 x2의 `metrics` 버전과 무관하다. exporter-tcp 0.11 ↔ observer 0.5.2의 wire 호환은 **UNVERIFIED**.

**(c) metrics-util `DebuggingRecorder` / `Snapshotter`**
- `DebuggingRecorder`: 설치해서 쓰는 단순 recorder. 언제든 snapshot으로 raw 값에 접근한다. [debugging.rs](https://github.com/metrics-rs/metrics/blob/main/metrics-util/src/debugging.rs).
- `Snapshotter::snapshot()`: 시점 snapshot을 반환하고 값을 drain한다. counter/gauge는 0으로, histogram sample은 비운다. key와 description은 유지한다. (같은 파일)
- `Snapshot::into_hashmap()` / `into_vec()`으로 `(CompositeKey, Unit, description, DebugValue)`를 꺼낸다.
- 테스트에서는 `metrics::with_local_recorder(&recorder, || ...)`로 전역 설치 없이 쓸 수 있다. (같은 파일 doc example)
- 문서는 "제한적으로 in-process 수집에도 쓸 수 있다"고 쓴다.
- 여러 recorder 동시 사용은 `metrics_util::layers::FanoutBuilder`로 한다. [layers/mod.rs](https://github.com/metrics-rs/metrics/blob/main/metrics-util/src/layers/mod.rs).

**(d) metrics-process**
- Prometheus Go client와 같은 process metric을 `metrics`로 기록한다. Linux, macOS, Windows, FreeBSD 지원. [README](https://github.com/lambdalisue/rs-metrics-process/blob/main/README.md).
- macOS 지원 항목: `process_cpu_seconds_total`, `process_open_fds`, `process_max_fds`, `process_virtual_memory_bytes`, `process_virtual_memory_max_bytes`, `process_resident_memory_bytes`, `process_start_time_seconds`, `process_threads`. `process_heap_bytes`는 전 플랫폼 미지원. (같은 README 표)
- 수집은 pull 시점이 아니다. `Collector::collect()`를 주기적으로 직접 호출한다. (README 예제)
- 위 버전 분기 때문에 현재 `metrics` 0.24 전용이다.

**(e) tokio-metrics와 tokio `RuntimeMetrics`**
- `TaskMonitor`: `instrument()`로 감싼 task 집합의 지표. 예: `first_poll_count`, `total_idle_duration`, `total_scheduled_duration`, `total_poll_duration`, `total_slow_poll_count`, `total_long_delay_count`, 파생값 `mean_poll_duration`, `slow_poll_ratio`, `long_delay_ratio`. [README](https://github.com/tokio-rs/tokio-metrics/blob/main/README.md).
- `RuntimeMonitor` stable 필드: `workers_count`, `total/max/min_park_count`, `total/max/min_busy_duration`, `global_queue_depth`, `elapsed`, `live_tasks_count`. (같은 README)
- `tokio_unstable` 필요 필드: `mean_poll_duration`(+worker min/max), `poll_time_histogram`, `schedule_latency_histogram`, noop/steal/steal_operations, `num_remote_schedules`, local schedule, overflow 계열 등. (같은 README)
- `metrics-rs-integration` feature를 켜면 `tokio_` 접두어로 `metrics` recorder에 보고한다. (같은 README "Collecting Metrics via metrics.rs")
- tokio stable `Handle::metrics()`만으로도 `num_workers`, `num_alive_tasks`, `global_queue_depth`, `worker_total_busy_duration`, `worker_park_count`, `worker_park_unpark_count`를 얻는다. busy/park 계열은 64-bit atomic 플랫폼 한정이다. [runtime.rs](https://github.com/tokio-rs/tokio/blob/master/tokio/src/runtime/metrics/runtime.rs).
- worker별 local queue depth(`worker_local_queue_depth`), steal, poll count, blocking thread 수는 `tokio_unstable` 전용이다. (같은 파일)
- 위 파일은 tokio master 기준이다. 1.54 태그와 동일한지는 **UNVERIFIED**.

**(f) opentelemetry-prometheus 상태**
- deprecated 아니다. 0.32.0(2026-05-08)에서 "Un-deprecate"됐다. [CHANGELOG](https://github.com/open-telemetry/opentelemetry-rust/blob/main/opentelemetry-prometheus/CHANGELOG.md).
- README는 신규 프로젝트에 `opentelemetry-otlp` + Prometheus native OTLP 수신을 권한다. [README](https://github.com/open-telemetry/opentelemetry-rust/blob/main/opentelemetry-prometheus/README.md).
- 자체 HTTP server는 없다. normal deps에 hyper가 없다 (dev-dep만). [deps](https://crates.io/api/v1/crates/opentelemetry-prometheus/0.33.1/dependencies).

### 3. 실제 프로젝트 채택

| 프로젝트 | metrics crate | exposition | tracing/profiling 연동 (보이는 것) | 출처 |
|---|---|---|---|---|
| TiKV | `prometheus` 0.13 (`nightly`) + `prometheus-static-metric` | Prometheus pull | `pprof` 0.15 | [Cargo.toml](https://github.com/tikv/tikv/blob/master/Cargo.toml) |
| Vector | `metrics` 0.24 + `metrics-util` + `metrics-tracing-context` | `internal_metrics` source → 임의 sink (예: prometheus_exporter) | `console-subscriber`(opt), jemalloc | [Cargo.toml](https://github.com/vectordotdev/vector/blob/master/Cargo.toml), [internal_metrics 문서](https://vector.dev/docs/reference/configuration/sources/internal_metrics/) |
| Linkerd2-proxy | `prometheus-client` 0.24 + `kubert-prometheus-process`, `kubert-prometheus-tokio` | Prometheus pull (자체 admin HTTP) | `linkerd/opentelemetry` crate (trace) | [Cargo.toml](https://github.com/linkerd/linkerd2-proxy/blob/main/Cargo.toml), [linkerd/metrics](https://github.com/linkerd/linkerd2-proxy/blob/main/linkerd/metrics/Cargo.toml) |
| Pingora | `prometheus` 0.14 (`pingora-prometheus` crate) | Prometheus pull ("A Prometheus metrics HTTP server") | 보이지 않음 | [pingora-prometheus/Cargo.toml](https://github.com/cloudflare/pingora/blob/main/pingora-prometheus/Cargo.toml) |
| Quickwit | `prometheus` 0.14 + `metrics` 0.24 + `metrics-exporter-prometheus` 0.18(default off) + `metrics-opentelemetry` + `tokio-metrics` | Prometheus pull + OTLP | `tracing-opentelemetry` 0.34, `opentelemetry-otlp` 0.33, `pprof`, `console-subscriber` | [quickwit/Cargo.toml](https://github.com/quickwit-oss/quickwit/blob/main/quickwit/Cargo.toml) |
| Neon | 사내 `libs/metrics` (= `prometheus` 0.13 re-export) | Prometheus pull | `tracing-opentelemetry` 0.31 + OTLP(http-proto), `pprof`, jemalloc profiling | [Cargo.toml](https://github.com/neondatabase/neon/blob/main/Cargo.toml), [libs/metrics](https://github.com/neondatabase/neon/blob/main/libs/metrics/src/lib.rs) |
| Materialize | `prometheus` 0.14 (`mz-ore` `metrics` feature) + `tokio-metrics` 0.5 | Prometheus pull | `tracing-opentelemetry` 0.34 + OTLP(grpc-tonic), `pprof`, `console-subscriber` | [Cargo.toml](https://github.com/MaterializeInc/materialize/blob/main/Cargo.toml), [src/ore/Cargo.toml](https://github.com/MaterializeInc/materialize/blob/main/src/ore/Cargo.toml) |
| InfluxDB 3 | 자체 `metric` crate + `metric_exporters`(`prometheus` 0.14 text encoder, `PushGatewayClient`) + `tokio_metrics_bridge` | Prometheus pull + push gateway | `jemalloc_pprof_http` | [Cargo.toml](https://github.com/influxdata/influxdb/blob/main/Cargo.toml), [metric_exporters](https://github.com/influxdata/influxdb/blob/main/core/metric_exporters/Cargo.toml) |
| Quilkin (UDP game proxy) | `prometheus` 0.14 + `prometheus-client` 0.26 (혼용) | Prometheus pull (hyper/axum) | `pprof2`, `jemalloc_pprof` | [Cargo.toml](https://github.com/googleforgames/quilkin/blob/main/Cargo.toml), [src/metrics.rs](https://github.com/googleforgames/quilkin/blob/main/src/metrics.rs) |
| Veloren (game server) | `prometheus` 0.14 + `prometheus-hyper` | Prometheus pull | Tracy 연동 여부 **UNVERIFIED** | [Cargo.toml](https://gitlab.com/veloren/veloren/-/blob/master/Cargo.toml), [server/Cargo.toml](https://gitlab.com/veloren/veloren/-/blob/master/server/Cargo.toml) |
| Bevy | metrics crate 없음. 자체 `bevy_diagnostic` (+ `sysinfo` opt) | in-process (로그/UI) | `trace_tracy`, `trace_chrome` feature | [bevy_diagnostic/Cargo.toml](https://github.com/bevyengine/bevy/blob/main/crates/bevy_diagnostic/Cargo.toml), [Cargo.toml](https://github.com/bevyengine/bevy/blob/main/Cargo.toml) |
| Lightyear | `metrics` 0.24 + `metrics-util` 0.20 (`lightyear_metrics`: bevy_ui용 recorder) | in-process UI | `tracy-client` 0.18 | [Cargo.toml](https://github.com/cBournhonesque/lightyear/blob/main/Cargo.toml), [lightyear_metrics](https://github.com/cBournhonesque/lightyear/blob/main/crates/tools/metrics/Cargo.toml) |
| renet | metrics crate 없음. `renet_visualizer` (egui 그래프) | in-process UI | 없음 | [Cargo.toml](https://github.com/lucaspoffo/renet/blob/master/Cargo.toml), [renet_visualizer README](https://github.com/lucaspoffo/renet/blob/master/renet_visualizer/README.md) |

### 4. 결론

**다운로드 기준**
- 90일 DL: `metrics` 34.4M ≈ `prometheus` 33.8M > `metrics-exporter-prometheus` 19.6M > `prometheus-client` 13.4M.
- `opentelemetry`(102M)와 `opentelemetry-otlp`(64.7M)가 가장 크다. 다만 이 수치는 trace 용도를 포함하므로 metrics 채택 지표로 보기 어렵다. (opinion)
- `prometheus`(tikv)는 마지막 릴리스가 2025-03-27이다. `metrics` 계열은 2026-11-30에 새 major가 나왔다.

**프로젝트 채택 기준 (위 13개)**
- `prometheus`(tikv) 직접 사용: TiKV, Pingora, Quickwit, Neon, Materialize, InfluxDB 3, Quilkin, Veloren — 8곳. 대형 서버 제품의 de-facto 표준이다.
- `metrics` facade: Vector, Quickwit, Lightyear — 3곳.
- `prometheus-client`: Linkerd2-proxy, Quilkin — 2곳.
- OTel은 주로 trace 경로(OTLP)로 쓰인다 (Quickwit, Neon, Materialize, Linkerd). metrics를 OTel SDK로만 내는 곳은 위 목록에 없다.
- 게임 쪽(Bevy, Lightyear, renet)은 in-process UI 표시가 중심이다. 서버 운영용인 Quilkin, Veloren은 Prometheus pull을 쓴다.
- 결론: 노출 형식은 Prometheus pull이 압도적 주류다. 계측 API는 기존 대형 프로젝트는 `prometheus`, 신규·라이브러리 성향은 `metrics`가 많다. (집계는 근거, 해석은 opinion)

**x2 최소 추가안 (opinion)**
- 1순위: `metrics` 0.24.6 + `metrics-exporter-prometheus` 0.18.3 (`default-features = false, features = ["http-listener"]`).
  - 이유: hyper server만 추가되고 이미 쓰는 tokio runtime에 붙는다. 앱 코드에 HTTP 라우터가 필요 없다.
  - node 4개·hub·gw에 서로 다른 포트(`127.0.0.1:9xxx`)를 주면 로컬 Prometheus/Alloy가 1 s 간격으로 scrape할 수 있다.
  - 운영 Alloy도 같은 endpoint를 scrape할 수 있어 로컬과 운영의 이름이 같아진다.
  - 0.24를 고르는 이유는 `tokio-metrics`(runtime busy/park/queue)와 `metrics-process`(RSS/CPU, macOS 지원)를 같은 recorder로 붙이기 위해서다. 둘이 0.25를 지원하면 0.25/0.19로 올린다.
- backend 없이 즉시 보기: 같은 계측 코드에 `metrics-exporter-tcp` 0.11.2를 recorder로 쓰고 `metrics-observer`로 터미널에서 본다. 추가 deps는 mio뿐이다(prost는 x2에 이미 있다). 히스토리·그래프가 없고 실사용이 적어 보조 수단으로만 권한다.
- 둘 다 원하면 `FanoutBuilder`로 Prometheus recorder와 TCP recorder를 함께 설치한다.
- 단위 테스트는 `DebuggingRecorder` + `with_local_recorder`로 counter 값을 단언한다.
- 비권장: `prometheus`(tikv)는 HTTP를 직접 짜야 하고 2025-03 이후 릴리스가 없다. OTel metrics는 SDK+OTLP+collector가 필요해 로컬 1 s 피드백에는 과하다. `autometrics`는 유지보수 중단이다.

## x2 로컬 모니터링 백엔드 조사 (macOS 15 arm64, 2026-12-05)

조사 범위: 로컬 노트북에서 1초 해상도로 지표를 모으고 보여 줄 도구. 버전·날짜는 GitHub releases API와 formulae.brew.sh API에서 2026-12-05에 읽었다.

### 0. x2 대시보드 재사용 전제 (repo에서 확인)
- `deploy/grafana/x2.json`의 datasource uid는 `grafanacloud-prom`, `grafanacloud-logs`로 고정이다. Grafana 프로비저닝은 datasource `uid`를 지정할 수 있다 ([provisioning](https://grafana.com/docs/grafana/latest/administration/provisioning/)). 같은 uid로 로컬 datasource를 만들면 JSON은 손대지 않고 로드된다.
- 지표 패널은 전부 `namedprocess_namegroup_*`(process-exporter 이름)이다. 나머지는 Loki 로그 패널이다.
- `namedprocess_*`를 만드는 `prometheus.exporter.process`는 Linux 전용이다 (§4). 그래서 macOS에서는 어떤 백엔드를 써도 이 패널은 비어 있다. 대시보드 "재사용"은 PromQL 호환 여부만 뜻한다. 데이터 이름은 별도 문제다.
- 대시보드 `"refresh": "1m"`. Grafana `min_refresh_interval` 기본값은 5s다 ([config](https://grafana.com/docs/grafana/latest/setup-grafana/configure-grafana/#min_refresh_interval)). 1s 새로 고침은 이 값을 `1s`로 낮춰야 한다.
- `rate(...[$__rate_interval])`는 `max($__interval + scrape_interval, 4 * scrape_interval)`로 계산된다. `scrape_interval`은 datasource의 "Scrape interval" 값이고 기본은 `15s`다 ([template-variables](https://grafana.com/docs/grafana/latest/datasources/prometheus/template-variables/), [configure](https://grafana.com/docs/grafana/latest/datasources/prometheus/configure/)). 1s 수집이면 datasource `timeInterval: 1s`를 같이 넣어야 rate 창이 4s로 줄어든다.

### 1. Prometheus + Grafana OSS (Docker 없음)
- Prometheus 최신 안정판 [v3.16.0 (2026-11-05)](https://github.com/prometheus/prometheus/releases/tag/v3.16.0). 3.13.6 패치가 2026-12-03에 나왔다. 3.17.0-rc.0 진행 중. `darwin-arm64.tar.gz` 릴리스 자산 있음. Homebrew [`prometheus` 3.16.0](https://formulae.brew.sh/formula/prometheus), arm64 bottle 있음.
- 시작: 단일 바이너리 + `prometheus.yml`. `scrape_interval` 기본 `1m`. `<duration>` 문법은 `ms` 단위까지 허용한다 ([configuration](https://prometheus.io/docs/prometheus/latest/configuration/configuration/)). 1s 가능. 문서에 별도 최소값은 없다. sub-second는 문법상 가능하지만 실사용 안정성은 **UNVERIFIED**.
- 수집 경로: scrape(pull). `--web.enable-remote-write-receiver`, `--web.enable-otlp-receiver`로 remote write와 OTLP(HTTP) 수신을 켠다. 둘 다 기본 off ([command-line](https://prometheus.io/docs/prometheus/latest/command-line/prometheus/)). OTLP gRPC 수신은 문서에 없다.
- UI: 내장 웹 UI(쿼리·그래프). README가 "graphing and dashboarding support"를 명시한다 ([README](https://github.com/prometheus/prometheus)). 대시보드 JSON은 못 쓴다.
- Grafana OSS 최신 [v13.3.2 (2026-11-24)](https://github.com/grafana/grafana/releases/tag/v13.3.2). Homebrew [`grafana` 13.3.2](https://formulae.brew.sh/formula/grafana) arm64 bottle. 공식 macOS 설치 문서는 brew와 standalone 바이너리를 안내한다 ([mac](https://grafana.com/docs/grafana/latest/setup-grafana/installation/mac/)). 최소 권장 512 MB RAM, 1 core ([installation](https://grafana.com/docs/grafana/latest/setup-grafana/installation/)).
- 대시보드 파일 프로비저닝: `providers[].options.path`에 JSON 폴더를 둔다. `updateIntervalSeconds`(예시 10)마다 파일 변경을 다시 읽는다 ([provisioning](https://grafana.com/docs/grafana/latest/administration/provisioning/)).

### 2. grafana/otel-lgtm (Docker, 단일 컨테이너)
- 최신 [v0.42.0 (2026-12-04)](https://github.com/grafana/docker-otel-lgtm/releases/tag/v0.42.0). [Docker Hub](https://hub.docker.com/r/grafana/otel-lgtm) `latest`에 amd64·arm64 이미지. Hub 표기 크기 arm64 약 887 MB.
- 구성: OTel Collector, Prometheus, Tempo, Loki, Pyroscope, Grafana. 선택적으로 OBI(eBPF)가 붙는다. OBI는 Linux 커널 5.8+ 필요 ([README](https://github.com/grafana/docker-otel-lgtm)). 용도는 "development, demo, and testing environments"다.
- 포트: 3000(Grafana), 4317/4318(OTLP), 9090(Prometheus), 3200(Tempo), 4040(Pyroscope) ([README k8s 포워딩 예시](https://github.com/grafana/docker-otel-lgtm)).
- 내장 Prometheus는 `--web.enable-remote-write-receiver --web.enable-otlp-receiver`로 뜬다 ([run-prometheus.sh](https://github.com/grafana/docker-otel-lgtm/blob/main/docker/run-prometheus.sh)). 기본 `prometheus.yaml`에는 앱 scrape job이 없다 ([prometheus.yaml](https://github.com/grafana/docker-otel-lgtm/blob/main/docker/prometheus.yaml)). 앱을 pull로 받으려면 `/otel-lgtm/prometheus.yaml`을 마운트해 바꿔야 한다. Collector는 자기 지표만 `scrape_interval: 1s`로 긁는다 ([otelcol-config.yaml](https://github.com/grafana/docker-otel-lgtm/blob/main/docker/otelcol-config.yaml)).
- Grafana datasource uid는 `prometheus`, `loki`이고 `timeInterval: 60s`다 ([grafana-datasources.yaml](https://github.com/grafana/docker-otel-lgtm/blob/main/docker/grafana-datasources.yaml)). x2.json을 그대로 쓰려면 uid가 다르다. 1s 해상도에서는 rate 창이 240s가 된다(§0 공식). 둘 다 datasource 파일 마운트나 `GF_*`로 바꿔야 한다.
- 대시보드 추가: JSON과 provisioning YAML을 마운트하는 방법이 README에 있다.

### 3. VictoriaMetrics single-node + vmagent (Docker 없음)
- 최신 [v1.157.0 (2026-11-23)](https://github.com/VictoriaMetrics/VictoriaMetrics/releases/tag/v1.157.0). `victoria-metrics-darwin-arm64-v1.157.0.tar.gz`와 `vmutils-darwin-arm64`(vmagent 포함) 자산 있음. Homebrew [`victoriametrics` 1.157.0](https://formulae.brew.sh/formula/victoriametrics) arm64 bottle.
- 시작: 단일 바이너리. `-promscrape.config=prometheus.yml`만 주면 직접 scrape한다 ([how to scrape](https://docs.victoriametrics.com/victoriametrics/single-server-victoriametrics/#how-to-scrape-prometheus-exporters-such-as-node-exporter)). 별도 Prometheus나 vmagent가 필요 없다.
- 수집: scrape, Prometheus remote write, OTLP HTTP(`/opentelemetry/v1/metrics`, protobuf) ([opentelemetry](https://docs.victoriametrics.com/victoriametrics/integrations/opentelemetry/)). OTLP gRPC는 문서에 없다. 타임스탬프 정밀도는 ms다.
- UI: 내장 `vmui`(`:8428/vmui`) 쿼리·그래프 ([vmui](https://docs.victoriametrics.com/victoriametrics/single-server-victoriametrics/#vmui)). Prometheus querying API를 지원해서 Grafana에서 Prometheus 대체로 쓴다 ([README](https://docs.victoriametrics.com/victoriametrics/single-server-victoriametrics/)). 질의 언어는 MetricsQL("PromQL-like")이다. x2.json의 단순 PromQL이 그대로 도는지는 **UNVERIFIED**(opinion: 문제 없을 가능성이 높다).
- 1s scrape: Prometheus 설정 형식을 쓴다. 문서에 최소값 언급은 없다(1s 동작 **UNVERIFIED**). vmagent는 Prometheus 호환 scrape 후 `-remoteWrite.url`로 보낸다 ([vmagent](https://docs.victoriametrics.com/victoriametrics/vmagent/)).

### 4. Grafana Alloy on macOS
- 최신 [v1.22.0 (2026-11-13)](https://github.com/grafana/alloy/releases/tag/v1.22.0). `alloy-darwin-arm64.zip` 자산이 있다. Homebrew [`grafana-alloy` 1.22.0](https://formulae.brew.sh/formula/grafana-alloy) arm64 bottle.
- `prometheus.exporter.process`: "only works on Linux systems". 다른 OS에서는 로그에 경고를 남기고 프로세스 지표를 모으지 않는다 ([reference](https://grafana.com/docs/alloy/latest/reference/components/prometheus/prometheus.exporter.process/)).
- `prometheus.exporter.unix`의 Darwin 지원 collector는 `boottime, cpu, diskstats, filesystem, loadavg, meminfo, netdev, thermal, uname`이다 ([reference](https://grafana.com/docs/alloy/latest/reference/components/prometheus/prometheus.exporter.unix/)). 프로세스별 지표는 없다.
- 디버그 UI: `http://localhost:12345`에서 컴포넌트 그래프와 상태를 본다. Live debugging은 기본 off라 `livedebugging` 블록으로 켠다. 지원 컴포넌트는 `prometheus.scrape`, `prometheus.remote_write`, `prometheus.relabel`, `loki.process`, `otelcol.receiver.*` 등이다 ([debug](https://grafana.com/docs/alloy/latest/troubleshoot/debug/)). 흐르는 샘플을 보는 화면이지 시계열 차트는 아니다.
- 운영 `deploy/alloy/config.alloy`는 그대로 못 쓴다. `loki.source.journal`(systemd journal), `prometheus.exporter.process`(Linux 전용), `$CREDENTIALS_DIRECTORY`(systemd LoadCredential)에 의존한다. 로컬용은 scrape 대상, `scrape_interval`, `remote_write` url만 바꾼 별도 파일이 필요하다. journal 컴포넌트가 macOS에서 시작 오류를 내는지는 **UNVERIFIED**.
- Alloy component reference에는 hostmetrics 계열 컴포넌트 문서가 없다(repo `docs/` 트리 검색).

### 5. macOS 호스트·프로세스 지표
- node_exporter 최신 [v1.13.1 (2026-11-19)](https://github.com/prometheus/node_exporter/releases/tag/v1.13.1). darwin-arm64 자산과 brew [`node_exporter`](https://formulae.brew.sh/formula/node_exporter) 1.13.1이 있다. Darwin collector는 Alloy unix와 같은 9개다 ([README](https://github.com/prometheus/node_exporter#collectors)). 프로세스별 지표는 없다.
- process-exporter는 `/proc`을 읽는다. Homebrew formula가 없다(API 404).
- 대안: OTel Collector contrib `hostmetrics` receiver의 `process` scraper. 지원 OS는 "Linux, Windows, Mac, FreeBSD"이고 프로세스별 CPU, 메모리, 디스크 I/O를 낸다. `collection_interval` 기본 `1m`이고 조정 가능하다 ([hostmetricsreceiver](https://github.com/open-telemetry/opentelemetry-collector-contrib/tree/main/receiver/hostmetricsreceiver)). 지표 이름은 OTel 규약(`process.cpu.time` 등)이라 `namedprocess_*` 패널과 이름이 다르다.
- 대안: Netdata `apps.plugin`은 macOS에서 프로세스를 그룹으로 묶어 수집한다 ([apps.plugin](https://github.com/netdata/netdata/blob/master/src/collectors/apps.plugin/README.md)).

### 6. OTel Collector와 경량 OTLP 뷰어
- otelcol-contrib 최신 [v0.166.0 (2026-11-24)](https://github.com/open-telemetry/opentelemetry-collector-releases/releases/tag/v0.166.0). `otelcol-contrib_0.166.0_darwin_arm64.tar.gz` 자산이 있다. Homebrew formula는 없다. 자체 UI가 없어 수신·변환 역할만 한다.
- OTel SDK 지표 export 주기 기본값은 `OTEL_METRIC_EXPORT_INTERVAL=60000` ms다 ([spec](https://github.com/open-telemetry/opentelemetry-specification/blob/main/specification/configuration/sdk-environment-variables.md)). OTLP push로 1s를 보려면 앱에서 1000 ms로 낮춰야 한다.

| 뷰어 | 버전 (날짜) | macOS arm64 | 신호 | 지표 차트 | 수신 |
|---|---|---|---|---|---|
| [otel-tui](https://github.com/ymtdzzz/otel-tui) | [v0.7.6 (2026-11-21)](https://github.com/ymtdzzz/otel-tui/releases/tag/v0.7.6) | brew 0.7.6, Darwin_arm64 tar | traces·metrics·logs (TUI) | 있음(README 스크린샷) | OTLP gRPC/HTTP. `--prom-target` scrape는 [`scrape_interval: 5s` 고정](https://github.com/ymtdzzz/otel-tui/blob/main/config.yml.tpl) |
| [otel-desktop-viewer](https://github.com/CtrlSpice/otel-desktop-viewer) | [v0.9.1 (2026-12-04)](https://github.com/CtrlSpice/otel-desktop-viewer/releases/tag/v0.9.1) | brew cask (tap), dmg, CLI tar | traces·metrics·logs. Collector와 DuckDB 내장 | 있음(히트맵·백분위 곡선) | OTLP 4317/4318. UI는 :8000. Prometheus scrape는 README에 없음 |
| [Aspire Dashboard standalone](https://aspire.dev/dashboard/standalone/) | Aspire CLI [v17.0.1 (2026-12-04)](https://github.com/dotnet/aspire/releases/tag/v17.0.1) | `aspire dashboard run`(osx-arm64 CLI) 또는 `mcr.microsoft.com/aspire/dashboard` | logs·traces·metrics | 지표 뷰 있음. 차트 형태는 **UNVERIFIED** | OTLP gRPC, HTTP(protobuf/json). UI는 :18888. 한도 초과 시 오래된 텔레메트리 자동 삭제 |
| [Jaeger v2](https://github.com/jaegertracing/jaeger) | [v2.23.0 (2026-11-05)](https://github.com/jaegertracing/jaeger/releases/tag/v2.23.0) | darwin-arm64 tar | traces | 없음(트레이스 백엔드). SPM 경로는 **UNVERIFIED** | OTLP 4317/4318. UI는 :16686 |

### 7. Netdata
- 최신 [v2.13.0 (2026-11-19)](https://github.com/netdata/netdata/releases/tag/v2.13.0). Homebrew [`netdata` 2.13.0](https://formulae.brew.sh/formula/netdata) arm64 bottle이 있다. Homebrew 패키지는 커뮤니티가 유지하고 지원은 best-effort다 ([macos](https://github.com/netdata/netdata/blob/master/packaging/installer/methods/macos.md)). 플랫폼 표에서 macOS 14/15/26은 Community tier다. "Apple Silicon builds are validated in CI"라는 주석이 있다 ([PLATFORM_SUPPORT](https://github.com/netdata/netdata/blob/master/packaging/PLATFORM_SUPPORT.md)).
- 해상도: 에이전트는 "per second"로 수집한다 ([README](https://github.com/netdata/netdata)). 앱 엔드포인트는 go.d `prometheus` collector로 긁는다. `update_every` 기본은 10s이고 1로 내릴 수 있다. UI로 job을 설정하려면 유료 Cloud 플랜이 필요하다. 파일(`go.d/prometheus.conf`) 설정은 무료다 ([prometheus endpoint](https://github.com/netdata/netdata/blob/master/src/go/plugin/go.d/collector/prometheus/integrations/prometheus_endpoint.md)).
- UI는 내장 대시보드다. PromQL과 Grafana JSON은 쓰지 않는다.

### 8. 올인원 대안 (적합성만)
- [OpenObserve](https://github.com/openobserve/openobserve) [v1.2.0 (2026-11-24)](https://github.com/openobserve/openobserve/releases/tag/v1.2.0): Rust 단일 바이너리. 지표는 SQL·PromQL로 질의한다. darwin-arm64 tar는 [downloads](https://openobserve.ai/downloads/)에 Enterprise 빌드로만 표시된다(GitHub 릴리스에는 바이너리 자산이 없다). 자체 대시보드라 Grafana JSON은 쓰지 않는다. 판단: 무거운 쪽은 아니지만 x2 대시보드와 어긋난다(opinion).
- [SigNoz](https://github.com/SigNoz/signoz) [v0.153.0 (2026-12-02)](https://github.com/SigNoz/signoz/releases/tag/v0.153.0): ClickHouse 기반이다. Docker 설치는 "At least 4GB of memory allocated to Docker"를 요구한다 ([install/docker](https://signoz.io/docs/install/docker/)). 판단: 노트북 부하 테스트용으로는 부적합하다(opinion).
- [Perses](https://github.com/perses/perses) [v0.55.1 (2026-11-02)](https://github.com/perses/perses/releases/tag/v0.55.1): 대시보드 전용이다. darwin-arm64 바이너리와 `brew install perses/tap/perses`가 있다. Grafana 대시보드는 변환(migrate)해야 한다 ([migration](https://perses.dev/perses/docs/migration/)). 판단: Grafana JSON을 그대로 쓰는 목표와 맞지 않는다(opinion).

### 9. Grafana Cloud가 60s에 머무는 이유
- 지표 과금은 active series와 DPM 중 큰 쪽이다. "If your average DPM per active series is greater than the included DPM, your usage is based on total DPM". 15s scrape는 시리즈당 4 DPM, 60s는 1 DPM이다. Pro 계정의 포함 해상도는 1 DPM per series다 ([metrics invoice](https://grafana.com/docs/grafana-cloud/cost-management-and-billing/understand-your-invoice/metrics-invoice/)).
- Free 플랜은 "Limited to 10k active series per month", 14일 보존이다 ([pricing](https://grafana.com/pricing/)). Free에도 1 DPM 기준이 똑같이 적용되는지, 초과 시 거부하는지 과금하는지는 공식 페이지에서 확인하지 못했다(**UNVERIFIED**). 1s scrape는 60 DPM이라 같은 시리즈가 60배로 계산된다(위 공식으로 계산).

### 10. 비교표

| 후보 | macOS arm64 설치 | 시작 비용 | 1s 해상도 | UI | x2 PromQL 대시보드 | OTLP 수신 |
|---|---|---|---|---|---|---|
| [Prometheus](https://github.com/prometheus/prometheus/releases/tag/v3.16.0) + [Grafana](https://grafana.com/docs/grafana/latest/setup-grafana/installation/mac/) | brew 둘 다, 네이티브 | 프로세스 2개, 설정 파일 3개(prom.yml, datasource, dashboard provider) | 예(`scrape_interval: 1s`, `min_refresh_interval=1s`, `timeInterval: 1s`) | Prom UI + Grafana | 예(uid 맞추면 그대로 로드) | 예, HTTP만(플래그로 켬) |
| [VictoriaMetrics](https://docs.victoriametrics.com/victoriametrics/single-server-victoriametrics/) (+Grafana) | brew, 네이티브 | 바이너리 1개(+Grafana) | 예(Prometheus 설정 형식. 1s 동작은 **UNVERIFIED**) | vmui (+Grafana) | Grafana 경유 예(MetricsQL 호환 **UNVERIFIED**) | 예, HTTP protobuf |
| [Prometheus 단독](https://prometheus.io/docs/prometheus/latest/configuration/configuration/) | brew, 네이티브 | 바이너리 1개 | 예 | 내장 그래프 | 아니오(JSON 못 씀. 쿼리는 복붙 가능) | 예, HTTP |
| [otel-lgtm](https://github.com/grafana/docker-otel-lgtm) | Docker/Podman/Apple container, arm64 이미지 | 컨테이너 1개, 이미지 ~887 MB | 예. 단 scrape 설정과 `timeInterval` 덮어쓰기 필요 | Grafana | 예(datasource uid 재설정 필요) | 예, gRPC+HTTP |
| [Alloy](https://grafana.com/docs/alloy/latest/troubleshoot/debug/) | brew, 네이티브 | 바이너리 1개. 저장소가 따로 필요 | 수집은 예. 자체 저장·차트 없음 | 디버그 UI(차트 아님) | 해당 없음(수집기) | 예(`otelcol.receiver.*`) |
| [OTel Collector contrib](https://github.com/open-telemetry/opentelemetry-collector-contrib/tree/main/receiver/hostmetricsreceiver) | darwin_arm64 tar(brew 없음) | 바이너리 1개. 저장소가 따로 필요 | 수집은 예 | 없음 | 해당 없음 | 예 |
| [otel-tui](https://github.com/ymtdzzz/otel-tui) | brew | 바이너리 1개 | OTLP는 앱 export 주기만큼. scrape는 5s 고정 | TUI | 아니오 | 예 |
| [otel-desktop-viewer](https://github.com/CtrlSpice/otel-desktop-viewer) | brew cask, dmg | 앱 1개 | OTLP는 앱 export 주기만큼 | 데스크톱·웹 | 아니오 | 예 |
| [Aspire Dashboard](https://aspire.dev/dashboard/standalone/) | Aspire CLI 또는 컨테이너 | 프로세스 1개 | OTLP는 앱 export 주기만큼 | 웹 | 아니오 | 예, gRPC+HTTP |
| [Jaeger v2](https://github.com/jaegertracing/jaeger) | darwin-arm64 tar | 바이너리 1개 | 해당 없음(traces) | 웹 | 아니오 | 예(traces) |
| [Netdata](https://github.com/netdata/netdata/blob/master/packaging/installer/methods/macos.md) | brew(Community tier) | 에이전트 서비스 | 예(`update_every: 1`) | 내장 | 아니오 | **UNVERIFIED** |
| [OpenObserve](https://openobserve.ai/downloads/) | darwin-arm64 tar(Enterprise 빌드) | 바이너리 1개 | **UNVERIFIED** | 내장 | 아니오(자체 대시보드) | 예(README "OpenTelemetry native") |
| [SigNoz](https://signoz.io/docs/install/docker/) | Docker compose | Docker 메모리 4 GB 이상 | **UNVERIFIED** | 내장 | 아니오 | 예 |
| [Perses](https://perses.dev/perses/docs/migration/) | brew tap, 네이티브 | 바이너리 1개 + 저장소 | 저장소에 따름 | 대시보드 | 변환 필요 | 해당 없음 |
| [Grafana Cloud Free](https://grafana.com/docs/grafana-cloud/cost-management-and-billing/understand-your-invoice/metrics-invoice/) | 해당 없음 | 이미 운영 중 | 사실상 아니오(DPM 과금) | Grafana | 예 | 예 |

### 11. 숏리스트 (opinion)
Docker 없이:
1. **Prometheus 단독 (brew)**: 가장 가볍다. 앱의 `/metrics`를 `scrape_interval: 1s`로 긁고 내장 그래프로 본다. 대시보드는 없다.
2. **Prometheus + Grafana (brew 둘 다)**: x2.json을 uid만 맞춰 프로비저닝한다. `min_refresh_interval = 1s`, datasource `timeInterval: 1s`를 넣는다. process-compose에 프로세스 2개를 추가하는 정도의 비용이다. 단 `namedprocess_*` 패널은 macOS에서 비고, 대체 지표 소스가 필요하다(§5).
3. **VictoriaMetrics 단일 바이너리 (+선택 Grafana)**: 수집, 저장, vmui가 바이너리 하나에 들어 있다. OTLP HTTP도 받는다. Grafana를 붙이면 2번과 같은 경로가 된다.

Docker 포함 최경량: **grafana/otel-lgtm** 단일 컨테이너. OTLP gRPC·HTTP, Prometheus, Loki, Grafana가 한 번에 뜬다. 1s 해상도와 x2.json 재사용에는 `prometheus.yaml`, datasource 파일(uid, `timeInterval`), dashboard provider 마운트가 필요하다. 이미지는 ~887 MB다.

## x2 로컬 진단 도구 조사: 런타임·프로파일링·프로세스 모니터 (2026-12-05)

범위: Prometheus식 metrics 이외의 개발 루프 도구. 대상 환경은 macOS 15 arm64, `process-compose up`, 프로세스 6개(hub, gw, node×4). x2는 현재 `src/log.rs`에서 `tracing_subscriber::fmt().with_env_filter(..).init()`을 쓴다.
버전·다운로드는 2026-12-05 기준 crates.io API(`https://crates.io/api/v1/crates/<name>`)에서 확인했다. "최근"은 crates.io의 recent_downloads(최근 90일)다.

### 1. 버전 표

| 도구 | 최신 버전 (날짜) | 전체 / 최근 다운로드 | 출처 |
|---|---|---|---|
| `console-subscriber` | 0.5.0 (2025-10-30) | 58.1M / 11.0M | [crates.io](https://crates.io/api/v1/crates/console-subscriber) |
| `tokio-console` (CLI) | 0.1.14 (2025-10-30) | 0.57M / 0.06M | [crates.io](https://crates.io/api/v1/crates/tokio-console) |
| `tokio-metrics` | 0.5.2 (2026-08-28) | 58.7M / 10.9M | [crates.io](https://crates.io/api/v1/crates/tokio-metrics) |
| `tracy-client` | 0.19.1 (2026-11-27) | 14.9M / 3.2M | [crates.io](https://crates.io/api/v1/crates/tracy-client) |
| `tracing-tracy` | 0.12.0 (2026-08-25) | 11.7M / 2.6M | [crates.io](https://crates.io/api/v1/crates/tracing-tracy) |
| Tracy profiler (GUI) | v0.15.0 (2026-11-05), Homebrew `tracy` 0.15.0 arm64_sequoia bottle | — | [GitHub release](https://github.com/wolfpld/tracy/releases/tag/v0.15.0), [brew](https://formulae.brew.sh/formula/tracy) |
| `puffin` / `puffin_http` / `puffin_viewer` | 0.20.0 / 0.17.0 / 0.23.0 (모두 2026-03-18) | 7.3M / 0.66M(http 최근) / 43K | [crates.io](https://crates.io/api/v1/crates/puffin) |
| `tracing-chrome` | 0.7.2 (2024-03-15) | 22.7M / 4.8M | [crates.io](https://crates.io/api/v1/crates/tracing-chrome) |
| `tracing-flame` | 0.2.0 (2021-12-17) | 9.9M / 1.7M | [crates.io](https://crates.io/api/v1/crates/tracing-flame) |
| `samply` | 0.13.1 (2025-02-01, 마지막 GitHub release) | 0.15M / 0.02M | [crates.io](https://crates.io/api/v1/crates/samply), [releases](https://github.com/mstange/samply/releases) |
| `flamegraph` (cargo-flamegraph) | 0.6.15 (2026-11-02) | 1.0M / 0.05M | [crates.io](https://crates.io/api/v1/crates/flamegraph) |
| `cargo-instruments` | 0.4.18 (2026-10-22) | 48K / 0.4K | [crates.io](https://crates.io/api/v1/crates/cargo-instruments) |
| `pprof` | 0.15.0 (2025-05-27) | 64.1M / 15.5M | [crates.io](https://crates.io/api/v1/crates/pprof) |
| `dhat` | 0.3.3 (2024-02-04) | 17.6M / 5.9M | [crates.io](https://crates.io/api/v1/crates/dhat) |
| `bottom` (btm) | 0.15.0 (2026-11-01) | — | [release](https://github.com/ClementTsang/bottom/releases), [brew](https://formulae.brew.sh/formula/bottom) |
| `process-compose` | v1.124.0 (2026-10-26) | — | [release](https://github.com/F1bonacc1/process-compose/releases) |

### 2. tokio-console + console-subscriber

- 보여 주는 것: task 목록("top(1) for tasks"), task 상세, resource(timer, mutex, mpsc 등). [README](https://github.com/tokio-rs/console#extremely-cool-and-amazing-screenshots)
- wire format에 task별 poll 시간 histogram, scheduled 시간 histogram, waker clone/drop 수가 있다. [tasks.proto](https://github.com/tokio-rs/console/blob/main/console-api/proto/tasks.proto)
- 경고(lint): `self-wakes`, `lost-waker`, `never-yielded`, `auto-boxed-future`, `large-future`. [README CLI help](https://github.com/tokio-rs/console#readme)
- 앱 요구사항: tokio `tracing` feature, `--cfg tokio_unstable`(`.cargo/config.toml`의 `[build] rustflags` 권장), `tokio=trace,runtime=trace` 타깃 활성화. [console-subscriber README](https://github.com/tokio-rs/console/blob/main/console-subscriber/README.md)
- `tokio_unstable` 유무를 오가면 전체 재빌드가 일어난다. [같은 README](https://github.com/tokio-rs/console/blob/main/console-subscriber/README.md)
- 기본값: `TOKIO_CONSOLE_BIND=127.0.0.1:6669`, `TOKIO_CONSOLE_RETENTION=3600s`, `TOKIO_CONSOLE_PUBLISH_INTERVAL=1000ms`. [Builder docs](https://docs.rs/console-subscriber/latest/console_subscriber/struct.Builder.html)
- CLI 설치는 `cargo install --locked tokio-console`, 기본 접속 대상은 localhost:6669. [README](https://github.com/tokio-rs/console#running-the-console)
- 기존 subscriber와 합성: `console_subscriber::spawn()`이 `Layer`를 돌려주고 `registry().with(console_layer).with(fmt::layer())`로 묶는다. [README](https://github.com/tokio-rs/console/blob/main/console-subscriber/README.md#adding-the-console-subscriber)
- x2 주의: 지금은 `EnvFilter`가 전역 필터다. 그대로 두면 `tokio=trace` 이벤트가 걸러진다. `EnvFilter`를 fmt layer 전용 per-layer filter로 옮겨야 한다. [tracing-subscriber per-layer filtering](https://docs.rs/tracing-subscriber/0.3.23/tracing_subscriber/layer/index.html#per-layer-filtering) — 변경은 `log::init` 한 곳.
- x2 주의: 프로세스 6개가 같은 6669를 쓸 수 없다. process-compose에서 프로세스마다 `TOKIO_CONSOLE_BIND`를 다르게 줘야 한다(위 Builder docs의 env). tokio-console 한 개는 대상 하나에 접속한다. **UNVERIFIED**(다중 대상 지원 여부를 문서에서 찾지 못함).
- 오버헤드: 공식 문서에 수치 없음. **UNVERIFIED**.
- macOS arm64: 별도 제약 문서 없음. **UNVERIFIED**(일반 Rust crate, 플랫폼 제한 표기 없음).

### 3. tokio 런타임 metrics, tokio-metrics, taskdump

- tokio 1.54.1 `RuntimeMetrics` stable 필드: `num_workers`, `num_alive_tasks`, `global_queue_depth`, `worker_total_busy_duration`, `worker_park_count`, `worker_park_unpark_count`(뒤 세 개는 `target_has_atomic=64` 한정). [docs.rs](https://docs.rs/tokio/1.54.1/tokio/runtime/struct.RuntimeMetrics.html)
- `tokio_unstable` 전용: `worker_poll_count`, `worker_mean_poll_time`, `poll_time_histogram_*`, `schedule_latency_histogram_*`, `worker_steal_count`, `worker_local_queue_depth`, `budget_forced_yield_count`, `spawned_tasks_count`, `remote_schedule_count`, `io_driver_ready_count`, blocking pool 관련 등. [같은 페이지](https://docs.rs/tokio/1.54.1/tokio/runtime/struct.RuntimeMetrics.html)
- `tokio-metrics`: `TaskMonitor`로 감싼 task의 poll 횟수·시간, slow poll 수, scheduled delay, idle 시간을 interval별로 준다. 예제는 500 ms 간격 출력이다. [README](https://github.com/tokio-rs/tokio-metrics#getting-started-with-task-metrics)
- `RuntimeMonitor`는 `rt` feature(기본 on). unstable 런타임 지표는 `tokio_unstable`이 필요하다. `metrics-rs-integration` feature로 `metrics` 생태계 exporter에 `tokio_` 접두사로 내보낸다. [README](https://github.com/tokio-rs/tokio-metrics#getting-started-with-runtime-metrics)
- `Handle::dump`(taskdump): `tokio_unstable` + **Linux** + `taskdump` feature + AArch64/x86/x86-64/s390x 한정. macOS에서는 쓸 수 없다. [docs.rs](https://docs.rs/tokio/1.54.1/tokio/runtime/struct.Handle.html#method.dump)
- 의미: 이 지표는 값을 주는 API다. 화면은 없다. 1초 출력은 `tracing::info!`로 찍거나 Tracy plot으로 보내야 한다(의견).

### 4. Tracy (`tracy-client`, `tracing-tracy`)

- Tracy: "real time, nanosecond resolution, remote telemetry, hybrid frame and sampling profiler". CPU zone, GPU, 메모리 할당, lock, context switch, plot을 지원한다. [README](https://github.com/wolfpld/tracy)
- 연결 모델: 앱(client)이 TCP 8086에서 listen하고 UDP로 존재를 broadcast한다. 프로파일러 UI가 접속한다. 포트가 차 있으면 다른 포트를 자동으로 시도하고, `TRACY_PORT` env로 바꿀 수 있다. [manual tracy.tex](https://github.com/wolfpld/tracy/blob/master/manual/tracy.tex) ("Changing network port")
- 기본은 모든 인터페이스에서 listen. `only-localhost` feature 또는 `TRACY_ONLY_LOCALHOST=1`로 제한한다. [manual](https://github.com/wolfpld/tracy/blob/master/manual/tracy.tex), [tracy-client features](https://docs.rs/tracy-client/0.19.1/tracy_client/)
- Plot: 숫자 값을 시간축 그래프로 그린다(Number/Memory/Percentage 형식). Rust에서는 `tracy_client::plot!`. [manual "Plotting data"](https://github.com/wolfpld/tracy/blob/master/manual/tracy.tex), [docs.rs](https://docs.rs/tracy-client/0.19.1/tracy_client/macro.plot.html)
- Frame: 고정 tick 루프 끝에서 `tracy_client::frame_mark()`를 부르면 tick이 frame이 된다. 구간 frame은 `non_continuous_frame!`. [docs.rs](https://docs.rs/tracy-client/0.19.1/tracy_client/)
- 메모리: `ProfiledAllocator`(global allocator 래퍼). [docs.rs](https://docs.rs/tracy-client/0.19.1/tracy_client/struct.ProfiledAllocator.html)
- Lock: Tracy C++ 쪽 `LockableBase` 기능이다. `tracy-client` crate 항목에 lock 타입이 없다. **UNVERIFIED**(Rust에서 lock 계측 불가로 추정).
- 오버헤드: zone 하나당 2.25 ns(x64 벤치마크). macOS는 "performance hit … higher than on other platforms"이고 종료 시 데이터가 잘린다. [manual "Apple woes"](https://github.com/wolfpld/tracy/blob/master/manual/tracy.tex)
- `tracing-tracy`: `registry().with(TracyLayer::default())`. span entry/exit만 기록한다. 다른 스레드에서 enter/exit하는 span과 순서가 뒤바뀐 span은 지원하지 않는다. plot과 메모리는 `tracy-client`를 직접 써야 한다. [docs.rs](https://docs.rs/tracing-tracy/0.12.0/tracing_tracy/)
- tokio multi-thread runtime에서 `.entered()` guard를 `.await` 너머로 들고 있으면 위 제약에 걸릴 수 있다. **UNVERIFIED**(추론).
- `enable` feature로만 켜도록 권장(네트워크 노출 때문). [README](https://github.com/nagisa/rust_tracy_client#important-note)
- 버전 결합: 프로토콜이 바뀌면 `tracy-client-sys`가 breaking bump한다. Tracy v0.15.0 ↔ `tracy-client-sys` 0.31.0 ↔ `tracy-client` 0.19.1 ↔ `tracing-tracy` 0.12.0. [Version support table](https://github.com/nagisa/rust_tracy_client#version-support-table)
- macOS 설치: Homebrew `tracy` 0.15.0(arm64_sequoia bottle) 또는 GitHub release의 `macos-0.15.0.zip`. 받은 바이너리는 `xattr -d com.apple.quarantine`가 필요하다. [brew](https://formulae.brew.sh/formula/tracy), [release](https://github.com/wolfpld/tracy/releases/tag/v0.15.0), [manual](https://github.com/wolfpld/tracy/blob/master/manual/tracy.tex)
- 녹화만 할 때는 `tracy-capture -o file.tracy`가 앱을 기다렸다가 저장한다. [Bevy profiling.md](https://github.com/bevyengine/bevy/blob/main/docs/profiling.md#commandline-capture-less-overhead)
- Bevy: 엔진 span을 `tracing`으로 남기고, `trace_tracy` / `trace_tracy_memory` / `trace_chrome` feature로 backend를 고른다. Tracy 버전은 `cargo tree | grep tracy`와 위 표로 맞춘다. 함수 단위 hot spot은 `cargo-flamegraph`. [docs/profiling.md](https://github.com/bevyengine/bevy/blob/main/docs/profiling.md)
- Veloren: 바이너리 crate의 `tracy` feature, `cargo tracy-server` alias로 서버를 띄우고 Tracy로 접속한다. Tracy 버전은 `Cargo.lock`의 `tracy_client`와 위 표로 맞춘다. [Veloren book](https://book.veloren.net/contributors/developers/performance-analysis.html)

### 5. puffin

- 모델: `profile_function!`/`profile_scope!` 매크로가 thread-local 스트림에 쓰고, 매 frame `GlobalProfiler::lock().new_frame()`. scope 비용 50–200 ns, 꺼져 있으면 M1에서 1 ns. [README](https://github.com/EmbarkStudios/puffin)
- 원격: `puffin_http::Server`(TCP) → `puffin_viewer --url 127.0.0.1:8585`. [puffin_viewer README](https://github.com/EmbarkStudios/puffin/tree/main/puffin_viewer)
- `tracing` span을 그대로 받지 않는다. 자체 매크로를 넣어야 한다(README 기준). `profiling` crate가 추상화 계층이다. [README](https://github.com/EmbarkStudios/puffin#other)
- 유지 상태: 저장소는 archive 아님. 마지막 crate 릴리스 2026-03-18, 마지막 커밋 2026-10-26(egui 0.37 갱신). [GitHub API](https://api.github.com/repos/EmbarkStudios/puffin), [commits](https://github.com/EmbarkStudios/puffin/commits/main)
- macOS: README의 오버헤드 수치가 M1 기준이다. viewer는 egui 앱이며 Linux만 별도 의존성을 적었다. macOS 전용 제약 문서는 없음.

### 6. tracing-chrome, tracing-flame

- `tracing-chrome`: `ChromeLayerBuilder::new().build()` → `trace-<ts>.json`. guard drop 시 기록 완료. `ui.perfetto.dev` 또는 `chrome://tracing`으로 연다. [docs.rs](https://docs.rs/tracing-chrome/0.7.2/tracing_chrome/) 실시간 아님, 사후 분석.
- `tracing-flame`: folded stack 텍스트 → `inferno-flamegraph`(또는 `--flamechart`)로 SVG. [docs.rs](https://docs.rs/tracing-flame/0.2.0/tracing_flame/) 마지막 릴리스 2021-12.
- 둘 다 Layer라서 fmt layer와 같이 `registry()`에 붙인다. 변경은 `log::init`뿐이다.

### 7. macOS 샘플링·힙 프로파일러

| 도구 | 방식 / UI | macOS arm64 | 실행 중 pid attach | 출처 |
|---|---|---|---|---|
| `samply` | 1 kHz 샘플링, Firefox Profiler UI(로컬 서버). macOS는 on-CPU+off-CPU 샘플 | 지원 | `samply record -p <pid>`. macOS는 `samply setup`으로 1회 self-codesign 필요 | [README](https://github.com/mstange/samply#readme), [cli.rs](https://github.com/mstange/samply/blob/main/samply/src/cli.rs) |
| `cargo-flamegraph` | macOS backend는 `xctrace`(dtrace 아님). SVG 출력 | 지원 | `flamegraph --pid` | [README](https://github.com/flamegraph-rs/flamegraph#installation), [v0.6.14 notes](https://github.com/flamegraph-rs/flamegraph/releases/tag/v0.6.14) |
| `cargo-instruments` | Xcode Instruments 템플릿(Time Profiler, Allocations, Leaks, System Trace). `.trace` 파일 | macOS 전용. Xcode 전체 설치 필요(CLT 부족) | README 사용법은 cargo로 실행만 다룸 | [README](https://github.com/cmyr/cargo-instruments) |
| `pprof` | in-process 신호 기반 샘플링, flamegraph/pprof protobuf 출력 | CI가 macos-latest에서 빌드. 런타임 동작 **UNVERIFIED** | 코드 내 API | [README](https://github.com/tikv/pprof-rs), [CI](https://github.com/tikv/pprof-rs/blob/master/.github/workflows/rust.yml) |
| `dhat` | global allocator 래퍼, 종료 시 파일 → DHAT viewer | "works on any platform" | 불가(코드 변경) | [docs.rs](https://docs.rs/dhat/0.3.3/dhat/) |

- `dhat`는 스스로 "experimental", 유지 우선순위 낮음이라고 적는다. [docs.rs](https://docs.rs/dhat/0.3.3/dhat/)
- Rust 바이너리는 release + debug info 프로필(`[profile.profiling] inherits="release" debug=true`)로 빌드하라고 samply가 권한다. [README](https://github.com/mstange/samply#turn-on-debug-info-for-full-stacks)
- cargo-flamegraph의 xctrace가 Xcode 전체 설치를 요구하는지는 README에 없다. **UNVERIFIED**.
- 예전 "dtrace + SIP" 주의는 현재 README에서 사라졌다(xctrace로 전환).

### 8. 로그

`tracing-subscriber`의 `json` 형식은 newline-delimited JSON이며 jq나 JSON log viewer로 보라고 문서가 적는다. [docs.rs Json](https://docs.rs/tracing-subscriber/0.3.23/tracing_subscriber/fmt/format/struct.Json.html) 로컬 viewer 예로 `lnav`는 format 파일을 만들면 JSON-lines를 파싱한다. [lnav formats](https://docs.lnav.org/en/latest/formats.html#json-lines) Rust 프로젝트에서 이 조합이 "흔하다"는 1차 근거는 찾지 못했다. **UNVERIFIED**. 의견: process-compose가 이미 stdout을 모으므로 로컬 루프에서는 바꿀 이유가 약하다.

### 9. 터미널 프로세스 모니터 (부하 테스트 중 CPU+RSS, 1초)

| 도구 | 프로세스별 CPU/메모리 | 갱신 주기 | 출처 |
|---|---|---|---|
| process-compose TUI | `CPU(U)`, `MEM(M)` 컬럼. 메모리는 gopsutil `MemoryInfo().RSS`, 자식 프로세스 합산. 합계 `RAM \| CPU` 표시 | `--ref-rate` 기본 1s, 자원은 `--slow-ref-rate` 기본 1s. `-S CPU`/`MEM` 정렬 | [CLI docs](https://github.com/F1bonacc1/process-compose/blob/main/www/docs/cli/process-compose_up.md), [proc-table.go](https://github.com/F1bonacc1/process-compose/blob/main/src/tui/proc-table.go), [process.go](https://github.com/F1bonacc1/process-compose/blob/main/src/app/process.go) |
| process-compose REST | `GET /processes` JSON에 `mem`, `cpu` 필드. 기본 포트 8080 | 요청 시점 값 | [client.md](https://github.com/F1bonacc1/process-compose/blob/main/www/docs/client.md), [types/process.go](https://github.com/F1bonacc1/process-compose/blob/main/src/types/process.go) |
| `bottom` (btm) | 프로세스 위젯, 정렬·검색·트리. macOS aarch64 지원 | `-r/--rate`, 기본 1000 ms | [README](https://github.com/ClementTsang/bottom#support), [options.rs](https://github.com/ClementTsang/bottom/blob/main/src/options.rs) |
| `htop` | 프로세스별 CPU/RES | `-d` 0.1초 단위, 최소 0.1 s | [htop.1](https://github.com/htop-dev/htop/blob/main/htop.1.in) |
| macOS `top` | `-stats pid,command,cpu,mem`, `-pid`로 대상 지정. `mem`=physical footprint | `-s` 기본 1 s | 로컬 `man top`(macOS 15) |

의견: x2는 이미 process-compose를 쓰므로 CPU/RSS 1초 확인은 추가 비용 0이다. 추세 그래프가 필요하면 btm.

### 10. 질문 → 도구 → x2 도입 비용

| 개발자 질문 | 답하는 도구 | x2 도입 비용 (의견) | 근거 |
|---|---|---|---|
| 어느 task가 poll이 느린가? 깨우지 않고 버려진 task는? | tokio-console(poll histogram, `lost-waker`, `never-yielded`) | 중: `tokio_unstable` + tokio `tracing` feature + `log::init`의 per-layer filter + 프로세스별 `TOKIO_CONSOLE_BIND` | [console-subscriber README](https://github.com/tokio-rs/console/blob/main/console-subscriber/README.md), [Builder](https://docs.rs/console-subscriber/latest/console_subscriber/struct.Builder.html) |
| 특정 task 묶음의 slow poll·scheduling delay 추이는? | `tokio-metrics` `TaskMonitor`(500 ms 간격 가능) | 소–중: spawn 지점을 `monitor.instrument()`로 감싸기 + 출력 경로 | [README](https://github.com/tokio-rs/tokio-metrics) |
| 런타임이 바쁜가(busy, queue depth)? | tokio `RuntimeMetrics` stable 필드 / `RuntimeMonitor` | 소: `tokio_unstable` 없이 가능(stable 필드만) | [docs.rs](https://docs.rs/tokio/1.54.1/tokio/runtime/struct.RuntimeMetrics.html) |
| sim tick 하나가 얼마나 걸리나, phase별로? | Tracy: tick 끝 `frame_mark()` + phase별 `tracing` span → `tracing-tracy` | 중: optional feature `tracy` + `log::init`에 layer + tick 루프에 frame_mark 1줄 + Tracy 0.15.0 설치 | [tracy-client](https://docs.rs/tracy-client/0.19.1/tracy_client/), [Bevy](https://github.com/bevyengine/bevy/blob/main/docs/profiling.md), [Veloren](https://book.veloren.net/contributors/developers/performance-analysis.html) |
| 같은 질문, 사후 파일로 | `tracing-chrome` → Perfetto | 소: `log::init`에 layer만 | [docs.rs](https://docs.rs/tracing-chrome/0.7.2/tracing_chrome/) |
| CPU는 어디에 쓰이나? | `samply record -p <pid>`(무계측) | 소: `samply setup` 1회 + debug info 프로필 | [samply README](https://github.com/mstange/samply#readme) |
| 같은 질문, Apple 도구로 / 시스템 콜·스레드 상태까지 | `cargo-instruments` Time Profiler / System Trace | 소–중: Xcode 전체 설치 | [README](https://github.com/cmyr/cargo-instruments) |
| 지금 초당 datagram 몇 개? | 앱 카운터 + Tracy `plot!`(tick마다 값) | 중: 카운터 코드 + Tracy 도입. 이 범주 도구 중 기존 계측만으로 답하는 것은 없음 | [manual "Plotting data"](https://github.com/wolfpld/tracy/blob/master/manual/tracy.tex) |
| 메모리가 늘고 있나? | process-compose TUI `MEM(M)`(RSS, 1 s), btm 그래프 | 0: 이미 있음 / btm 설치만 | [process.go](https://github.com/F1bonacc1/process-compose/blob/main/src/app/process.go), [bottom](https://github.com/ClementTsang/bottom) |
| 무엇이 메모리를 잡나? | Instruments Allocations/Leaks, `dhat`, Tracy `ProfiledAllocator` | 소(Instruments) / 중(dhat·Tracy: global allocator 교체) | [cargo-instruments](https://github.com/cmyr/cargo-instruments), [dhat](https://docs.rs/dhat/0.3.3/dhat/), [ProfiledAllocator](https://docs.rs/tracy-client/0.19.1/tracy_client/struct.ProfiledAllocator.html) |
| 멈춘 task가 어디서 기다리나(스택)? | `Handle::dump` — macOS 불가. 대안 tokio-console task 상세 | 해당 없음(Linux 전용) | [docs.rs](https://docs.rs/tokio/1.54.1/tokio/runtime/struct.Handle.html#method.dump) |

의견(우선순위): ① process-compose TUI(비용 0) ② samply(코드 0) ③ Tracy + `tracing-tracy`를 optional feature로(tick 시간·plot이 20 Hz 서버의 sub-second 질문에 가장 직접적) ④ tokio-console은 async 병목이 의심될 때만(`tokio_unstable` 재빌드 비용). puffin은 `tracing`과 따로 계측해야 해서 x2에는 이점이 적다.

