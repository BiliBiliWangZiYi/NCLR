use std::fmt;

/// 物理库的通用错误类型。
///
/// 对应 Java 版的 `IllegalArgumentException` / `IllegalStateException`：
/// Java 里抛异常的地方在 Rust 里改成 `Result<_, PhysicsError>`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhysicsError {
    /// 参数非法（对应 Java 的 `IllegalArgumentException`）。
    InvalidArgument(String),
    /// 状态非法（对应 Java 的 `IllegalStateException`）。
    InvalidState(String),
    /// 索引越界。Rust 化后新增：Java 用对象引用不会越界，索引模型必须显式校验。
    IndexOutOfBounds { context: String, index: usize },
    /// 输出流写入失败（监视器/演示用）。
    Io(String),
}

impl PhysicsError {
    pub fn invalid_argument(message: impl Into<String>) -> Self {
        PhysicsError::InvalidArgument(message.into())
    }

    pub fn invalid_state(message: impl Into<String>) -> Self {
        PhysicsError::InvalidState(message.into())
    }

    pub fn index_out_of_bounds(context: impl Into<String>, index: usize) -> Self {
        PhysicsError::IndexOutOfBounds {
            context: context.into(),
            index,
        }
    }
}

impl fmt::Display for PhysicsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PhysicsError::InvalidArgument(message) => write!(f, "invalid argument: {message}"),
            PhysicsError::InvalidState(message) => write!(f, "invalid state: {message}"),
            PhysicsError::IndexOutOfBounds { context, index } => {
                write!(f, "index out of bounds: {context}[{index}]")
            }
            PhysicsError::Io(message) => write!(f, "io error: {message}"),
        }
    }
}

impl From<std::io::Error> for PhysicsError {
    fn from(error: std::io::Error) -> Self {
        PhysicsError::Io(error.to_string())
    }
}

impl std::error::Error for PhysicsError {}
