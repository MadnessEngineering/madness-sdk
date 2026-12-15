use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// 401/403: no token, or one the service doesn't accept.
    Unauthorized,
    /// Any other HTTP failure status, with what the server said.
    Http { status: u16, body: String },
    /// Couldn't reach the server (DNS, TLS, connection, timeout).
    Transport(String),
    /// The server answered, but not with the JSON-RPC this client expects.
    Protocol(String),
    /// JSON-RPC error, or a tool result marked `isError`: the message.
    Tool(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unauthorized => {
                write!(
                    f,
                    "Omnispindle refused the request: no token, or not one it accepts (OMNISPINDLE_TOKEN)"
                )
            }
            Error::Http { status, body } => write!(f, "Omnispindle answered HTTP {status}: {body}"),
            Error::Transport(e) => write!(f, "couldn't reach Omnispindle: {e}"),
            Error::Protocol(e) => write!(f, "unexpected reply from Omnispindle: {e}"),
            Error::Tool(e) => write!(f, "Omnispindle: {e}"),
        }
    }
}

impl std::error::Error for Error {}
