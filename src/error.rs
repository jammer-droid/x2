//! crate 전체가 쓰는 에러 타입 하나.
//!
//! - 공개 함수는 `Result<T>`를 돌려준다. `io::Result`를 공개 시그니처에 쓰지 않는다.
//! - 연결 하나가 끊기는 것은 에러가 아니다. `Event::Disconnected`의 `DisconnectReason`으로 알린다.
//!   `Err`는 그 호출 전체가 더 돌 수 없을 때만 쓴다.
//! - 한 곳에서만 쓰는 에러 타입을 새로 만들지 않는다. 필요하면 `Error`에 variant를 더한다.

use std::fmt::Formatter;
use std::{fmt, io};

#[derive(Debug)] // std::error::Error가 Debug를 요구
pub enum Error {
    Io(io::Error),
    Malformed(&'static str),
    TooLarge,
    Closed,
    Timeout,
    Rejected,
    Config(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

// io::Error로부터 x2::error::Error를 만든다.
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::Malformed(m) => write!(f, "malformed: {m}"),
            Error::TooLarge => write!(f, "too large"),
            Error::Closed => write!(f, "connection closed"),
            Error::Timeout => write!(f, "timed out"),
            Error::Rejected => write!(f, "rejected"),
            Error::Config(m) => write!(f, "config: {m}"),
        }
    }
}

// x2::error::Error를 표준 에러로 취급한다.
impl std::error::Error for Error {}
