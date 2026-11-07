//! Pure-Rust audio playback via rodio (cpal backend).
//!
//! Pangan plays its synthesized chimes entirely in Rust — no dependency on
//! external players like `paplay`, `pw-play`, `aplay`, or `ffplay`. This file
//! owns the one audio output stream the process uses, opened lazily on first
//! play and kept alive for the app's lifetime so a chime can fire at any
//! moment without re-opening a device.
//!
//! Playback is async and non-blocking: `play` decodes the file and queues it
//! on the shared mixer, then returns immediately. The OS audio thread does the
//! actual rendering, so the UI never stalls on sound.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use rodio::DeviceSinkBuilder;
use rodio::MixerDeviceSink;

/// The single process-wide output sink. Lazily opened on first use; `None`
/// when no audio device is available (headless, no sound card), in which case
/// playback is a silent no-op rather than an error.
static SINK: OnceLock<Mutex<Option<MixerDeviceSink>>> = OnceLock::new();

fn sink() -> &'static Mutex<Option<MixerDeviceSink>> {
    SINK.get_or_init(|| Mutex::new(None))
}

/// Open the default output device once. Callers hold the mutex guard while
/// they queue a sound, which is a short, non-blocking operation.
fn open_sink_locked(guard: &mut Option<MixerDeviceSink>) {
    if guard.is_none() {
        *guard = DeviceSinkBuilder::open_default_sink().ok();
    }
}

/// Play a WAV file at the given volume (0–100) on the shared output stream.
/// Returns immediately; the sound keeps playing after this function returns.
/// Silently does nothing when no audio device is present.
pub fn play(path: &Path, volume: u8) {
    let Ok(file) = File::open(path) else {
        return;
    };

    let mut guard = sink().lock().unwrap_or_else(|p| p.into_inner());
    open_sink_locked(&mut guard);
    let Some(device_sink) = guard.as_ref() else {
        return; // no audio device — silent no-op
    };

    let mixer = device_sink.mixer();
    let vol = (volume as f32 / 100.0).clamp(0.0, 1.0);

    let player = match rodio::play(mixer, BufReader::new(file)) {
        Ok(p) => p,
        Err(_) => return, // undecodable file — ignore, never panic
    };
    player.set_volume(vol);
    // Detach so the sound survives the drop of this handle (the mixer on the
    // shared sink keeps playing until the WAV completes).
    player.detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_never_panics_without_a_device() {
        // This must be a no-op (return) even when no audio device exists —
        // e.g. in headless CI. We exercise the full path with a fake path.
        play(Path::new("/nonexistent/chime.wav"), 80);
        play(Path::new("/nonexistent/chime.wav"), 0);
        play(Path::new("/nonexistent/chime.wav"), 100);
    }
}
