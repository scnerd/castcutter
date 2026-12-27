//! Every word of a recording with its time: whisper.cpp through whisper-rs.
//!
//! [`Whisper::load`] reads a ggml model file. With the `vulkan` or `metal` feature it uses the GPU
//! when one is usable and the CPU otherwise. Everything is greedy, English, at temperature 0, so
//! the same audio gives the same words, except that a decode that loops is retried warmer.
//!
//! It began as part of Castcorder's `castcorder-transcribe`, which still loads and tunes the model
//! the same way for its live transcripts. A fix to either may be worth making in both.

mod words;

pub use words::Word;

use std::path::Path;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
};

/// What Whisper takes, in samples a second.
pub const SAMPLE_RATE: u32 = 16_000;

/// Where the model runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    /// The GPU if this build and the machine have one, else the CPU.
    Auto,
    /// The CPU only.
    Cpu,
}

/// How much warmer each retry of a decode that looped is (whisper.cpp's own
/// default); a loop is retried at 0.2, 0.4, ... up to 1.0.
const TEMPERATURE_STEP: f32 = 0.2;
/// A decode whose token entropy is under this is a loop (whisper.cpp's
/// default). A backstop only: the encoder's full window stops most loops.
const REPETITION_ENTROPY: f32 = 2.4;
/// Average log probability under which whisper.cpp would also retry warmer:
/// set so low it never fires, so only a loop causes a retry.
const NEVER_BY_CONFIDENCE: f32 = -100.0;
/// Audio quieter than this (RMS, about -50 dBFS) is not given to the model:
/// whisper invents words for near-silence.
const QUIET_RMS: f32 = 0.003;

/// whisper.cpp with one loaded model.
pub struct Whisper {
    /// The state, then its context (dropped in that order, under [`ENGINE`]).
    inner: Option<(WhisperState, WhisperContext)>,
    threads: i32,
}

/// whisper.cpp is used by one thread at a time in this process: two models
/// running at once on the Vulkan backend crash it (an access violation, seen
/// on Windows with an RTX 3090). Loading, transcribing and freeing all hold
/// this, which keeps tests and any later second one safe.
static ENGINE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn engine() -> std::sync::MutexGuard<'static, ()> {
    ENGINE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Drop for Whisper {
    fn drop(&mut self) {
        let _one = engine();
        drop(self.inner.take());
    }
}

impl Whisper {
    fn load_with(
        path: &Path,
        device: Device,
        mut params: WhisperContextParameters,
    ) -> Result<Self, String> {
        let _one = engine();
        whisper_rs::install_logging_hooks();
        params.use_gpu(device == Device::Auto && cfg!(any(feature = "vulkan", feature = "metal")));
        let path_str = path
            .to_str()
            .ok_or_else(|| format!("model path is not UTF-8: {}", path.display()))?;
        let ctx = WhisperContext::new_with_params(path_str, params)
            .map_err(|e| format!("cannot load the model {}: {e}", path.display()))?;
        let state = ctx
            .create_state()
            .map_err(|e| format!("cannot start the model: {e}"))?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 8) as i32)
            .unwrap_or(4);
        Ok(Whisper {
            inner: Some((state, ctx)),
            threads,
        })
    }
}

/// Whether whisper's `text` is a marker for non-speech ("[BLANK_AUDIO]",
/// "(music)", "*laughs*") rather than words.
fn is_marker(text: &str) -> bool {
    let t = text.trim();
    t.is_empty()
        || [('[', ']'), ('(', ')'), ('*', '*')]
            .iter()
            .any(|&(a, b)| t.starts_with(a) && t.ends_with(b))
}

impl Whisper {
    /// How every decode runs.
    fn params(&self) -> FullParams<'static, 'static> {
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_n_threads(self.threads);
        p.set_language(Some("en"));
        p.set_translate(false);
        p.set_no_context(true);
        // Greedy at temperature 0 can get stuck in a loop ("Thank you. Thank
        // you. ..."). whisper.cpp's own guard is on: a decode whose tokens are
        // too repetitive (entropy under the threshold) is run again at a
        // warmer temperature, up to 1.0. The other trigger, a low average log
        // probability, is off (threshold far below any real value), so plain
        // quiet or unclear speech still decodes once, at temperature 0.
        p.set_temperature(0.0);
        p.set_temperature_inc(TEMPERATURE_STEP);
        p.set_entropy_thold(REPETITION_ENTROPY);
        p.set_logprob_thold(NEVER_BY_CONFIDENCE);
        p.set_suppress_blank(true);
        p.set_suppress_nst(true);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_special(false);
        p.set_print_timestamps(false);
        p
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn markers_are_not_words() {
        for m in ["[BLANK_AUDIO]", " (music) ", "*laughs*", "", "  "] {
            assert!(super::is_marker(m), "{m:?}");
        }
        for w in ["Hello there.", "(and) then", "[sic] text"] {
            assert!(!super::is_marker(w), "{w:?}");
        }
    }
}
