//! Bringing along what the app kept under its earlier name.

use crate::{ProjectError, Result};
use std::path::Path;

/// What the web view keeps for itself, and is of no use elsewhere.
const NOT_OURS: [&str; 1] = ["EBWebView"];
/// Moved last: once it is there, everything is.
const LAST: &str = "projects";

/// Copies everything the app kept in the folder `from` to `to`, unless `from` has nothing or `to`
/// is in use already. Answers whether it did. `from` stays as it is.
///
/// If it is cut short it starts over the next time, and `to` never looks as if it were in use.
pub fn bring_over(from: &Path, to: &Path) -> Result<bool> {
    if !from.join(LAST).is_dir() || to.join(LAST).exists() {
        return Ok(false);
    }
    let arriving = to.join("arriving");
    if arriving.exists() {
        std::fs::remove_dir_all(&arriving).map_err(ProjectError::about(arriving.display()))?;
    }
    copy(from, &arriving, &NOT_OURS)?;
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&arriving)? {
        names.push(entry?.file_name());
    }
    names.sort_by_key(|name| name == LAST);
    for name in names {
        let place = to.join(&name);
        // From a time before that was cut short.
        if place.is_dir() {
            std::fs::remove_dir_all(&place).map_err(ProjectError::about(place.display()))?;
        }
        std::fs::rename(arriving.join(&name), &place)
            .map_err(ProjectError::about(place.display()))?;
    }
    std::fs::remove_dir(&arriving)?;
    Ok(true)
}

fn copy(from: &Path, to: &Path, without: &[&str]) -> Result<()> {
    std::fs::create_dir_all(to).map_err(ProjectError::about(to.display()))?;
    for entry in std::fs::read_dir(from).map_err(ProjectError::about(from.display()))? {
        let entry = entry?;
        let (path, place) = (entry.path(), to.join(entry.file_name()));
        if without.iter().any(|name| entry.file_name() == *name) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            copy(&path, &place, &[])?;
        } else {
            std::fs::copy(&path, &place).map_err(ProjectError::about(path.display()))?;
        }
    }
    Ok(())
}
