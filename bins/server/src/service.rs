use serde::Deserialize;
use x2_host::{BoxError, Context, Service};

/// 단일 프로세스 서버. 아직은 종료 신호를 기다리기만 한다.
pub struct Server;

/// `[service]` 표. 항목은 기능을 넣을 때 더한다.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerConfig {}

impl Service for Server {
    type Config = ServerConfig;

    async fn start(&mut self, ctx: Context<ServerConfig>) -> Result<(), BoxError> {
        ctx.shutdown.cancelled().await;
        Ok(())
    }

    async fn shutdown(&mut self) {}
}
