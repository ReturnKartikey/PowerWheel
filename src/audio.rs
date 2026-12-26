use std::io::Cursor;
use std::sync::mpsc::{self, Sender};

const HOVER_MP3: &[u8] = include_bytes!("../assets/wheel-hover.mp3");

/// Lightweight background audio player for subtle wheel hover tick sounds.
/// Uses `rodio` 0.23's `DeviceSinkBuilder` + `Player` on a dedicated thread so
/// audio device initialization never blocks the UI or drag monitor threads.
#[derive(Clone)]
pub struct AudioPlayer {
    tx: Sender<()>,
}

impl AudioPlayer {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("powerwheel-audio".into())
            .spawn(move || {
                let Ok(handle) = rodio::DeviceSinkBuilder::open_default_sink() else {
                    crate::updater::log_warn("audio", "no default audio output device available");
                    while rx.recv().is_ok() {}
                    return;
                };
                while rx.recv().is_ok() {
                    // Coalesce bursts of hover events so sound stays crisp and non-stacking.
                    while rx.try_recv().is_ok() {}
                    if let Ok(source) = rodio::Decoder::try_from(Cursor::new(HOVER_MP3)) {
                        let player = rodio::Player::connect_new(handle.mixer());
                        player.set_volume(0.35);
                        player.append(source);
                        player.detach();
                    }
                }
            })
            .ok();
        Self { tx }
    }

    pub fn play_hover_tick(&self) {
        let _ = self.tx.send(());
    }
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}
