//! 지표 노출 설정. 라이브러리 코드는 `metrics` 매크로만 쓰고 `init`을 부르지 않는다. bin이 `main`에서 부른다.

use std::net::SocketAddr;
use std::time::Duration;

use metrics_exporter_prometheus::PrometheusBuilder;
use metrics_process::Collector;

use crate::error::{Error, Result};

/// CPU 시간과 RSS를 다시 읽는 주기. 로컬 Prometheus의 scrape 주기와 같다.
const COLLECT_INTERVAL: Duration = Duration::from_secs(1);

/// recorder를 전역에 설치하고 `addr`에 `/metrics`를 연다. tokio 런타임 안에서 부른다.
/// recorder는 프로세스에 하나라 테스트에서 부르면 안 된다.
pub fn init(addr: SocketAddr) -> Result<()> {
    PrometheusBuilder::new()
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
