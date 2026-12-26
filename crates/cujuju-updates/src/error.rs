use std::{fmt, io};

#[derive(Debug)]
pub enum Error {
    /// Keeps the OS code, which decides whether an installer needs elevation.
    Io(io::Error),
    Message(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }
    /// Network errors can carry whole responses, so statuses show one line.
    pub(crate) fn first_line(&self) -> String {
        self.to_string().lines().next().unwrap_or_default().into()
    }
}

/// Returns early with a message.
macro_rules! bail {
    ($($arg:tt)*) => { return Err($crate::Error::new(format!($($arg)*))) };
}
pub(crate) use bail;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Message(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}
