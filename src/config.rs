//! 프로세스 설정. 인스턴스마다 `--config <path>`로 TOML 파일 하나를 읽는다(docs/specs/deployment.md).

use std::io;
use std::net::SocketAddr;

use serde::de::DeserializeOwned;
use tracing::info;

use crate::error::{Error, Result};

/// `--config <path>`의 파일과, 그 둘을 뺀 나머지 인자를 돌려준다. 인자나 파일이 없으면 설정은 `T::default()`이다.
pub fn load<T: DeserializeOwned + Default>() -> Result<(T, Vec<String>)> {
    let mut path = None;
    let mut rest = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--config" {
            path = args.next();
        } else {
            rest.push(a);
        }
    }
    let Some(path) = path else {
        return Ok((T::default(), rest));
    };
    let config = match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text).map_err(|e| Error::Config(format!("{path}: {e}")))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            info!(path, "config not found, using defaults");
            T::default()
        }
        Err(e) => return Err(e.into()),
    };
    Ok((config, rest))
}

/// `host:port`를 IPv4 주소로 푼다. host는 IP나 DNS 이름이다. 보내는 소켓을 `0.0.0.0`에 bind하므로 IPv6 주소는 고르지 않는다.
pub async fn resolve(addr: &str) -> Result<SocketAddr> {
    tokio::net::lookup_host(addr)
        .await?
        .find(SocketAddr::is_ipv4)
        .ok_or(Error::Malformed("address has no IPv4"))
}
