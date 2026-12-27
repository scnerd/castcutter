//! Why something could not be done: in words for the person, and if something broke, with a code and
//! the cause, which can be looked up and passed on.

use editor_audio::AudioError;
use editor_sesx::SesxError;
use editor_words::WordsError;
use std::cell::RefCell;
use std::io::{self, ErrorKind};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;
use thiserror::Error;

/// Why something could not be done.
///
/// A plain text is a refusal: it says all there is to know, such as that a show needs a name. When
/// something broke, there is a [`Failure`] too.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{says}{}", .failure.as_ref().map(|f| format!(" [{f}]")).unwrap_or_default())]
pub struct ProjectError {
    says: String,
    failure: Option<Failure>,
}

/// What broke. Bug reports have this, and they are public: neither part ever has a path, a name,
/// something that was said, or an address that the person typed (S8).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{code}: {cause}")]
pub struct Failure {
    /// Listed in docs/errors.md.
    pub code: String,
    /// What the system, the server or the file said.
    pub cause: String,
}

impl ProjectError {
    /// Something broke. `says` is for the person only, `code` and `cause` for anyone.
    pub fn failed(
        says: impl Into<String>,
        code: impl Into<String>,
        cause: impl Into<String>,
    ) -> Self {
        Self {
            says: says.into(),
            failure: Some(Failure {
                code: code.into(),
                cause: cause.into(),
            }),
        }
    }

    /// The text for the person.
    pub fn says(&self) -> &str {
        &self.says
    }

    /// What broke, unless this only refuses something.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_ref()
    }

    /// Something on the disk could not be used. `what` is put in front.
    pub(crate) fn about(what: impl std::fmt::Display) -> impl Fn(io::Error) -> Self {
        move |error| {
            let (says, failure) = of_disk(&error);
            Self {
                says: format!("{what}: {says}"),
                failure: Some(failure),
            }
        }
    }
}

/// The error of the system below, if this one only wraps it. The wrappers add paths to the text, and
/// some of them give nothing but that text.
fn system(error: &io::Error) -> Option<io::Error> {
    let told = || {
        let text = error.to_string();
        let (_, number) = text.split_once("(os error ")?;
        number.split_once(')')?.0.parse().ok()
    };
    let number = error.raw_os_error().or_else(told)?;
    Some(io::Error::from_raw_os_error(number))
}

fn of_disk(error: &io::Error) -> (&'static str, Failure) {
    let system = system(error);
    // Windows has numbers of its own for a file that another program holds on to.
    let in_use = cfg!(windows)
        && (system.as_ref().and_then(io::Error::raw_os_error)).is_some_and(|n| n == 32 || n == 33);
    let (says, code) = match error.kind() {
        _ if in_use => ("another program is using it", "FILE-IN-USE"),
        ErrorKind::NotFound => ("it is not there", "FILE-NOT-FOUND"),
        ErrorKind::PermissionDenied => ("access is denied", "FILE-DENIED"),
        ErrorKind::ReadOnlyFilesystem => ("the disk is read-only", "FILE-READ-ONLY"),
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ("the disk is full", "FILE-DISK-FULL"),
        ErrorKind::AlreadyExists => ("it already exists", "FILE-EXISTS"),
        ErrorKind::UnexpectedEof => ("the file ends too early", "FILE-SHORT"),
        ErrorKind::InvalidData => ("the file is damaged", "FILE-DAMAGED"),
        _ => ("it could not be read or written", "FILE-FAILED"),
    };
    let cause = system.map_or_else(|| error.kind().to_string(), |e| e.to_string());
    let code = code.into();
    (says, Failure { code, cause })
}

impl From<io::Error> for ProjectError {
    fn from(error: io::Error) -> Self {
        Self::about("The app's own files or a folder")(error)
    }
}

impl From<serde_json::Error> for ProjectError {
    fn from(error: serde_json::Error) -> Self {
        // Its own text quotes what it could not read.
        let kind = match error.classify() {
            serde_json::error::Category::Io => "not readable",
            serde_json::error::Category::Syntax => "not JSON",
            serde_json::error::Category::Data => "another shape than expected",
            serde_json::error::Category::Eof => "ends too early",
        };
        Self::failed(
            "The app's own data could not be read.",
            "DATA-UNREADABLE",
            format!("{kind}, at line {} column {}", error.line(), error.column()),
        )
    }
}

impl From<AudioError> for ProjectError {
    fn from(error: AudioError) -> Self {
        let says = |path: &std::path::Path, why| format!("{}: {why}", path.display());
        match error {
            AudioError::Io { path, source }
            | AudioError::Wav {
                path,
                source: hound::Error::IoError(source),
            }
            | AudioError::Flac {
                path,
                source: claxon::Error::IoError(source),
            } => Self::about(path.display())(source),
            AudioError::Wav { path, source } => Self::failed(
                says(&path, "this WAV cannot be read or written"),
                "AUDIO-WAV",
                source.to_string(),
            ),
            AudioError::Flac { path, source } => Self::failed(
                says(&path, "this FLAC cannot be read"),
                "AUDIO-FLAC",
                source.to_string(),
            ),
            AudioError::PastEnd { ref path } => Self::failed(
                says(path, "the file is shorter than its clip"),
                "AUDIO-SHORT",
                "a clip asks for more audio than its file holds",
            ),
            // These say what is wrong with what was asked for.
            AudioError::UnknownKind { .. }
            | AudioError::Rate { .. }
            | AudioError::Channels { .. }
            | AudioError::SameName { .. }
            | AudioError::Exists { .. }
            | AudioError::TooLong { .. }
            | AudioError::Nothing
            | AudioError::Cut(_) => error.to_string().into(),
        }
    }
}

impl From<SesxError> for ProjectError {
    fn from(error: SesxError) -> Self {
        let says = error.to_string();
        match error {
            SesxError::Io(error) => Self::about("The session")(error),
            SesxError::Xml(error) => Self::failed(
                "This is not a readable Audition session.",
                "SESSION-XML",
                format!("not valid XML at {}", error.pos()),
            ),
            SesxError::Missing { what } => {
                Self::failed(says, "SESSION-INCOMPLETE", format!("no usable {what}"))
            }
            SesxError::Unsupported { what, .. } => Self::failed(says, "SESSION-UNSUPPORTED", what),
            SesxError::Markers => {
                Self::failed(says, "SESSION-MARKERS", "markers in an unknown form")
            }
            SesxError::OtherFolder => says.into(),
        }
    }
}

impl From<WordsError> for ProjectError {
    fn from(error: WordsError) -> Self {
        match error {
            WordsError::Audio(error) => error.into(),
            WordsError::Load(why) => Self::failed(
                "Whisper could not load the speech model.",
                "WHISPER-LOAD",
                why,
            ),
            WordsError::Whisper(why) => {
                Self::failed("Whisper failed on a recording.", "WHISPER-FAILED", why)
            }
        }
    }
}

macro_rules! refusals {
    ($($error:ty),*) => {$(
        impl From<$error> for ProjectError {
            fn from(error: $error) -> Self {
                Self {
                    says: error.to_string(),
                    failure: None,
                }
            }
        }
    )*};
}
refusals!(
    editor_core::CutError,
    editor_core::ReviewError,
    &str,
    String
);

thread_local! {
    /// Where the last panic on this thread was.
    static PLACE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Does something that must not take the app with it if it panics. The failure says where that was,
/// not the panic's own words, which may quote anything.
pub fn caught<T>(says: &str, work: impl FnOnce() -> crate::Result<T>) -> crate::Result<T> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let place = info.location().map(|at| {
                // The folders before these may be on somebody's own computer.
                let parts: Vec<_> = at.file().split(['/', '\\']).collect();
                let last = parts[parts.len().saturating_sub(3)..].join("/");
                format!("{last}:{}", at.line())
            });
            // The thread may be over already, and then nobody asks.
            let _ = PLACE.try_with(|last| *last.borrow_mut() = place);
            before(info);
        }));
    });
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        let place = PLACE.take().unwrap_or_else(|| "an unknown place".into());
        Err(ProjectError::failed(
            says,
            "APP-PANIC",
            format!("panic at {place}"),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn s9_a_failure_has_a_code_and_the_systems_own_cause_and_keeps_names_out_of_both() {
        let folder = tempfile::tempdir().unwrap();
        let gone = folder.path().join("Secret Guest");
        let of = |error: io::Error| ProjectError::about(gone.display())(error);
        // The second kind has the path in its own text.
        for error in [
            of(std::fs::read(gone.join("a.wav")).unwrap_err()),
            of(tempfile::NamedTempFile::new_in(&gone).unwrap_err()),
        ] {
            let failure = error.failure().unwrap();
            assert_eq!(failure.code, "FILE-NOT-FOUND");
            assert!(failure.cause.contains("(os error"), "{failure}");
            assert!(!failure.to_string().contains("Secret"), "{failure}");
            assert!(error.says().contains("Secret Guest"), "{error}");
        }

        let error = serde_json::from_str::<u8>("\"Secret Guest\"").unwrap_err();
        let error = ProjectError::from(error);
        assert!(!error.to_string().contains("Secret"), "{error}");
        assert_eq!(error.failure().unwrap().code, "DATA-UNREADABLE");
    }

    #[test]
    fn s9_a_refusal_has_no_code() {
        let refused = ProjectError::from("the show needs a name");
        assert_eq!(refused.failure(), None);
        assert_eq!(refused.to_string(), "the show needs a name");
    }

    #[test]
    fn s9_a_panic_is_told_by_its_place_and_not_its_words() {
        let error = caught("It broke.", || -> crate::Result<()> {
            panic!("Secret Guest")
        });
        let error = error.unwrap_err();
        assert_eq!(error.says(), "It broke.");
        let failure = error.failure().unwrap();
        assert_eq!(failure.code, "APP-PANIC");
        assert!(
            (failure.cause).starts_with("panic at editor-project/src/failure.rs:"),
            "{failure}"
        );
        assert_eq!(caught("", || Ok(1)), Ok(1));
    }

    /// Every code that is written out in the source. Those of a connection are put together from
    /// two halves (net.rs), and listed as such.
    #[test]
    fn s9_every_code_is_in_the_list() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let list = std::fs::read_to_string(root.join("docs/errors.md")).unwrap();
        let mut codes = Vec::new();
        for name in ["editor-project", "editor-ui", "editor-app"] {
            for file in std::fs::read_dir(root.join("crates").join(name).join("src")).unwrap() {
                let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
                let text = text.split("#[cfg(test)]").next().unwrap_or_default();
                let is_code = |text: &&str| {
                    let all = |c: char| c.is_ascii_uppercase() || c == '-';
                    text.len() > 4 && text.contains('-') && text.chars().all(all)
                };
                codes.extend(text.split('"').filter(is_code).map(String::from));
            }
        }
        assert!(codes.len() > 20, "{codes:?}");
        for code in codes {
            assert!(list.contains(&format!("`{code}`")), "{code} is not listed");
        }
    }
}
