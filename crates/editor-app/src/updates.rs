//! Newer versions of the app: found, downloaded, checked and installed by Tauri's updater.
//!
//! Only a release build has the project's key and the address to look at (docs/release.md). Any
//! other build has no updates, and its page shows none.

use editor_ui::{Answer, Stage, Studio, Updates};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

/// How long to wait before looking again.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// A Linux package needs a password, which nobody expects to be asked for on closing the app.
const ON_CLOSE: bool = !cfg!(target_os = "linux");

const NOT_FOUND: &str = "Could not check for updates. Check the internet connection.";
const NOT_DOWNLOADED: &str = "The update could not be downloaded. Check the internet connection.";
const NOT_INSTALLED: &str = "The update could not be installed.";

/// An update that is here and was signed with the project's key.
struct Downloaded {
    update: Update,
    bytes: Vec<u8>,
}

struct Shared {
    updates: Updates,
    downloaded: Mutex<Option<Downloaded>>,
}

impl Shared {
    fn take(&self) -> Option<Downloaded> {
        self.keep(None)
    }

    /// Puts another one in place of the one that was there.
    fn keep(&self, downloaded: Option<Downloaded>) -> Option<Downloaded> {
        let mut place = (self.downloaded.lock()).unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut place, downloaded)
    }
}

/// Gets the updater ready, if this build has one.
pub fn register(app: &AppHandle) -> tauri::Result<()> {
    if app.config().plugins.0.contains_key("updater") {
        app.plugin(tauri_plugin_updater::Builder::new().build())?;
        app.manage(Shared {
            updates: Updates::new(ON_CLOSE),
            downloaded: Mutex::default(),
        });
    }
    Ok(())
}

/// Looks for an update now and then, for as long as the person wants that.
pub fn watch(app: &AppHandle) {
    if app.try_state::<Shared>().is_none() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            if app.state::<Studio>().preferences().updates && app.state::<Shared>().updates.begin()
            {
                look(&app, false);
            }
            std::thread::sleep(EVERY);
        }
    });
}

/// Says how far an update is. With `act` it first does what the page's button says.
pub fn answer(app: &AppHandle, studio: &Studio, act: bool) -> Answer {
    let Some(shared) = app.try_state::<Shared>() else {
        return Answer::refused(404, "this build has no updates");
    };
    if act && shared.updates.begin() {
        let app = app.clone();
        std::thread::spawn(move || look(&app, true));
    } else if act {
        if studio.is_busy() {
            return Answer::refused(
                409,
                "Castcutter is still working. Try again when it is done.",
            );
        }
        if let Some(downloaded) = shared.take() {
            shared.updates.set(Stage::Installing);
            let app = app.clone();
            std::thread::spawn(move || restart(&app, downloaded));
        }
    }
    Answer::json(&shared.updates.page())
}

/// Finds an update.
fn find(app: &AppHandle) -> tauri_plugin_updater::Result<Option<Update>> {
    let updater = app.updater_builder();
    // The setup program shows no window of its own.
    let updater = if cfg!(windows) {
        updater.installer_arg("/S")
    } else {
        updater
    };
    tauri::async_runtime::block_on(updater.build()?.check())
}

/// Downloads an update. This checks its signature too.
fn download(update: Update) -> tauri_plugin_updater::Result<Downloaded> {
    let bytes = tauri::async_runtime::block_on(update.download(|_, _| {}, || {}))?;
    Ok(Downloaded { update, bytes })
}

/// Finds and downloads an update. What goes wrong is only told to someone who `asked`: otherwise
/// the next look may well work.
fn look(app: &AppHandle, asked: bool) {
    let shared = app.state::<Shared>();
    let failed = |why| {
        let stage = if asked {
            Stage::Failed(why)
        } else {
            Stage::Idle
        };
        shared.updates.set(stage);
    };
    let update = match find(app) {
        Ok(Some(update)) => update,
        Ok(None) => return shared.updates.set(Stage::UpToDate),
        Err(_) => return failed(NOT_FOUND),
    };
    let version = update.version.clone();
    shared.updates.set(Stage::Downloading(version.clone()));
    match download(update) {
        Ok(downloaded) => {
            shared.keep(Some(downloaded));
            shared.updates.set(Stage::Ready(version));
        }
        Err(_) => failed(NOT_DOWNLOADED),
    }
}

/// Installs an update and starts it. On Windows the setup program does the second part, and this
/// only comes back if it did not start.
fn restart(app: &AppHandle, downloaded: Downloaded) {
    match downloaded.update.install(&downloaded.bytes) {
        Ok(()) => app.restart(),
        Err(_) => app
            .state::<Shared>()
            .updates
            .set(Stage::Failed(NOT_INSTALLED)),
    }
}

/// Installs an update that is here, as the app closes.
pub fn install_on_close(app: &AppHandle) {
    let Some(shared) = app.try_state::<Shared>() else {
        return;
    };
    let busy = (app.try_state::<Studio>()).is_some_and(|studio| studio.is_busy());
    if !ON_CLOSE || busy {
        return;
    }
    if let Some(Downloaded { update, bytes }) = shared.take() {
        // If it fails, the next start finds the update again.
        let _ = update.restart_after_install(false).install(bytes);
    }
}

/// Finds, downloads and installs an update, to see that all of it works on this machine. On Windows
/// the app is gone before this has anything to say.
pub fn try_updating(app: &AppHandle) -> String {
    let work = || -> Result<String, String> {
        if app.try_state::<Shared>().is_none() {
            return Err("this build has no updates".into());
        }
        let update = find(app).map_err(|e| e.to_string())?;
        let Downloaded { update, bytes } =
            download(update.ok_or("there is none")?).map_err(|e| e.to_string())?;
        println!("UPDATE_DOWNLOADED {}", update.version);
        let version = update.version.clone();
        let update = update.restart_after_install(false);
        update.install(bytes).map_err(|e| e.to_string())?;
        Ok(version)
    };
    match work() {
        Ok(version) => format!("OK {version}"),
        Err(error) => format!("FAILED {error}"),
    }
}
