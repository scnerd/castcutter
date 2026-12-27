//! The model that is downloaded once, and what comes along from the app's earlier name.

use editor_project::{Library, Model, ModelFile, ModelState, Preferences, bring_over};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Serves `body` by ranges, as the real server does, and hangs up in the middle of the first
/// `lost` answers. Gives the address and how often it was asked.
fn serve(body: Vec<u8>, lost: usize) -> (String, Arc<AtomicUsize>) {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/model.bin", server.local_addr().unwrap());
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    std::thread::spawn(move || {
        for mut page in server.incoming().flatten() {
            let nth = count.fetch_add(1, Ordering::SeqCst);
            let mut lines = BufReader::new(page.try_clone().unwrap()).lines();
            let mut range = None;
            while let Some(Ok(line)) = lines
                .next()
                .filter(|l| l.as_ref().is_ok_and(|l| !l.is_empty()))
            {
                if let Some(bytes) = line.to_lowercase().strip_prefix("range: bytes=") {
                    let (from, to) = bytes.split_once('-').unwrap();
                    range = Some((from.parse::<usize>().unwrap(), to.parse::<usize>().unwrap()));
                }
            }
            let (from, to) = range.expect("a range");
            let part = &body[from..=to];
            let _ = write!(
                page,
                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                part.len()
            );
            let sent = if nth < lost {
                part.len() / 2
            } else {
                part.len()
            };
            let _ = page.write_all(&part[..sent]);
        }
    });
    (url, asked)
}

fn body() -> Vec<u8> {
    // More than one piece.
    (0..(20 << 20) as u32).map(|i| (i % 251) as u8).collect()
}

fn file(url: String, size: u64) -> ModelFile {
    ModelFile {
        name: "model.bin".into(),
        url,
        size,
        sha256: "0000000000000000000000000000000000000000000000000000000000000000".into(),
    }
}

/// The right hash for [`body`].
fn right(url: String) -> ModelFile {
    ModelFile {
        sha256: HASH.into(),
        ..file(url, body().len() as u64)
    }
}
const HASH: &str = "99254018a4506cae413a471f8b9d968a1ab1771565f3247b6e1c3f927e9a572f";

#[test]
fn s1_a_model_is_downloaded_once_even_if_the_connection_is_lost() {
    let (url, asked) = serve(body(), 1);
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("models");
    let model = Model::kept_in(&folder, right(url.clone()), None);
    assert_eq!(model.state(), ModelState::Missing);
    let path = model.wait(|_| true).unwrap().unwrap();
    assert!(std::fs::read(&path).unwrap() == body());
    assert_eq!(asked.load(Ordering::SeqCst), 3);

    let again = Model::kept_in(&folder, right(url), None);
    assert_eq!(again.wait(|_| true).unwrap(), Some(path));
    assert_eq!(asked.load(Ordering::SeqCst), 3);
}

#[test]
fn s1_a_download_goes_on_where_it_stopped() {
    let (url, asked) = serve(body(), 0);
    let dir = tempfile::tempdir().unwrap();
    let half = &body()[..10 << 20];
    std::fs::write(dir.path().join("model.bin.part"), half).unwrap();
    let model = Model::kept_in(dir.path(), right(url), None);
    let path = model.wait(|_| true).unwrap().unwrap();
    assert!(std::fs::read(path).unwrap() == body());
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[test]
fn a_damaged_model_is_never_kept() {
    let (url, _) = serve(body(), 0);
    let dir = tempfile::tempdir().unwrap();
    let model = Model::kept_in(dir.path(), file(url, body().len() as u64), None);
    let error = model.wait(|_| true).unwrap_err().to_string();
    assert!(error.contains("damaged"), "{error}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn s7_a_model_that_came_with_the_app_is_kept_without_a_download() {
    let (url, asked) = serve(body(), 0);
    let dir = tempfile::tempdir().unwrap();
    let (folder, shipped) = (dir.path().join("models"), dir.path().join("shipped.bin"));
    std::fs::write(&shipped, body()).unwrap();
    let model = Model::kept_in(&folder, right(url.clone()), Some(shipped.clone()));
    let path = model.wait(|done| done.is_none()).unwrap().unwrap();
    assert!(std::fs::read(&path).unwrap() == body());
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    // The app's own folder is only the person's on Windows.
    assert_eq!(shipped.exists(), !cfg!(windows));

    // An update comes without it.
    let _ = std::fs::remove_file(&shipped);
    let later = Model::kept_in(&folder, right(url), Some(shipped));
    assert_eq!(later.state(), ModelState::Ready(path));
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[test]
fn s7_a_model_that_came_damaged_is_downloaded() {
    let (url, asked) = serve(body(), 0);
    let dir = tempfile::tempdir().unwrap();
    let (folder, shipped) = (dir.path().join("models"), dir.path().join("shipped.bin"));
    std::fs::write(&shipped, vec![7; body().len()]).unwrap();
    let model = Model::kept_in(&folder, right(url), Some(shipped));
    let path = model.wait(|_| true).unwrap().unwrap();
    assert!(std::fs::read(path).unwrap() == body());
    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

#[test]
fn waiting_can_be_stopped_and_the_download_goes_on() {
    let (url, _) = serve(body(), 1);
    let dir = tempfile::tempdir().unwrap();
    let model = Model::kept_in(dir.path(), right(url), None);
    assert_eq!(model.wait(|_| false).unwrap(), None);
    assert!(matches!(model.state(), ModelState::Coming(_)));
    assert!(model.wait(|_| true).unwrap().is_some());
}

#[test]
fn s2_what_the_app_kept_under_its_earlier_name_comes_along_once() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("old"), dir.path().join("new"));
    assert!(!bring_over(&old, &new).unwrap());

    let before = Library::open(&old).unwrap();
    let liked = Preferences {
        theme: "dark".into(),
        ..Preferences::default()
    };
    before.keep_preferences(&liked).unwrap();
    std::fs::write(old.join("projects/a.json"), "{}").unwrap();
    std::fs::write(old.join("heard/a.json"), "[]").unwrap();
    std::fs::create_dir_all(old.join("EBWebView")).unwrap();
    // The web view makes its own folder first, and an earlier try was cut short.
    std::fs::create_dir_all(new.join("EBWebView")).unwrap();
    std::fs::create_dir_all(new.join("arriving/projects")).unwrap();
    std::fs::create_dir_all(new.join("heard")).unwrap();

    assert!(bring_over(&old, &new).unwrap());
    assert_eq!(Library::open(&new).unwrap().preferences().theme, "dark");
    assert!(new.join("projects/a.json").is_file());
    assert!(new.join("heard/a.json").is_file());
    assert!(!new.join("arriving").exists());
    assert!(old.join("projects/a.json").is_file());

    // What is done under the new name is never replaced.
    std::fs::write(new.join("projects/a.json"), "[1]").unwrap();
    assert!(!bring_over(&old, &new).unwrap());
    assert_eq!(
        std::fs::read_to_string(new.join("projects/a.json")).unwrap(),
        "[1]"
    );
}
