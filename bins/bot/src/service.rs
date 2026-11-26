use serde::Deserialize;
use x2_host::{BoxError, Context, Service};

/// 부하 생성과 판정. 아직은 종료 신호를 기다리기만 한다.
pub struct Bot;

/// `[service]` 표. 항목은 기능을 넣을 때 더한다.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotConfig {}

impl Service for Bot {
    type Config = BotConfig;

    async fn start(&mut self, ctx: Context<BotConfig>) -> Result<(), BoxError> {
        ctx.shutdown.cancelled().await;
        Ok(())
    }

    async fn shutdown(&mut self) {}
}
