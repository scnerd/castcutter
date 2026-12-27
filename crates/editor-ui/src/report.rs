//! What a bug report has in it (S8). Reports are public, so it is only ever the version, the system
//! and the codes and causes of failures, which have nothing of the person's in them.

use editor_project::{Failure, ProjectError};
use serde_json::{Value, json};
use std::fmt::Write;
use std::time::{SystemTime, UNIX_EPOCH};

/// The issue form, whose field `details` is filled in.
const FORM: &str = "https://github.com/scnerd/castcutter/issues/new?template=bug_report.yml";
/// How many failures are kept.
const KEPT: usize = 8;
/// How much of a cause is told, in characters.
const CAUSE: usize = 100;
/// Windows does not open longer addresses.
const LONGEST: usize = 2000;

/// The last things that broke since the app started, the newest at the end.
#[derive(Debug, Default)]
pub(crate) struct Log(Vec<Entry>);

#[derive(Debug)]
struct Entry {
    at: SystemTime,
    what: Failure,
    times: u32,
}

impl Log {
    /// Remembers what broke. The same again only counts.
    pub(crate) fn note(&mut self, what: &Failure, at: SystemTime) {
        if let Some(last) = self.0.last_mut().filter(|last| last.what == *what) {
            last.times += 1;
            last.at = at;
            return;
        }
        if self.0.len() == KEPT {
            self.0.remove(0);
        }
        let what = what.clone();
        self.0.push(Entry { at, what, times: 1 });
    }

    /// The report without what broke, and that part by itself. `model` is how the speech model is.
    pub(crate) fn report(&self, model: &str) -> (String, String) {
        let system = os_info::get();
        let about = format!(
            "Castcutter {}\n{} {}, {}\nSpeech model: {model}",
            env!("CARGO_PKG_VERSION"),
            system.os_type(),
            system.version(),
            std::env::consts::ARCH,
        );
        let mut errors = String::new();
        for Entry { at, what, times } in &self.0 {
            let day = at.duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs()) % 86_400;
            let (hour, minute) = (day / 3600, day / 60 % 60);
            let cause: String = what.cause.chars().take(CAUSE).collect();
            _ = write!(errors, "\n{hour:02}:{minute:02} UTC {}: {cause}", what.code);
            if *times > 1 {
                _ = write!(errors, " ({times} times)");
            }
        }
        (about, errors)
    }
}

/// The page on GitHub that starts a bug report, with `details` filled in. Nothing is posted before
/// the person does that there.
pub fn report_url(details: &str) -> Result<String, ProjectError> {
    let mut url = format!("{FORM}&details=");
    for byte in details.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' => url.push(byte.into()),
            _ => _ = write!(url, "%{byte:02X}"),
        }
    }
    if url.len() > LONGEST {
        return Err(ProjectError::failed(
            "The report is too long to fill in. Leave out the errors.",
            "REPORT-LONG",
            format!("{} characters", url.len()),
        ));
    }
    Ok(url)
}

/// An error, for the page: `code` and `cause` only if something broke.
pub(crate) fn told(error: &ProjectError) -> Value {
    let failure = error.failure();
    json!({
        "says": error.says(),
        "code": failure.map(|f| &f.code),
        "cause": failure.map(|f| &f.cause),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn failure(code: &str, cause: &str) -> Failure {
        let error = ProjectError::failed("D:/Secret Guest/a.wav is gone", code, cause);
        error.failure().unwrap().clone()
    }

    #[test]
    fn s8_a_report_has_the_last_failures_and_nothing_the_person_was_told() {
        let mut log = Log::default();
        let at = |minutes: u64| UNIX_EPOCH + Duration::from_secs(60 * minutes);
        for n in 0..10 {
            log.note(&failure("FILE-FAILED", &format!("cause {n}")), at(n));
        }
        log.note(&failure("UPDATE-DNS", "DNS lookup failed"), at(61));
        log.note(
            &failure("UPDATE-DNS", "DNS lookup failed"),
            at(24 * 60 + 62),
        );
        let (about, errors) = log.report("ready");
        assert!(about.starts_with(concat!("Castcutter ", env!("CARGO_PKG_VERSION"), "\n")));
        assert!(
            !errors.contains("cause 2") && errors.starts_with("\n00:03 UTC FILE-FAILED: cause 3\n")
        );
        assert!(
            errors.ends_with("\n01:02 UTC UPDATE-DNS: DNS lookup failed (2 times)"),
            "{errors}"
        );
        assert!(!errors.contains("Secret"));
    }

    #[test]
    fn s8_the_address_has_exactly_the_details_and_the_longest_report_fits() {
        let url = report_url("Castcutter 1\n10:00 UTC A&B: 50%").unwrap();
        assert_eq!(
            url,
            format!("{FORM}&details=Castcutter%201%0A10%3A00%20UTC%20A%26B%3A%2050%25")
        );

        let mut log = Log::default();
        for n in 0..KEPT {
            log.note(
                &failure(
                    "SESSION-UNSUPPORTED",
                    &format!("{n}{}", "long cause ".repeat(50)),
                ),
                UNIX_EPOCH,
            );
        }
        let (about, errors) = log.report("ready");
        assert!(report_url(&(about + &errors)).is_ok());
        assert!(report_url(&"?".repeat(LONGEST)).is_err());
    }
}
