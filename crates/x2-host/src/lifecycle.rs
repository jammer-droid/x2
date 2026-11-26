//! `start`부터 `shutdown`까지의 순서와 정리 시간 상한.

use std::pin::pin;
use std::time::Duration;

use tokio::time::{Instant, timeout_at};

use crate::service::{Context, Service};

/// 종료 신호를 받거나 `start`가 끝난 뒤, `start`의 마무리와 `shutdown`에 허용하는 시간.
pub(crate) const SHUTDOWN_GRACE: Duration = Duration::from_secs(10);

/// 프로세스가 어떻게 끝났는가.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Exit {
    /// `start`가 `Ok`로 끝났고 `shutdown`까지 마쳤다.
    Clean,
    /// `start`가 `Err`로 끝났다. `shutdown`은 불렸다.
    Failed,
    /// 정리 시간 상한을 넘겼다.
    Forced,
}

/// `start`를 돌리다 `signal`이 끝나면 종료 토큰을 내리고, `start`의 마무리와 `shutdown`을
/// `grace` 안에 끝내게 한다.
pub(crate) async fn drive<S: Service>(
    service: &mut S,
    ctx: Context<S::Config>,
    signal: impl Future<Output = ()>,
    grace: Duration,
) -> Exit {
    let token = ctx.shutdown.clone();
    let (result, deadline) = {
        let mut start = pin!(service.start(ctx));
        tokio::select! {
            result = &mut start => (result, Instant::now() + grace),
            () = signal => {
                tracing::info!("종료 신호를 받았다");
                token.cancel();
                let deadline = Instant::now() + grace;
                match timeout_at(deadline, start).await {
                    Ok(result) => (result, deadline),
                    Err(_) => return forced(grace),
                }
            }
        }
    };
    token.cancel();
    if let Err(error) = &result {
        tracing::error!(%error, "start가 실패했다");
    }
    tracing::info!("shutdown을 부른다");
    if timeout_at(deadline, service.shutdown()).await.is_err() {
        return forced(grace);
    }
    match result {
        Ok(()) => Exit::Clean,
        Err(_) => Exit::Failed,
    }
}

fn forced(grace: Duration) -> Exit {
    tracing::error!(?grace, "정리 시간 상한을 넘겨 강제로 끝낸다");
    Exit::Forced
}

#[cfg(test)]
mod tests {
    use std::future::pending;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::service::BoxError;

    /// 종료 토큰을 기다리는 방식과 `start` 결과, `shutdown` 소요 시간을 고를 수 있는 Service.
    #[derive(Default)]
    struct Probe {
        start: Start,
        shutdown_takes: Duration,
        shutdown_called: Arc<AtomicBool>,
    }

    #[derive(Default)]
    enum Start {
        /// 토큰이 내려올 때까지 기다린 뒤 `Ok`.
        #[default]
        UntilToken,
        /// 바로 `Err`.
        Fail,
        /// 토큰을 무시하고 끝나지 않는다.
        Hang,
    }

    impl Service for Probe {
        type Config = ();

        async fn start(&mut self, ctx: Context<()>) -> Result<(), BoxError> {
            match self.start {
                Start::UntilToken => {
                    ctx.shutdown.cancelled().await;
                    Ok(())
                }
                Start::Fail => Err("verdict failed".into()),
                Start::Hang => pending().await,
            }
        }

        async fn shutdown(&mut self) {
            tokio::time::sleep(self.shutdown_takes).await;
            self.shutdown_called.store(true, Ordering::SeqCst);
        }
    }

    const GRACE: Duration = Duration::from_secs(5);

    #[tokio::test(start_paused = true)]
    async fn signal_cancels_token_then_shuts_down_cleanly() {
        let mut probe = Probe::default();
        let called = probe.shutdown_called.clone();

        let exit = drive(&mut probe, Context::new(()), async {}, GRACE).await;

        assert_eq!(exit, Exit::Clean);
        assert!(called.load(Ordering::SeqCst));
    }

    #[tokio::test(start_paused = true)]
    async fn start_error_fails_after_shutdown() {
        let mut probe = Probe {
            start: Start::Fail,
            ..Probe::default()
        };
        let called = probe.shutdown_called.clone();

        let exit = drive(&mut probe, Context::new(()), pending(), GRACE).await;

        assert_eq!(exit, Exit::Failed);
        assert!(called.load(Ordering::SeqCst));
    }

    #[tokio::test(start_paused = true)]
    async fn start_ignoring_the_token_is_forced_after_grace() {
        let mut probe = Probe {
            start: Start::Hang,
            ..Probe::default()
        };
        let began = tokio::time::Instant::now();

        let exit = drive(&mut probe, Context::new(()), async {}, GRACE).await;

        assert_eq!(exit, Exit::Forced);
        assert_eq!(began.elapsed(), GRACE);
    }

    #[tokio::test(start_paused = true)]
    async fn slow_shutdown_is_forced_after_grace() {
        let mut probe = Probe {
            shutdown_takes: GRACE * 2,
            ..Probe::default()
        };

        let exit = drive(&mut probe, Context::new(()), async {}, GRACE).await;

        assert_eq!(exit, Exit::Forced);
    }
}
