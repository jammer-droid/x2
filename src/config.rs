//! 프로세스 설정. 인스턴스마다 `--config <path>`로 TOML 파일 하나를 읽는다(ADR 0008).

use std::io;
use std::net::SocketAddr;

use serde::de::DeserializeOwned;
use tracing::info;

use crate::error::{Error, Result};

/// `--config <path>`의 파일을 읽는다. 인자나 파일이 없으면 `T::default()`이다.
pub fn load<T: DeserializeOwned + Default>() -> Result<T> {
    let Some(path) = std::env::args().skip_while(|a| a != "--config").nth(1) else {
        return Ok(T::default());
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text).map_err(|e| Error::Config(format!("{path}: {e}"))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            info!(path, "config not found, using defaults");
            Ok(T::default())
        }
        Err(e) => Err(e.into()),
    }
}

/// `host:port`를 IPv4 주소로 푼다. host는 IP나 DNS 이름이다. 보내는 소켓을 `0.0.0.0`에 bind하므로 IPv6 주소는 고르지 않는다.
pub async fn resolve(addr: &str) -> Result<SocketAddr> {
    tokio::net::lookup_host(addr)
        .await?
        .find(SocketAddr::is_ipv4)
        .ok_or(Error::Malformed("address has no IPv4"))
}
