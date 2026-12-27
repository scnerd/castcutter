//! What the app does besides its window, which is in `main.rs` behind the `desktop` feature.

use editor_project::{Model, ModelFile, bring_over};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The app's identifier while it had no name of its own. Tauri names the app's folder by it.
const EARLIER: &str = "app.castcorder.editor";

/// Where the app keeps its things: `folder`, with what it kept under its earlier name brought
/// along the first time.
pub fn home(folder: PathBuf) -> PathBuf {
    let earlier = folder.with_file_name(EARLIER);
    match bring_over(&earlier, &folder) {
        Ok(_) => folder,
        // Better the old place than an empty app. The next start tries again.
        Err(_) => earlier,
    }
}

/// The speech model that the app keeps in `folder`.
pub fn model(folder: &Path) -> Model {
    Model::kept_in(&folder.join("models"), ModelFile::speech())
}

/// A file dialog the page asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// One Audition session to open.
    Session,
    /// Any number of recordings to open.
    Recordings,
    /// Where to write a session, starting from a suggestion.
    SaveSession(PathBuf),
    /// Where to write a folder, starting from a suggestion.
    SaveFolder(PathBuf),
}

impl Pick {
    /// Reads what the page sent: `{"what": ..., "path": ...}`.
    pub fn read(input: &Value) -> Option<Self> {
        let path = || PathBuf::from(input["path"].as_str().unwrap_or_default());
        Some(match input["what"].as_str()? {
            "session" => Self::Session,
            "recordings" => Self::Recordings,
            "save_session" => Self::SaveSession(path()),
            "save_folder" => Self::SaveFolder(path()),
            _ => return None,
        })
    }
}

/// The nearest folder of `path` that is there, for a dialog to start in.
pub fn start_in(path: &Path) -> Option<&Path> {
    path.ancestors().skip(1).find(|folder| folder.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s2_what_was_kept_under_the_earlier_name_is_there_or_the_earlier_place_is_used() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("app.castcutter.desktop");
        assert_eq!(home(folder.clone()), folder);

        let earlier = dir.path().join(EARLIER);
        std::fs::create_dir_all(earlier.join("projects")).unwrap();
        std::fs::write(earlier.join("projects/a.json"), "{}").unwrap();
        // Something that is no folder is in the way.
        std::fs::write(&folder, "").unwrap();
        assert_eq!(home(folder.clone()), earlier);
        std::fs::remove_file(&folder).unwrap();
        assert_eq!(home(folder.clone()), folder);
        assert!(folder.join("projects/a.json").is_file());
    }
}
