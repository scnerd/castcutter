//! Newer versions of the app: found, downloaded, checked and installed by Tauri's updater.
//!
//! Only a release build has the project's key and the address to look at (docs/release.md). Any
//! other build has no updates, and its page shows none.

use editor_app::{is_beta, newer};
use editor_project::{NetError, ProjectError};
use editor_ui::{Answer, Stage, Studio, Updates};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager, Url};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// How long to wait before looking again.
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// A Linux package needs a password, which nobody expects to be asked for on closing the app.
const ON_CLOSE: bool = !cfg!(target_os = "linux");

/// How long a server may take to say what the newest version is.
const PATIENCE: Duration = Duration::from_secs(30);

const NOT_FOUND: &str = "Could not check for updates.";
const NOT_DOWNLOADED: &str = "The update could not be downloaded.";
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

/// Where this build finds releases.
fn release_endpoint(app: &AppHandle) -> Option<String> {
    let updater = app.config().plugins.0.get("updater")?;
    updater["endpoints"][0].as_str().map(Into::into)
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

/// What an error of the updater means. `what` is what did not work.
fn explain(what: &str, error: &Error) -> ProjectError {
    let failed = |why: &str, code: &str, cause: &str| {
        ProjectError::failed(format!("{what} {why}"), code, cause)
    };
    let unsigned = |cause: &str| {
        let why = "It is not signed by Castcutter, so it was not used.";
        failed(why, "UPDATE-SIGNATURE", cause)
    };
    match error {
        Error::Reqwest(error) if error.is_decode() => failed(
            "The server gave an unexpected answer.",
            "UPDATE-ANSWER",
            "the list of versions is not JSON",
        ),
        Error::Reqwest(error) => of_client(error).failed(what, "UPDATE"),
        // All it says about a download is a text with the status in it.
        Error::Network(text) => {
            let status = text.split(' ').find_map(|word| word.parse().ok());
            let error = status.map_or(NetError::Other("download failed".into()), NetError::Status);
            error.failed(what, "UPDATE")
        }
        Error::TargetNotFound(_) | Error::TargetsNotFound(_) => failed(
            "It has no installer for this system.",
            "UPDATE-NO-INSTALLER",
            "not in the list of versions",
        ),
        Error::Minisign(error) => unsigned(&error.to_string()),
        Error::SignedVersionMismatch { signed, announced } => unsigned(&format!(
            "signed for version {signed}, offered as {announced}"
        )),
        Error::Base64(_) | Error::SignatureUtf8(_) | Error::MissingSignedVersion => {
            unsigned(&name(error))
        }
        Error::AuthenticationFailed => failed(
            "The password was not given.",
            "UPDATE-PASSWORD",
            &name(error),
        ),
        Error::Io(error) => failed(
            "A file could not be written.",
            "UPDATE-FILE",
            &error.kind().to_string(),
        ),
        error => failed(
            "Something unexpected happened.",
            "UPDATE-FAILED",
            &name(error),
        ),
    }
}

/// An error's own name in the code. Its text can have a path in it.
fn name(error: &Error) -> String {
    let all = format!("{error:?}");
    let name = all.split(|c: char| !c.is_alphanumeric()).next();
    name.unwrap_or_default().into()
}

/// What an error of the updater's HTTP client means.
fn of_client(error: &reqwest::Error) -> NetError {
    if error.is_timeout() {
        NetError::Timeout
    } else {
        NetError::of(error)
    }
}

/// What is wrong with the answer to a request for `url`, if anything is.
fn trouble_at(url: &str) -> Option<NetError> {
    // The same client as the updater's, since another may trust other certificates.
    let ask = async {
        let client = reqwest::Client::builder().timeout(PATIENCE).build()?;
        client.get(url).send().await
    };
    match tauri::async_runtime::block_on(ask) {
        Ok(answer) if answer.status().is_success() => None,
        Ok(answer) => Some(NetError::Status(answer.status().as_u16())),
        Err(error) => Some(of_client(&error)),
    }
}

/// The updater does not say what it was told instead of the newest version, so this asks once more.
fn no_answer(url: Option<&str>) -> ProjectError {
    match url.and_then(trouble_at) {
        // GitHub has no such page as long as nothing is published.
        Some(NetError::Status(404)) => ProjectError::failed(
            format!("{NOT_FOUND} No published version was found."),
            "UPDATE-NO-RELEASE",
            NetError::Status(404).to_string(),
        ),
        Some(error) => error.failed(NOT_FOUND, "UPDATE"),
        // It works by now.
        None => NetError::Other("no answer the first time".into()).failed(NOT_FOUND, "UPDATE"),
    }
}

/// Finds the newest release, or the newest beta if that is newer and wanted.
fn find(app: &AppHandle, beta: bool) -> Result<Option<Update>, ProjectError> {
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
fn find_at(app: &AppHandle, endpoints: Option<Vec<Url>>) -> Result<Option<Update>, ProjectError> {
    let url = match &endpoints {
        Some(endpoints) => endpoints.first().map(Url::to_string),
        None => release_endpoint(app),
    };
    let explain = |error| match error {
        Error::ReleaseNotFound => no_answer(url.as_deref()),
        error => explain(NOT_FOUND, &error),
    };
    let updater = app.updater_builder().timeout(PATIENCE);
    let updater = match endpoints {
        Some(endpoints) => updater.endpoints(endpoints).map_err(explain)?,
        None => updater,
    };
    // The setup program shows no window of its own.
    let updater = if cfg!(windows) {
        updater.installer_arg("/S")
    } else {
        updater
    };
    let updater = updater.build().map_err(explain)?;
    tauri::async_runtime::block_on(updater.check()).map_err(explain)
}

/// Downloads an update. This checks its signature too.
fn download(update: Update) -> Result<Downloaded, ProjectError> {
    let bytes = tauri::async_runtime::block_on(update.download(|_, _| {}, || {}))
        .map_err(|error| explain(NOT_DOWNLOADED, &error))?;
    Ok(Downloaded { update, bytes })
}

/// Finds and downloads an update. What goes wrong is only told to someone who `asked`: otherwise
/// the next look may well work.
fn look(app: &AppHandle, asked: bool) {
    let shared = app.state::<Shared>();
    let failed = |why: ProjectError| {
        app.state::<Studio>().note(&why);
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
        Err(why) => return failed(why),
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
        Err(why) => failed(why),
    }
}

/// Installs an update and starts it. On Windows the setup program does the second part, and this
/// only comes back if it did not start.
fn restart(app: &AppHandle, downloaded: Downloaded) {
    match downloaded.update.install(&downloaded.bytes) {
        Ok(()) => app.restart(),
        Err(error) => {
            let why = explain(NOT_INSTALLED, &error);
            app.state::<Studio>().note(&why);
            app.state::<Shared>().updates.set(Stage::Failed(why));
        }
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
