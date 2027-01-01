//! 全模组统一错误类型：所有可恢复错误通过 `Result` 传递，严禁在运行路径上 panic。

use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
#[allow(dead_code)] // 协议/网络/音频等变体供阶段三业务模块返回具体错误使用，均带单测覆盖。
pub enum Error {
    Io(std::io::Error),
    Json(serde_json::Error),
    Config(String),
    Protocol(String),
    Network(String),
    Audio(String),
    Decode(String),
    SourceAccess(String),
    InvalidArgument(String),
    ChannelClosed,
    QueueFull,
    PoolShuttingDown,
    Cancelled,
}

#[allow(dead_code)] // 业务模块在阶段三使用的便捷构造器。
impl Error {
    pub fn cancelled() -> Self {
        Error::Cancelled
    }

    pub fn is_cancelled(&self) -> bool {
        matches!(self, Error::Cancelled)
    }

    pub fn is_timeout_like(&self) -> bool {
        match self {
            Error::Io(e) => matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock),
            Error::Network(msg) | Error::SourceAccess(msg) => {
                let lower = msg.to_ascii_lowercase();
                lower.contains("timeout") || lower.contains("timed out")
            }
            _ => false,
        }
    }

    pub fn config(msg: impl Into<String>) -> Self {
        Error::Config(msg.into())
    }

    pub fn protocol(msg: impl Into<String>) -> Self {
        Error::Protocol(msg.into())
    }

    pub fn network(msg: impl Into<String>) -> Self {
        Error::Network(msg.into())
    }

    pub fn audio(msg: impl Into<String>) -> Self {
        Error::Audio(msg.into())
    }

    pub fn decode(msg: impl Into<String>) -> Self {
        Error::Decode(msg.into())
    }

    pub fn source_access(msg: impl Into<String>) -> Self {
        Error::SourceAccess(msg.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "IO error: {e}"),
            Error::Json(e) => write!(f, "JSON error: {e}"),
            Error::Config(msg) => write!(f, "config error: {msg}"),
            Error::Protocol(msg) => write!(f, "protocol error: {msg}"),
            Error::Network(msg) => write!(f, "network error: {msg}"),
            Error::Audio(msg) => write!(f, "audio error: {msg}"),
            Error::Decode(msg) => write!(f, "decode error: {msg}"),
            Error::SourceAccess(msg) => write!(f, "source access error: {msg}"),
            Error::InvalidArgument(msg) => write!(f, "invalid argument: {msg}"),
            Error::ChannelClosed => write!(f, "message channel closed"),
            Error::QueueFull => write!(f, "background task queue is full"),
            Error::PoolShuttingDown => write!(f, "background worker pool is shutting down"),
            Error::Cancelled => write!(f, "operation cancelled"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            Error::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Error::Io(value)
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Error::Json(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_and_source_are_safe() {
        let io_err = Error::from(std::io::Error::new(std::io::ErrorKind::NotFound, "missing file"));
        assert!(io_err.to_string().contains("missing file"));
        assert!(std::error::Error::source(&io_err).is_some());

        let bad_json: Result<serde_json::Value> =
            serde_json::from_str("{invalid").map_err(Error::from);
        let json_err = bad_json.expect_err("invalid JSON must fail");
        assert!(matches!(json_err, Error::Json(_)));
        assert!(!json_err.is_cancelled());

        assert!(Error::cancelled().is_cancelled());
        assert!(Error::QueueFull.to_string().contains("queue"));
    }
}
