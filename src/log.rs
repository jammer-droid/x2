use tracing_subscriber::EnvFilter;

/// subscriber는 프로세스 전역에 하나만 존재해야 한다.
/// .init()은 두 번 호출하면 panic하므로, 테스트에서 호출하면 안 된다.
pub fn init() {
    // EnvFilter::try_from_default_env: 환경변수 RUST_LOG를 읽어서 필터로 만든다.
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
}
