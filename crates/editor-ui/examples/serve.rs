//! Answers the page over HTTP on this machine, for tests and for working on the page.
//!
//! `cargo run --example serve -- PORT FOLDER [MODEL|RECORDINGS|URL SIZE SHA256]`
//!
//! FOLDER is where the app keeps its things. Given a folder of RECORDINGS instead of a Whisper
//! model, it takes the words of each `NAME.wav` in it from `NAME.json`, as `editor-cli` writes them.
//! Given a URL, it downloads the model from there, as the app does.
//!
//! With `UPDATE` set to a version, it goes through the stages of an update to that when asked to,
//! which only the app's own window can really do. `none` finds that there is none, and `offline` that
//! the server cannot be found. A bug report then goes nowhere, too.

use editor_core::Span;
use editor_find::Word;
use editor_project::{Library, Model, ModelFile, NetError, samples};
use editor_ui::{Answer, Stage, Studio, Updates};
use editor_words::PROMPT;
use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [port, folder, model @ ..] = &args[..] else {
        panic!("usage: serve PORT FOLDER [MODEL]");
    };
    let folder = Path::new(folder);
    let given = model.first().map(PathBuf::from);
    let recordings = given.as_ref().filter(|path| path.is_dir());
    if let Some(recordings) = recordings {
        write_down(recordings, &Library::open(folder).unwrap());
    }
    let model = match model {
        [url, size, sha256] => Model::kept_in(
            &folder.join("models"),
            ModelFile {
                name: "model.bin".into(),
                url: url.clone(),
                size: size.parse().unwrap(),
                sha256: sha256.clone(),
            },
            None,
        ),
        _ => Model::at(given.clone().filter(|path| path.is_file())),
    };
    model.fetch();
    let studio = Studio::open(folder, model).unwrap();
    let window = std::env::var("UPDATE").ok().map(|version| Window {
        version,
        updates: Arc::new(Updates::new(true, true)),
    });
    let server = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
    println!("http://{}", server.local_addr().unwrap());
    for page in server.incoming().flatten() {
        let (studio, window) = (studio.clone(), window.clone());
        // A browser may well hang up halfway.
        std::thread::spawn(move || _ = answer(&studio, window.as_ref(), page));
    }
}

/// The beta that there is.
const BETA: &str = "0.3.0-beta.1";

/// Stands in for what the app's window knows about updates.
#[derive(Clone)]
struct Window {
    version: String,
    updates: Arc<Updates>,
}

impl Window {
    fn answer(&self, studio: &Studio, path: &str) -> Option<Answer> {
        match path {
            // What was found for the other choice is dropped.
            "/api/track" => {
                let beta = studio.preferences().beta;
                let version = if beta { BETA } else { &self.version };
                self.updates.set(Stage::Ready(version.into()));
            }
            "/api/updates" => {}
            "/api/report_bug" => return Some(Answer::json(&Value::Null)),
            "/api/update" if self.updates.begin() => {
                let Self { version, updates } = self.clone();
                let studio = studio.clone();
                std::thread::spawn(move || {
                    let wait = || std::thread::sleep(Duration::from_millis(800));
                    wait();
                    if version == "none" {
                        return updates.set(Stage::UpToDate);
                    }
                    if version == "offline" {
                        let why = NetError::Dns.failed("Could not check for updates.", "UPDATE");
                        studio.note(&why);
                        return updates.set(Stage::Failed(why));
                    }
                    updates.set(Stage::Downloading(version.clone()));
                    wait();
                    updates.set(Stage::Ready(version));
                });
            }
            "/api/update" => self.updates.set(Stage::Installing),
            _ => return None,
        }
        Some(Answer::json(&self.updates.page()))
    }
}

/// Answers one request and hangs up, so that no other one ever waits for this connection.
fn answer(studio: &Studio, window: Option<&Window>, mut page: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(page.try_clone()?).lines();
    let first = lines.next().transpose()?.unwrap_or_default();
    // What else the browser says about itself does not matter, but it wants to be heard out.
    while lines
        .next()
        .transpose()?
        .is_some_and(|line| !line.is_empty())
    {}
    let Some(url) = first.split(' ').nth(1) else {
        return Ok(());
    };
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let answer =
        (window.and_then(|w| w.answer(studio, path))).unwrap_or_else(|| studio.answer(path, query));
    write!(
        page,
        "HTTP/1.1 {} -\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        answer.status,
        answer.kind,
        answer.body.len()
    )?;
    page.write_all(&answer.body)
}

fn write_down(recordings: &Path, library: &Library) {
    for file in std::fs::read_dir(recordings).unwrap() {
        let audio = file.unwrap().path();
        let words = audio.with_extension("json");
        if audio.extension().is_none_or(|e| e != "wav") || !words.exists() {
            continue;
        }
        let rate = hound::WavReader::open(&audio).unwrap().spec().sample_rate;
        let words: Value = serde_json::from_reader(std::fs::File::open(words).unwrap()).unwrap();
        let words: Vec<Word> = (words.as_array().unwrap().iter())
            .map(|word| {
                let at = |name: &str| samples(word[name].as_f64().unwrap(), rate);
                Word {
                    text: word["text"].as_str().unwrap().into(),
                    at: Span::new(at("start"), at("end")),
                    confidence: word["confidence"].as_f64().unwrap() as f32,
                }
            })
            .collect();
        library.keep_words(&audio, PROMPT, &words).unwrap();
    }
}
