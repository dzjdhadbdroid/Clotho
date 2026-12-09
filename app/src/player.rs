//! Lecteur intégré : images décodées par ffmpeg (25 par seconde), son joué par ffplay.
use clotho_core::tools;
use eframe::egui;
use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const W: usize = 640;
pub const H: usize = 360;
const FPS: f64 = 25.0;
/// Délai de démarrage de ffplay, pour que l'image et le son partent ensemble.
const AUDIO_LEAD: f64 = 0.35;

pub struct Player {
    pub start: f64,
    pub end: f64,
    t0: Instant,
    stop: Arc<AtomicBool>,
    pub rx: Receiver<Vec<u8>>,
    audio: Option<Child>,
}

impl Player {
    /// Lit la vidéo de `start` à `end` (en secondes).
    pub fn start(path: &str, start: f64, end: f64, with_audio: bool, ctx: &egui::Context) -> Player {
        let dur = (end - start).max(0.1);
        let audio = if with_audio {
            tools::cmd("ffplay")
                .args(["-v", "quiet", "-nodisp", "-vn", "-autoexit", "-ss", &format!("{start:.3}"), "-t", &format!("{dur:.3}"), path])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        } else {
            None
        };
        let t0 = Instant::now() + Duration::from_secs_f64(if audio.is_some() { AUDIO_LEAD } else { 0.05 });
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = sync_channel::<Vec<u8>>(1);
        let (path, stop2, ctx) = (path.to_string(), stop.clone(), ctx.clone());
        std::thread::spawn(move || {
            let filter = format!("fps=25,scale={W}:{H}:force_original_aspect_ratio=decrease,pad={W}:{H}:(ow-iw)/2:(oh-ih)/2");
            let spawned = tools::cmd("ffmpeg")
                .args(["-v", "error", "-ss", &format!("{start:.3}"), "-i", &path, "-t", &format!("{dur:.3}"), "-an", "-vf", &filter])
                .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut child) = spawned else { return };
            let mut out = child.stdout.take().unwrap();
            let mut i = 0u64;
            'frames: loop {
                let mut frame = vec![0u8; W * H * 3];
                let mut got = 0;
                while got < frame.len() {
                    match out.read(&mut frame[got..]) {
                        Ok(0) | Err(_) => break 'frames,
                        Ok(k) => got += k,
                    }
                }
                let due = t0 + Duration::from_secs_f64(i as f64 / FPS);
                let now = Instant::now();
                if due > now {
                    std::thread::sleep(due - now);
                }
                if stop2.load(Ordering::Relaxed) || tx.send(frame).is_err() {
                    break;
                }
                ctx.request_repaint();
                i += 1;
            }
            let _ = child.kill();
            let _ = child.wait();
        });
        Player { start, end, t0, stop, rx, audio }
    }

    /// Instant actuel de la lecture, en secondes dans la vidéo.
    pub fn pos(&self) -> f64 {
        let now = Instant::now();
        if now < self.t0 {
            self.start
        } else {
            (self.start + now.duration_since(self.t0).as_secs_f64()).min(self.end)
        }
    }

    pub fn finished(&self) -> bool {
        self.pos() >= self.end
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(c) = &mut self.audio {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
