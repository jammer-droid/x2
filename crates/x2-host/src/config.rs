//! 설정 파일 읽기. 공통 항목은 `[host]`, 프로세스별 항목은 `[service]` 표에 둔다.

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use tracing_subscriber::filter::LevelFilter;

/// 설정 파일 전체. `S`는 각 `Service`가 정의하는 프로세스별 설정이다.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Config<S> {
    pub host: HostConfig,
    pub service: S,
}

/// 모든 프로세스가 공통으로 가지는 설정.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct HostConfig {
    /// 로그와 지표에 붙는 프로세스 이름.
    pub name: String,
    #[serde(default = "default_log_level", deserialize_with = "deserialize_level")]
    pub log_level: LevelFilter,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum ConfigError {
    #[error("설정 파일 {path}을 읽을 수 없다: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("설정 파일 {path}의 형식이 잘못되었다: {source}")]
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
}

pub(crate) fn load<S: DeserializeOwned>(path: &Path) -> Result<Config<S>, ConfigError> {
    let text = std::fs::read_to_string(path).map_err(|source| ConfigError::Read {
        path: path.to_owned(),
        source,
    })?;
    toml::from_str(&text).map_err(|source| ConfigError::Parse {
        path: path.to_owned(),
        source,
    })
}

fn default_log_level() -> LevelFilter {
    LevelFilter::INFO
}

fn deserialize_level<'de, D: Deserializer<'de>>(de: D) -> Result<LevelFilter, D::Error> {
    let text = String::deserialize(de)?;
    text.parse().map_err(serde::de::Error::custom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Sample {
        port: u16,
    }

    fn write(text: &str) -> tempfile::NamedTempFile {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), text).unwrap();
        file
    }

    #[test]
    fn reads_host_and_service_sections() {
        let file =
            write("[host]\nname = \"server\"\nlog_level = \"debug\"\n\n[service]\nport = 7000\n");

        let config: Config<Sample> = load(file.path()).unwrap();

        assert_eq!(config.host.name, "server");
        assert_eq!(config.host.log_level, LevelFilter::DEBUG);
        assert_eq!(config.service.port, 7000);
    }

    #[test]
    fn log_level_defaults_to_info() {
        let file = write("[host]\nname = \"bot\"\n\n[service]\nport = 1\n");

        let config: Config<Sample> = load(file.path()).unwrap();

        assert_eq!(config.host.log_level, LevelFilter::INFO);
    }

    #[test]
    fn missing_file_is_a_read_error() {
        let dir = tempfile::tempdir().unwrap();

        let err = load::<Sample>(&dir.path().join("none.toml")).unwrap_err();

        assert!(matches!(err, ConfigError::Read { .. }), "{err:?}");
    }

    #[test]
    fn malformed_toml_is_a_parse_error() {
        let file = write("[host\nname = ");

        let err = load::<Sample>(file.path()).unwrap_err();

        assert!(matches!(err, ConfigError::Parse { .. }), "{err:?}");
    }

    #[test]
    fn rejects_unknown_keys_missing_keys_and_bad_values() {
        let cases = [
            (
                "unknown host key",
                "[host]\nname = \"s\"\nnmae = \"x\"\n[service]\nport = 1\n",
            ),
            ("missing name", "[host]\n[service]\nport = 1\n"),
            ("missing service", "[host]\nname = \"s\"\n"),
            (
                "bad log level",
                "[host]\nname = \"s\"\nlog_level = \"loud\"\n[service]\nport = 1\n",
            ),
            (
                "service type",
                "[host]\nname = \"s\"\n[service]\nport = \"x\"\n",
            ),
        ];
        for (label, text) in cases {
            let file = write(text);

            let err = load::<Sample>(file.path()).unwrap_err();

            assert!(matches!(err, ConfigError::Parse { .. }), "{label}: {err:?}");
        }
    }
}
