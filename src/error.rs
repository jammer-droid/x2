use std::fmt::Formatter;
use std::{fmt, io};

#[derive(Debug)] // std::error::Error가 Debug를 요구
pub enum Error {
    Io(io::Error),
    Malformed(&'static str),
    TooLarge,
    Closed,
    Timeout,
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
        }
    }
}

// x2::error::Error를 표준 에러로 취급한다.
impl std::error::Error for Error {}
