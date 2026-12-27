//! The speech model, which is too large to ship with every update: the app downloads it once, or
//! takes it from the full installer, and keeps it.

use crate::{ProjectError, Result};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// A model to download, and how to know that it arrived whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFile {
    /// Its file name. whisper.cpp knows the model by it.
    pub name: String,
    /// Where to download it. The server has to answer requests for a part of it.
    pub url: String,
    /// How long it is, in bytes.
    pub size: u64,
    /// Its SHA-256, in lower case hex.
    pub sha256: String,
}

impl ModelFile {
    /// The one the app listens with. It is on a GitHub release of its own, which speech-models.yml
    /// made. Another model gets another release, since apps that are out there go on asking for this
    /// one.
    pub fn speech() -> Self {
        const NAME: &str = "ggml-large-v3-turbo-q5_0.bin";
        const RELEASE: &str =
            "https://github.com/scnerd/castcutter/releases/download/speech-models-1";
        Self {
            name: NAME.into(),
            url: format!("{RELEASE}/{NAME}"),
            size: 574_041_195,
            sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2".into(),
        }
    }
}

/// How much is asked for at a time. What a lost connection costs, and what has to come within
/// [`PATIENCE`].
const PIECE: u64 = 16 << 20;
/// How long one piece may take, so that a connection that hangs is given up.
const PATIENCE: Duration = Duration::from_secs(300);
/// How often a piece is asked for before the download is given up.
const TRIES: u32 = 4;
/// How often someone who waits hears how far it is.
const TICK: Duration = Duration::from_millis(200);

/// Where the model is, or how far its download.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelState {
    /// It is not here, and nothing is fetching it.
    Missing,
    /// It came with the app, and is being checked and put in its place.
    Settling,
    /// It is being downloaded. How much of it is here, 0 to 1.
    Coming(f32),
    /// Why the download stopped.
    Failed(String),
    /// It is here.
    Ready(PathBuf),
}

/// The speech model. Clones are the same one.
#[derive(Debug, Clone)]
pub struct Model(Arc<Shared>);

#[derive(Debug)]
struct Shared {
    /// What to download and into which folder, if this can be downloaded.
    from: Option<(ModelFile, PathBuf)>,
    /// Where it is if it came with the app.
    shipped: Option<PathBuf>,
    state: Mutex<ModelState>,
}

impl Model {
    /// The file at `path`, or none at all.
    pub fn at(path: Option<PathBuf>) -> Self {
        let state = path.map_or(ModelState::Missing, ModelState::Ready);
        Self(Arc::new(Shared {
            from: None,
            shipped: None,
            state: Mutex::new(state),
        }))
    }

    /// One that is kept in `folder`, and has to be fetched if it is not there yet: from `shipped` if
    /// it came with the app, or else by downloading it.
    pub fn kept_in(folder: &Path, file: ModelFile, shipped: Option<PathBuf>) -> Self {
        let path = folder.join(&file.name);
        // It only gets its name once it was checked, so its length is enough to know it by.
        let whole = std::fs::metadata(&path).is_ok_and(|m| m.len() == file.size);
        let state = if whole {
            ModelState::Ready(path)
        } else {
            ModelState::Missing
        };
        Self(Arc::new(Shared {
            from: Some((file, folder.into())),
            shipped: shipped.filter(|path| path.is_file()),
            state: Mutex::new(state),
        }))
    }

    fn lock(&self) -> MutexGuard<'_, ModelState> {
        // Only ever a whole state is put in there.
        self.0.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Where it is, or how far.
    pub fn state(&self) -> ModelState {
        self.lock().clone()
    }

    /// How large the download is, in bytes, if there is one.
    pub fn size(&self) -> Option<u64> {
        self.0.from.as_ref().map(|(file, _)| file.size)
    }

    /// Fetches it on a thread of its own, unless it is here or on its way. What an earlier download
    /// left is used.
    pub fn fetch(&self) {
        let Some((file, folder)) = self.0.from.clone() else {
            return;
        };
        {
            let mut state = self.lock();
            if !matches!(*state, ModelState::Missing | ModelState::Failed(_)) {
                return;
            }
            *state = match self.0.shipped {
                Some(_) => ModelState::Settling,
                None => ModelState::Coming(0.0),
            };
        }
        let model = self.clone();
        std::thread::spawn(move || {
            let shipped = model.0.shipped.as_deref();
            // If the one that came with the app is no good, there is still the download.
            let settled = shipped.and_then(|from| settle(from, &file, &folder).ok());
            let come = settled.map(Ok).unwrap_or_else(|| {
                download(&file, &folder, |done| {
                    *model.lock() = ModelState::Coming(done);
                })
            });
            *model.lock() = match come {
                Ok(path) => ModelState::Ready(path),
                Err(error) => ModelState::Failed(error.0),
            };
        });
    }

    /// Waits until it is here, and fetches it if nobody has. `tell` hears how far it is, 0 to 1 or
    /// nothing if it came with the app, and stops the waiting, not the download, by answering `false`. `None` if there is no model
    /// to be had, or nobody waits any more.
    pub fn wait(&self, mut tell: impl FnMut(Option<f32>) -> bool) -> Result<Option<PathBuf>> {
        self.fetch();
        loop {
            match self.state() {
                ModelState::Ready(path) => return Ok(Some(path)),
                ModelState::Missing => return Ok(None),
                ModelState::Failed(why) => return Err(why.into()),
                ModelState::Settling if !tell(None) => return Ok(None),
                ModelState::Coming(done) if !tell(Some(done)) => return Ok(None),
                ModelState::Settling | ModelState::Coming(_) => std::thread::sleep(TICK),
            }
        }
    }
}

/// Checks the model that came with the app, and puts it in `folder`, where no update takes it away.
/// Updates come without it.
fn settle(from: &Path, file: &ModelFile, folder: &Path) -> Result<PathBuf> {
    if hash(from).map_err(ProjectError::about(from.display()))? != file.sha256 {
        return Err("The speech model that came with the app is damaged.".into());
    }
    std::fs::create_dir_all(folder).map_err(ProjectError::about(folder.display()))?;
    let path = folder.join(&file.name);
    // Only on Windows is the app's folder the person's own. On macOS the app is signed with all that
    // is in it.
    if !(cfg!(windows) && std::fs::rename(from, &path).is_ok()) {
        let copy = folder.join(format!("{}.copy", file.name));
        let copied = std::fs::copy(from, &copy).and_then(|_| std::fs::rename(&copy, &path));
        if let Err(error) = copied {
            let _ = std::fs::remove_file(&copy);
            return Err(ProjectError::about(path.display())(error));
        }
    }
    // What an earlier download left is of no use any more, and does no harm if it stays.
    let _ = std::fs::remove_file(folder.join(format!("{}.part", file.name)));
    Ok(path)
}

/// Fetches what is still missing of `file`, piece by piece, and puts it in `folder` once it is
/// whole and right.
fn download(file: &ModelFile, folder: &Path, mut tell: impl FnMut(f32)) -> Result<PathBuf> {
    std::fs::create_dir_all(folder).map_err(ProjectError::about(folder.display()))?;
    let path = folder.join(&file.name);
    let part = folder.join(format!("{}.part", file.name));
    let about = || ProjectError::about(part.display());
    let mut out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&part)
        .map_err(about())?;
    let mut here = out.metadata().map_err(about())?.len();
    if here > file.size {
        out.set_len(0).map_err(about())?;
        here = 0;
    }
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(PATIENCE))
        .build()
        .new_agent();
    while here < file.size {
        tell(here as f32 / file.size as f32);
        let bytes = piece(&agent, file, here)?;
        out.write_all(&bytes).map_err(about())?;
        here += bytes.len() as u64;
    }
    tell(1.0);
    out.sync_all().map_err(about())?;
    drop(out);
    if hash(&part).map_err(about())? != file.sha256 {
        std::fs::remove_file(&part).map_err(about())?;
        return Err("The speech model arrived damaged. Try again.".into());
    }
    std::fs::rename(&part, &path).map_err(about())?;
    Ok(path)
}

/// The next piece, from `start` on.
fn piece(agent: &ureq::Agent, file: &ModelFile, start: u64) -> Result<Vec<u8>> {
    let end = (start + PIECE).min(file.size);
    let once = || -> std::result::Result<Vec<u8>, String> {
        let mut answer = agent
            .get(&file.url)
            .header("Range", format!("bytes={start}-{}", end - 1))
            .call()
            .map_err(|e| e.to_string())?;
        if answer.status().as_u16() != 206 {
            return Err(format!("the server answered {}", answer.status()));
        }
        let bytes = (answer.body_mut().with_config())
            .limit(PIECE + 1)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 != end - start {
            return Err("the connection was lost".into());
        }
        Ok(bytes)
    };
    let mut tried = 1;
    loop {
        match once() {
            Ok(bytes) => return Ok(bytes),
            Err(_) if tried < TRIES => std::thread::sleep(Duration::from_secs(1 << (tried - 1))),
            Err(why) => {
                return Err(format!(
                    "The speech model could not be downloaded. Check the internet connection, \
                     then try again. ({why})"
                )
                .into());
            }
        }
        tried += 1;
    }
}

fn hash(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut block = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut block)?;
        if read == 0 {
            break;
        }
        hash.update(&block[..read]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
