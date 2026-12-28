//! Castcutter's window. The page asks the app itself for everything, in the window:
//! nothing listens on the network.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod updates;

use editor_app::{Pick, home, model, start_in};
use editor_audio::Source;
use editor_project::ProjectError;
use editor_ui::{Answer, Studio, report_url};
use editor_words::{Listener, PROMPT};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::http::{Response, header};
use tauri::{AppHandle, DragDropEvent, Manager, RunEvent, WebviewUrl, WindowEvent};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;

/// The page's address. Windows and Android web views want a web address for it, which Tauri makes.
const SCHEME: &str = "editor";
const WINDOW: &str = "main";
/// What wry gives WebView2 when nothing else is asked for.
const WRY_ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
    --autoplay-policy=no-user-gesture-required";

/// Shows a file dialog and gives the paths that were chosen, none if it was cancelled.
fn pick(app: &AppHandle, pick: &Pick) -> Vec<PathBuf> {
    let mut dialog = app.dialog().file();
    if let Some(window) = app.get_webview_window(WINDOW) {
        dialog = dialog.set_parent(&window);
    }
    if let Pick::SaveSession(path) | Pick::SaveFolder(path) = pick {
        if let Some(folder) = start_in(path) {
            dialog = dialog.set_directory(folder);
        }
        if let Some(name) = path.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
    }
    let one = |path: Option<FilePath>| path.into_iter().collect();
    let chosen: Vec<FilePath> = match pick {
        Pick::Session => one(dialog
            .set_title("Open an Audition session")
            .add_filter("Audition session", &["sesx"])
            .blocking_pick_file()),
        Pick::Recordings => dialog
            .set_title("Open every recording of the episode")
            .add_filter("Recordings", &["wav", "flac"])
            .blocking_pick_files()
            .unwrap_or_default(),
        Pick::SaveSession(_) => one(dialog
            .set_title("Where to write the cut copy")
            .add_filter("Audition session", &["sesx"])
            .blocking_save_file()),
        Pick::SaveFolder(_) => one(dialog
            .set_title("A new folder for the edited tracks")
            .blocking_save_file()),
    };
    (chosen.into_iter())
        .filter_map(|path| path.into_path().ok())
        .collect()
}

/// Why the system did not open something. Its text can have a path in it, so only the kind is told.
fn unopened(says: &str, error: &tauri_plugin_opener::Error) -> ProjectError {
    let kind = format!("{error:?}");
    let kind = kind.split(|c: char| !c.is_alphanumeric()).next();
    ProjectError::failed(says, "APP-OPEN", kind.unwrap_or_default())
}

/// Answers what only the window can, and has the studio answer the rest.
fn answer(app: &AppHandle, studio: &Studio, path: &str, query: &str) -> Answer {
    let input = || editor_ui::input(query).unwrap_or(Value::Null);
    match path {
        "/api/pick" => match Pick::read(&input()) {
            Some(what) => Answer::json(&json!(pick(app, &what))),
            None => Answer::refused(400, "there is no such dialog"),
        },
        "/api/reveal" => {
            let path = PathBuf::from(input().as_str().unwrap_or_default());
            match app.opener().reveal_item_in_dir(&path) {
                Ok(()) => Answer::json(&Value::Null),
                Err(error) => studio.failed(&unopened("The file could not be shown.", &error)),
            }
        }
        "/api/report_bug" => {
            let details = input().as_str().unwrap_or_default().to_owned();
            let opened = report_url(&details).and_then(|url| {
                let opened = app.opener().open_url(url, None::<&str>);
                opened.map_err(|error| unopened("The browser could not be opened.", &error))
            });
            match opened {
                Ok(()) => Answer::json(&Value::Null),
                Err(error) => studio.failed(&error),
            }
        }
        "/api/updates" | "/api/update" => updates::answer(app, studio, path == "/api/update"),
        "/api/track" => updates::track(app),
        _ => studio.answer(path, query),
    }
}

/// Tells the page that files were dropped on the window, or given to the app.
fn give(app: &AppHandle, paths: &[PathBuf]) {
    if let (Some(window), false) = (app.get_webview_window(WINDOW), paths.is_empty()) {
        let paths = json!(paths);
        // A page that is gone by now has no use for it.
        let _ = window.eval(format!(
            "dispatchEvent(new CustomEvent('given', {{ detail: {paths} }}))"
        ));
    }
}

/// Has the speech model write down a recording, to see that both work on this machine. The model
/// is kept in `folder`, and fetched if it is not there.
fn try_listening(app: &AppHandle, folder: &Path, recording: &str) -> Result<String, String> {
    let model = model(folder, app.path().resource_dir().ok());
    let path = model.wait(|_| true).map_err(|e| e.to_string())?;
    let mut listener =
        Listener::load(&path.ok_or("there is no model")?).map_err(|e| e.to_string())?;
    let mut source = Source::open(recording.as_ref()).map_err(|e| e.to_string())?;
    let words = listener.words(&mut source, PROMPT, |_| true);
    let words = words.map_err(|e| e.to_string())?;
    let words: Vec<_> = words.iter().map(|w| w.text.as_str()).collect();
    Ok(words.join(" "))
}

fn main() {
    // For checking an installed app: `--smoke FOLDER` keeps its things in FOLDER and stops once
    // the page has started, `--smoke-words RECORDING FOLDER` writes one recording down with the
    // speech model that is kept in FOLDER, and `--smoke-update` installs the newest version,
    // which may be a beta with `--smoke-update beta`.
    let args: Vec<String> = std::env::args().skip(1).collect();
    let given = |flag: &str| match &args[..] {
        [first, value] if first == flag => Some(value.clone()),
        _ => None,
    };
    let smoke_folder = given("--smoke");
    let smoke_words = match &args[..] {
        [first, recording, folder] if first == "--smoke-words" => {
            Some((recording.clone(), PathBuf::from(folder)))
        }
        _ => None,
    };
    let smoke_update = match &args[..] {
        [first] if first == "--smoke-update" => Some(false),
        [first, second] if first == "--smoke-update" && second == "beta" => Some(true),
        _ => None,
    };
    let smoke = smoke_folder.is_some();
    let mut app = tauri::Builder::default();
    if !smoke && smoke_words.is_none() && smoke_update.is_none() {
        // Two at once would write over each other's answers.
        app = app.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window(WINDOW) {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    }
    let app = app
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .register_asynchronous_uri_scheme_protocol(SCHEME, move |context, request, responder| {
            let app = context.app_handle().clone();
            // Dialogs wait for a person, and sound takes a moment to read.
            std::thread::spawn(move || {
                let uri = request.uri();
                let studio = app.state::<Studio>();
                let answer = answer(&app, &studio, uri.path(), uri.query().unwrap_or_default());
                let started = answer.status == 200 && uri.path() == "/api/state";
                let response = Response::builder()
                    .status(answer.status)
                    .header(header::CONTENT_TYPE, answer.kind)
                    .header(header::CACHE_CONTROL, "no-store")
                    .body(answer.body)
                    .expect("the answer's own headers are valid");
                responder.respond(response);
                if smoke && started {
                    println!("APP_READY");
                    app.exit(0);
                }
            });
        })
        .setup(move |app| {
            if let Some((recording, folder)) = smoke_words {
                match try_listening(app.handle(), &folder, &recording) {
                    Ok(words) => println!("WORDS_OK {words}"),
                    Err(error) => println!("WORDS_FAILED {error}"),
                }
                std::process::exit(0);
            }
            updates::register(app.handle())?;
            if let Some(beta) = smoke_update {
                println!("UPDATE_{}", updates::try_updating(app.handle(), beta));
                std::process::exit(0);
            }
            let folder = match smoke_folder {
                Some(folder) => folder.into(),
                None => home(app.path().app_local_data_dir()?),
            };
            let speech = model(&folder, app.path().resource_dir().ok());
            app.manage(Studio::open(&folder, speech.clone())?);
            // So that it is here by the time that someone wants to listen to an episode.
            if !smoke {
                speech.fetch();
                updates::watch(app.handle());
            }
            let page = format!("{SCHEME}://localhost/").parse()?;
            // Most of the screen, since the tracks take whatever room there is.
            let (width, height) = match app.primary_monitor()? {
                Some(screen) => {
                    let area = screen
                        .work_area()
                        .size
                        .to_logical::<f64>(screen.scale_factor());
                    (
                        (area.width * 0.9).min(1800.0),
                        (area.height * 0.9).min(1200.0),
                    )
                }
                None => (1280.0, 860.0),
            };
            let window =
                tauri::WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::CustomProtocol(page))
                    .title("Castcutter")
                    .inner_size(width, height)
                    // Down to this everything in the editor fits without scrolling.
                    .min_inner_size(1000.0_f64.min(width), 680.0_f64.min(height))
                    .center()
                    .visible(!smoke);
            // WebView2 reads this itself, but not once wry has set arguments of its own. It is
            // how a script drives the installed app. Other systems take no such arguments.
            let window = match std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
                Ok(more) => window.additional_browser_args(&format!("{WRY_ARGUMENTS} {more}")),
                Err(_) => window,
            };
            window.build()?;
            if smoke {
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_secs(60));
                    println!("APP_FAILED: the page did not start");
                    std::process::exit(1);
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                give(window.app_handle(), paths);
            }
        })
        .build(tauri::generate_context!());
    app.expect("the app could not start").run(|app, event| {
        if matches!(event, RunEvent::Exit) {
            updates::install_on_close(app);
        }
    });
}
