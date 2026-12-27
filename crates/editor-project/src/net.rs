//! What went wrong between this computer and a server, told apart as far as anyone can.

use crate::ProjectError;
use std::error::Error;
use std::fmt;
use std::io::{self, ErrorKind};

/// Why a server gave no good answer. [`Display`](fmt::Display) is the cause, without any address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    /// Its name has no address, as far as this computer can find out.
    Dns,
    /// It took too long.
    Timeout,
    /// Something at its address turned the connection down.
    Refused,
    /// There is no way to it.
    Unreachable(String),
    /// No secure connection could be made.
    Tls(String),
    /// It answered with this HTTP status.
    Status(u16),
    /// The connection ended halfway.
    Lost,
    /// Anything else.
    Other(String),
}

impl NetError {
    /// The second half of the code.
    fn code(&self) -> String {
        match self {
            Self::Dns => "DNS".into(),
            Self::Timeout => "TIMEOUT".into(),
            Self::Refused => "REFUSED".into(),
            Self::Unreachable(_) => "UNREACHABLE".into(),
            Self::Tls(_) => "TLS".into(),
            Self::Status(status) => format!("HTTP-{status}"),
            Self::Lost => "LOST".into(),
            Self::Other(_) => "NETWORK".into(),
        }
    }

    /// What it means for the person, and what to do.
    fn advice(&self) -> &'static str {
        match self {
            Self::Dns => "The server's address was not found. Check the internet connection.",
            Self::Timeout => "The server did not answer in time. Try again later.",
            Self::Refused => "The connection was refused. A firewall may be in the way.",
            Self::Unreachable(_) => {
                "The server could not be reached. Check the internet connection."
            }
            Self::Tls(_) => {
                "No secure connection could be made. A firewall or antivirus may be in the way."
            }
            Self::Status(401 | 403 | 407 | 451) => "The server or a firewall denied access.",
            Self::Status(404 | 410) => "The server does not have it.",
            Self::Status(429) => "The server had too many requests. Try again later.",
            Self::Status(500..) => "The server has a problem. Try again later.",
            Self::Lost => "The connection was lost. Try again.",
            Self::Status(_) | Self::Other(_) => "Something unexpected happened on the way.",
        }
    }

    /// The error for the person. `area` is the first half of the code, such as `MODEL`.
    pub fn failed(&self, what: &str, area: &str) -> ProjectError {
        ProjectError::failed(
            format!("{what} {}", self.advice()),
            format!("{area}-{}", self.code()),
            self.to_string(),
        )
    }

    /// Goes through an error and all that it was caused by. HTTP clients wrap what matters.
    pub fn of(error: &(dyn Error + 'static)) -> Self {
        let mut last = error;
        let mut next = Some(error);
        while let Some(error) = next {
            // hyper's word for it. What is below only has the system's text.
            if error.to_string().starts_with("dns error") {
                return Self::Dns;
            }
            last = error;
            next = error.source();
            if let Some(error) = error.downcast_ref::<io::Error>() {
                if let Some(known) = Self::of_io(error) {
                    return known;
                }
                // Its source is that of the error it wraps, which would be passed over.
                next = error.get_ref().map(|inner| inner as _).or(next);
            }
        }
        Self::Other(last.to_string())
    }

    fn of_io(error: &io::Error) -> Option<Self> {
        let text = error.to_string();
        // The standard library has no kind for this. The numbers are those of Windows.
        if text.starts_with("failed to lookup address information")
            || cfg!(windows) && matches!(error.raw_os_error(), Some(11001..=11004))
        {
            return Some(Self::Dns);
        }
        Some(match error.kind() {
            ErrorKind::TimedOut => Self::Timeout,
            ErrorKind::ConnectionRefused => Self::Refused,
            ErrorKind::NetworkUnreachable
            | ErrorKind::HostUnreachable
            | ErrorKind::NetworkDown
            | ErrorKind::AddrNotAvailable
            // What Windows says when a firewall on this computer blocks the app.
            | ErrorKind::PermissionDenied => Self::Unreachable(text),
            ErrorKind::ConnectionReset
            | ErrorKind::ConnectionAborted
            | ErrorKind::BrokenPipe
            | ErrorKind::UnexpectedEof => Self::Lost,
            // How a certificate that is not trusted comes out. The rest of the text has names.
            ErrorKind::InvalidData => Self::Tls(text.split(';').next()?.into()),
            _ => return None,
        })
    }
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Dns => f.write_str("DNS lookup failed"),
            Self::Timeout => f.write_str("timed out"),
            Self::Refused => f.write_str("connection refused"),
            Self::Status(status) => write!(f, "HTTP status {status}"),
            Self::Lost => f.write_str("connection closed early"),
            Self::Unreachable(why) | Self::Tls(why) | Self::Other(why) => f.write_str(why),
        }
    }
}

impl From<ureq::Error> for NetError {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(status) => Self::Status(status),
            ureq::Error::Timeout(_) => Self::Timeout,
            ureq::Error::HostNotFound => Self::Dns,
            ureq::Error::ConnectionFailed => Self::Unreachable("connection failed".into()),
            ureq::Error::Tls(why) => Self::Tls(why.into()),
            ureq::Error::Rustls(why) => {
                Self::Tls(why.to_string().split(';').next().unwrap_or_default().into())
            }
            ureq::Error::Io(error) => Self::of(&error),
            // The text of these can have the address in it.
            ureq::Error::BadUri(_) | ureq::Error::Http(_) => Self::Other("bad address".into()),
            error => Self::Other(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    /// Asks for `url` with no proxy, which would answer in the server's place.
    fn ask(url: &str) -> NetError {
        let agent = ureq::Agent::config_builder()
            .proxy(None)
            .timeout_global(Some(Duration::from_millis(500)))
            .build()
            .new_agent();
        let answer = agent.get(url).call();
        (answer.and_then(|mut a| a.body_mut().read_to_vec())).map_or_else(NetError::from, |_| {
            panic!("{url} works");
        })
    }

    /// A server that does `with` to the first one who calls.
    fn server(with: impl FnOnce(std::net::TcpStream) + Send + 'static) -> String {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap().to_string();
        std::thread::spawn(move || with(server.accept().unwrap().0));
        address
    }

    fn answers(with: &'static str) -> String {
        server(move |mut stream| {
            assert!(stream.read(&mut [0; 4096]).unwrap() > 0);
            stream.write_all(with.as_bytes()).unwrap();
        })
    }

    #[test]
    fn s9_what_goes_wrong_on_the_way_to_a_server_is_told_apart() {
        assert_eq!(ask("http://nowhere.invalid/"), NetError::Dns);

        let gone = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = gone.local_addr().unwrap();
        drop(gone);
        // Windows tries for two seconds before it says so.
        if !cfg!(windows) {
            assert_eq!(ask(&format!("http://{address}/")), NetError::Refused);
        }

        let slow = server(|stream| {
            std::thread::sleep(Duration::from_secs(2));
            drop(stream);
        });
        assert_eq!(ask(&format!("http://{slow}/")), NetError::Timeout);

        let busy = answers("HTTP/1.1 503 -\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(ask(&format!("http://{busy}/")), NetError::Status(503));

        let short = answers("HTTP/1.1 200 -\r\nContent-Length: 100\r\n\r\nshort");
        assert_eq!(ask(&format!("http://{short}/")), NetError::Lost);

        let plain = answers("this is not TLS, whatever it is that you asked for\r\n");
        let tls = ask(&format!("https://{plain}/"));
        assert!(matches!(tls, NetError::Tls(_)), "{tls:?}");
    }

    #[test]
    fn s9_what_an_error_wraps_is_found() {
        // As hyper-rustls has it.
        let lost = io::Error::other(io::Error::from(ErrorKind::UnexpectedEof));
        assert_eq!(NetError::of(&lost), NetError::Lost);
        let odd = io::Error::other(io::Error::other("odd"));
        assert_eq!(NetError::of(&odd), NetError::Other("odd".into()));
    }

    #[test]
    fn s9_the_code_says_what_was_tried_and_what_went_wrong() {
        let error = NetError::Status(404).failed("No update.", "UPDATE");
        assert_eq!(
            error.to_string(),
            "No update. The server does not have it. [UPDATE-HTTP-404: HTTP status 404]"
        );
    }
}
