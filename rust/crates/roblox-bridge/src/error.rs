//! Error values shared by the bridge API.

use std::fmt;

/// A bridge operation error.
///
/// The C++ API reports most failures through `std::string* error` out
/// parameters and null returns; the Rust port carries the same text in a
/// `Result`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Error {
    message: String,
}

impl Error {
    /// Build an error from a message.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// The error text.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

/// Bridge result type.
pub type Result<T> = std::result::Result<T, Error>;
