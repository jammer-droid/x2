//! 프로세스를 띄우고 내리는 공통 골격. 게임 로직은 모른다.

mod config;
mod lifecycle;
mod logging;
mod service;

use std::path::PathBuf;
use std::process::ExitCode;

pub use service::{BoxError, Context, Service};

use lifecycle::{Exit, SHUTDOWN_GRACE};

/// 프로세스를 구동한다. 실행 파일의 `main`은 이 호출 하나다.
///
/// 유일한 실행 인자로 받은 TOML 설정 파일을 읽고, 로그를 초기화한 뒤 `service`를 돌린다.
/// SIGTERM이나 Ctrl-C를 받으면 종료 토큰을 내리고 `shutdown`까지 마친 뒤 끝난다.
/// `start`가 `Ok`로 끝나야 종료 코드가 0이다.
pub fn run<S: Service>(mut service: S) -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("tokio 런타임을 만들 수 없다: {error}");
            return ExitCode::FAILURE;
        }
    };

    let Some(path) = config_path() else {
        let program = std::env::args().next().unwrap_or_default();
        eprintln!("사용법: {program} <설정 파일.toml>");
        return ExitCode::FAILURE;
    };
    let config = match config::load::<S::Config>(&path) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };

    logging::init(&config.host);
    let signal = {
        let _runtime = runtime.enter();
        match shutdown_signal() {
            Ok(signal) => signal,
            Err(error) => {
                tracing::error!(%error, "종료 신호 감시를 시작할 수 없다");
                return ExitCode::FAILURE;
            }
        }
    };
    tracing::info!(config = %path.display(), "기동한다");

    let ctx = Context::new(config.service);
    let exit = runtime.block_on(lifecycle::drive(&mut service, ctx, signal, SHUTDOWN_GRACE));

    tracing::info!(?exit, "종료한다");
    // 토큰을 무시한 하위 task를 기다리지 않는다. 정리 시간은 drive에서 이미 썼다.
    runtime.shutdown_background();
    match exit {
        Exit::Clean => ExitCode::SUCCESS,
        Exit::Failed | Exit::Forced => ExitCode::FAILURE,
    }
}

/// 실행 인자가 설정 파일 경로 하나일 때만 그 경로를 돌려준다.
fn config_path() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (Some(path), None) => Some(path.into()),
        _ => None,
    }
}

/// SIGINT(Ctrl-C)나 SIGTERM 중 먼저 온 것에 끝나는 future. 두 신호 처리기를 여기서 바로
/// 설치하므로, 이 함수가 돌아온 뒤에 온 신호는 프로세스를 바로 죽이지 않는다.
/// tokio 런타임 안에서 불러야 한다.
fn shutdown_signal() -> std::io::Result<impl Future<Output = ()>> {
    use tokio::signal::unix::{SignalKind, signal};

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    Ok(async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
        }
    })
}
