//! 지표 노출 설정. 라이브러리 코드는 `metrics` 매크로만 쓰고 `init`을 부르지 않는다. bin이 `main`에서 부른다.

use std::net::SocketAddr;
use std::time::Duration;

use metrics_exporter_prometheus::{Matcher, PrometheusBuilder};
use metrics_process::Collector;

use crate::error::{Error, Result};

/// CPU 시간과 RSS를 다시 읽는 주기. 로컬 Prometheus의 scrape 주기와 같다.
const COLLECT_INTERVAL: Duration = Duration::from_secs(1);

/// sim tick 지표의 bucket 경계(초). sim tick 예산 50ms가 가운데 경계다.
/// 경계를 정하지 않으면 exporter가 summary로 내어 node끼리 합치지 못한다.
const SIM_TICK_BUCKETS: [f64; 19] = [
    0.00005, 0.0001, 0.0002, 0.0005, 0.001, 0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0,
    2.0, 5.0, 10.0, 20.0, 50.0,
];

/// sim tick 하나를 처리한 시간(깬 때부터 flush한 뒤까지). world가 기록하고 `init`이 bucket을 정한다.
pub const SIM_TICK_DURATION: &str = "sim_tick_duration_seconds";
/// sim tick이 시작할 때부터 깬 때까지 늦은 시간.
pub const SIM_TICK_START_DELAY: &str = "sim_tick_start_delay_seconds";

pub(crate) fn prometheus_builder() -> PrometheusBuilder {
    let mut builder = PrometheusBuilder::new();
    for name in [SIM_TICK_DURATION, SIM_TICK_START_DELAY] {
        builder = builder
            .set_buckets_for_metric(Matcher::Full(name.into()), &SIM_TICK_BUCKETS)
            .expect("SIM_TICK_BUCKETS is not empty");
    }
    builder
}

/// recorder를 전역에 설치하고 `addr`에 `/metrics`를 연다. tokio 런타임 안에서 부른다.
/// recorder는 프로세스에 하나라 테스트에서 부르면 안 된다.
pub fn init(addr: SocketAddr) -> Result<()> {
    prometheus_builder()
        .with_http_listener(addr)
        .install()
        .map_err(|e| Error::Config(format!("metrics_addr {addr}: {e}")))?;
    let collector = Collector::default();
    collector.describe();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(COLLECT_INTERVAL);
        loop {
            interval.tick().await;
            collector.collect();
        }
    });
    Ok(())
}
