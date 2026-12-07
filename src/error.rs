use std::fmt;

/// Everything that can go wrong while signing, sending or reading a Moamalat request.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// A required credential, named after its environment variable, is empty.
    MissingCredential(&'static str),
    /// The secure key is not an even-length hexadecimal string.
    InvalidKey,
    /// The request never reached Moamalat or its response could not be read.
    Transport(Box<dyn std::error::Error + Send + Sync>),
    /// Moamalat answered with an HTTP status other than `200`, with its `Message` when it sent one.
    Gateway(u16, Option<String>),
    /// The lookup did not match exactly one transaction, with Moamalat's `Message`.
    NotFound(Option<String>),
    /// Moamalat refused the operation with `Success: false`, with its `Message`.
    Declined(Option<String>),
    /// The response body is not the JSON object Moamalat documents.
    InvalidResponse(String),
}

impl Error {
    /// Moamalat's own `Message`, which the PHP package uses as its exception message.
    #[must_use]
    pub fn gateway_message(&self) -> Option<&str> {
        match self {
            Self::Gateway(_, message) | Self::NotFound(message) | Self::Declined(message) => {
                message.as_deref()
            }
            _ => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCredential(name) => {
                write!(formatter, "the Moamalat credential {name} is not set")
            }
            Self::InvalidKey => {
                formatter.write_str("the Moamalat secure key is not valid hexadecimal")
            }
            Self::Transport(error) => write!(formatter, "the Moamalat request failed: {error}"),
            Self::Gateway(status, Some(message)) => {
                write!(formatter, "Moamalat answered {status}: {message}")
            }
            Self::Gateway(status, None) => write!(formatter, "Moamalat answered {status}"),
            Self::NotFound(message) => formatter.write_str(
                message
                    .as_deref()
                    .unwrap_or("Moamalat found no matching transaction"),
            ),
            Self::Declined(message) => formatter.write_str(
                message
                    .as_deref()
                    .unwrap_or("Moamalat declined the request"),
            ),
            Self::InvalidResponse(reason) => {
                write!(formatter, "Moamalat sent an unexpected response: {reason}")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Transport(error) => Some(error.as_ref()),
            _ => None,
        }
    }
}
