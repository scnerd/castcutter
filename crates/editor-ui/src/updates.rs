use crate::report::told;
use editor_project::ProjectError;
use serde_json::{Value, json};
use std::sync::{Mutex, PoisonError};

/// Where a newer version of the app is on its way here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Stage {
    /// Nobody looked yet, or nobody has to know what came of it.
    #[default]
    Idle,
    /// The app is looking for one.
    Checking,
    /// There is none.
    UpToDate,
    /// This version is being downloaded.
    Downloading(String),
    /// This version is here, and has yet to be installed.
    Ready(String),
    /// It is being installed.
    Installing,
    /// Why it did not work.
    Failed(ProjectError),
}

/// What the app says about its own updates. Finding and installing them is up to the window.
#[derive(Debug, Default)]
pub struct Updates {
    stage: Mutex<Stage>,
    /// Whether one that is here is installed when the app closes, with nobody asking.
    on_close: bool,
    /// Whether this build knows where betas are.
    beta: bool,
}

impl Updates {
    /// Nothing is known yet.
    pub fn new(on_close: bool, beta: bool) -> Self {
        Self {
            stage: Mutex::default(),
            on_close,
            beta,
        }
    }

    /// Whether to look for an update now. If so, that counts as begun, so nobody else does.
    pub fn begin(&self) -> bool {
        let mut stage = self.stage.lock().unwrap_or_else(PoisonError::into_inner);
        let free = matches!(*stage, Stage::Idle | Stage::UpToDate | Stage::Failed(_));
        if free {
            *stage = Stage::Checking;
        }
        free
    }

    /// Goes on to another stage.
    pub fn set(&self, stage: Stage) {
        *self.stage.lock().unwrap_or_else(PoisonError::into_inner) = stage;
    }

    /// What the page shows: a text, and what the button beside it does, if there is one.
    pub fn page(&self) -> Value {
        let stage = self.stage.lock().unwrap_or_else(PoisonError::into_inner);
        let (says, button) = match &*stage {
            Stage::Idle => (String::new(), Some("Check for updates")),
            Stage::Checking => ("Checking for updates".into(), None),
            Stage::UpToDate => ("Up to date".into(), Some("Check again")),
            Stage::Downloading(version) => (format!("Downloading version {version}"), None),
            Stage::Ready(version) if self.on_close => (
                format!("Version {version} is installed when you close the app."),
                Some("Restart to update"),
            ),
            Stage::Ready(version) => (
                format!("Version {version} is ready to install."),
                Some("Restart to update"),
            ),
            Stage::Installing => ("Installing the update".into(), None),
            Stage::Failed(why) => (why.says().into(), Some("Try again")),
        };
        let error = match &*stage {
            Stage::Failed(why) => told(why),
            _ => Value::Null,
        };
        json!({ "says": says, "button": button, "beta": self.beta, "error": error })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s3_only_one_at_a_time_looks_for_an_update_and_none_once_it_is_here() {
        let updates = Updates::new(true, true);
        assert!(updates.begin());
        assert!(!updates.begin());
        for stage in [
            Stage::Downloading("0.2.0".into()),
            Stage::Ready("0.2.0".into()),
            Stage::Installing,
        ] {
            updates.set(stage);
            assert!(!updates.begin());
        }
        for stage in [Stage::Idle, Stage::UpToDate, Stage::Failed("no".into())] {
            updates.set(stage);
            assert!(updates.begin());
        }
    }
}
