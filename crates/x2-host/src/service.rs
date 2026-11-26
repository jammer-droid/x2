use serde::de::DeserializeOwned;
use tokio_util::sync::CancellationToken;

/// `Service::start`가 실패를 알릴 때 쓰는 오류 타입.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// 각 프로세스가 구현하는 trait. 프레임워크와 프로세스 사이의 유일한 계약이다.
pub trait Service {
    /// 설정 파일의 `[service]` 표에서 읽는 프로세스별 설정.
    type Config: DeserializeOwned;

    /// 프로세스의 본 작업. 종료 토큰이 내려오면 스스로 정리하고 돌아와야 한다.
    /// `Err`를 돌려주면 프로세스 종료 코드가 0이 아니다.
    fn start(&mut self, ctx: Context<Self::Config>) -> impl Future<Output = Result<(), BoxError>>;

    /// `start`가 끝난 뒤 한 번 불린다. 종료 신호로 끝날 때도 불린다.
    fn shutdown(&mut self) -> impl Future<Output = ()>;
}

/// 프레임워크가 `Service`에 건네는 묶음.
#[non_exhaustive]
pub struct Context<C> {
    /// 설정 파일의 `[service]` 표.
    pub config: C,
    /// 종료 신호를 받으면 취소된다. 하위 task에 복제해 넘긴다.
    pub shutdown: CancellationToken,
}

impl<C> Context<C> {
    pub(crate) fn new(config: C) -> Self {
        Self {
            config,
            shutdown: CancellationToken::new(),
        }
    }
}
