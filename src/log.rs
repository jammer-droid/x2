//! 로그 출력 설정. 라이브러리 코드는 `tracing` 매크로만 쓰고 `init`을 부르지 않는다. bin과 examples가 `main` 처음에 부른다.
//!
//! - 수준: `error`는 serve가 끝나는 실패, `warn`은 peer 하나에 생긴 실패(형식이 틀린 패킷, 송신 실패),
//!   `info`는 연결·끊김·shutdown, `debug`는 재전송 같은 패킷 단위 사건.
//! - peer 주소는 메시지 문자열에 넣지 않고 `peer` 필드로 싣는다.
//! - 연결·끊김 로그는 `Event`를 받은 앱이 남긴다. reason이 `Disconnected`에 실려 와서 한 번에 찍을 수 있다.

use tracing_subscriber::EnvFilter;

/// subscriber는 프로세스 전역에 하나만 존재해야 한다.
/// .init()은 두 번 호출하면 panic하므로, 테스트에서 호출하면 안 된다.
pub fn init() {
    // EnvFilter::try_from_default_env: 환경변수 RUST_LOG를 읽어서 필터로 만든다.
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
}
