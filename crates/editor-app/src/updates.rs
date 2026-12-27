//! Newer versions of the app: found, downloaded, checked and installed by Tauri's updater.
//!
//! Only a release build has the project's key and the address to look at (docs/release.md). Any
//! other build has no updates, and its page shows none.

use editor_app::{is_beta, newer};
use editor_ui::{Answer, Stage, Studio, Updates};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager, Url};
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

    /// Forgets a beta that is here.
    fn drop_beta(&self) {
        let mut place = (self.downloaded.lock()).unwrap_or_else(PoisonError::into_inner);
        if place.as_ref().is_some_and(|d| is_beta(&d.update.version)) {
            *place = None;
            self.updates.set(Stage::Idle);
        }
    }

    /// Puts another one in place of the one that was there.
    fn keep(&self, downloaded: Option<Downloaded>) -> Option<Downloaded> {
        let mut place = (self.downloaded.lock()).unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut place, downloaded)
    }
}

/// Where this build finds betas: `plugins.updater.betaEndpoints`, which Tauri leaves alone.
fn beta_endpoints(app: &AppHandle) -> Vec<Url> {
    let updater = app.config().plugins.0.get("updater");
    let given = updater.and_then(|updater| updater["betaEndpoints"].as_array());
    (given.into_iter().flatten())
        .filter_map(|url| url.as_str()?.parse().ok())
        .collect()
}

/// Whether the person wants betas.
fn wants_beta(app: &AppHandle) -> bool {
    app.state::<Studio>().preferences().beta
}

/// Gets the updater ready, if this build has one.
pub fn register(app: &AppHandle) -> tauri::Result<()> {
    if app.config().plugins.0.contains_key("updater") {
        app.plugin(tauri_plugin_updater::Builder::new().build())?;
        app.manage(Shared {
            updates: Updates::new(ON_CLOSE, !beta_endpoints(app).is_empty()),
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

/// Goes by what the person now wants: a beta that they no longer want is dropped, and what they do
/// want is looked for.
pub fn track(app: &AppHandle) -> Answer {
    let Some(shared) = app.try_state::<Shared>() else {
        return Answer::refused(404, "this build has no updates");
    };
    if !wants_beta(app) {
        shared.drop_beta();
    }
    if shared.updates.begin() {
        let app = app.clone();
        std::thread::spawn(move || look(&app, true));
    }
    Answer::json(&shared.updates.page())
}

/// Finds the newest release, or the newest beta if that is newer and wanted.
fn find(app: &AppHandle, beta: bool) -> tauri_plugin_updater::Result<Option<Update>> {
    let release = find_at(app, None);
    let endpoints = beta_endpoints(app);
    if !beta || endpoints.is_empty() {
        return release;
    }
    match (release, find_at(app, Some(endpoints))) {
        (Ok(release), Ok(beta)) => Ok(newer(release, beta, |update| &update.version)),
        // One of the two is better than none.
        (Ok(Some(update)), Err(_)) | (Err(_), Ok(Some(update))) => Ok(Some(update)),
        (Err(error), _) | (_, Err(error)) => Err(error),
    }
}

/// Finds an update at `endpoints`, or where releases are.
fn find_at(
    app: &AppHandle,
    endpoints: Option<Vec<Url>>,
) -> tauri_plugin_updater::Result<Option<Update>> {
    let updater = app.updater_builder();
    let updater = match endpoints {
        Some(endpoints) => updater.endpoints(endpoints)?,
        None => updater,
    };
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
    let update = match find(app, wants_beta(app)) {
        Ok(Some(update)) => update,
        Ok(None) => return shared.updates.set(Stage::UpToDate),
        Err(_) => return failed(NOT_FOUND),
    };
    let version = update.version.clone();
    shared.updates.set(Stage::Downloading(version.clone()));
    match download(update) {
        Ok(downloaded) => {
            // In this order: `track` may drop it at any moment.
            shared.updates.set(Stage::Ready(version));
            shared.keep(Some(downloaded));
            // They may have changed their mind meanwhile.
            if !wants_beta(app) {
                shared.drop_beta();
            }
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
/// the app is gone before this has anything to say. With `beta` it takes betas too.
pub fn try_updating(app: &AppHandle, beta: bool) -> String {
    let work = || -> Result<String, String> {
        if app.try_state::<Shared>().is_none() {
            return Err("this build has no updates".into());
        }
        let update = find(app, beta).map_err(|e| e.to_string())?;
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
