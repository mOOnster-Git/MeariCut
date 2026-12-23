//! 메아리컷 엔진. 화면(Tauri)과 떼어 두어 명령줄과 테스트에서도 그대로 쓴다.

pub mod license;
pub mod media;
pub mod model;
pub mod screen;
pub mod sound;
pub mod speech;
pub mod triggers;

use std::sync::atomic::{AtomicBool, Ordering};

/// 사용자에게 그대로 보여 줄 수 있는 오류
#[derive(Debug)]
pub enum Error {
    /// '그만두기'를 눌렀음
    Cancelled,
    Message(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Cancelled => write!(f, "그만두었어요."),
            Error::Message(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for Error {}

pub(crate) fn fail<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::Message(message.into()))
}

pub(crate) fn check_cancel(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        Err(Error::Cancelled)
    } else {
        Ok(())
    }
}
