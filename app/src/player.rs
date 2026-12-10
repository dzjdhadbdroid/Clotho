//! Lecteur intégré : le son est joué par ffplay, dont l'horloge sert de référence ;
//! les images sont décodées par ffmpeg et affichées quand l'horloge les atteint.
use clotho_core::playclock::parse_status;
use clotho_core::tools;
use eframe::egui;
use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const W: usize = 640;
pub const H: usize = 360;
const FPS: f64 = 25.0;

/// Horloge commune : la position annoncée par ffplay, prolongée entre deux annonces.
struct Timeline {
    start: f64,
    end: f64,
    spawned: Instant,
    audio: bool,
    clock: Mutex<Option<(f64, Instant)>>,
}

impl Timeline {
    fn set(&self, t: f64) {
        *self.clock.lock().unwrap() = Some((t, Instant::now()));
    }

    fn now(&self) -> f64 {
        if let Some((t, at)) = *self.clock.lock().unwrap() {
            return (t + at.elapsed().as_secs_f64()).clamp(self.start, self.end);
        }
        let waited = self.spawned.elapsed().as_secs_f64();
        if self.audio && waited < 2.5 {
            return self.start; // on attend le démarrage du son
        }
        (self.start + waited - if self.audio { 0.0 } else { 0.05 }).clamp(self.start, self.end)
    }
}

pub struct Player {
    pub start: f64,
    pub end: f64,
    tl: Arc<Timeline>,
    stop: Arc<AtomicBool>,
    pub rx: Receiver<Vec<u8>>,
    audio: Option<Child>,
}

impl Player {
    /// Lit la vidéo de `start` à `end` (en secondes). `shift_ms` retarde (positif) ou avance (négatif) l'image.
    pub fn start(path: &str, start: f64, end: f64, with_audio: bool, shift_ms: f64, ctx: &egui::Context) -> Player {
        let dur = (end - start).max(0.1);
        let mut audio = if with_audio {
            tools::cmd("ffplay")
                .args(["-hide_banner", "-v", "info", "-nodisp", "-vn", "-autoexit", "-ss", &format!("{start:.3}"), "-t", &format!("{dur:.3}"), path])
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .ok()
        } else {
            None
        };
        let tl = Arc::new(Timeline { start, end, spawned: Instant::now(), audio: audio.is_some(), clock: Mutex::new(None) });
        if let Some(mut err) = audio.as_mut().and_then(|c| c.stderr.take()) {
            let tl = tl.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let mut line = String::new();
                let mut offset: Option<f64> = None;
                loop {
                    let k = match err.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(k) => k,
                    };
                    for &b in &buf[..k] {
                        if b == b'\r' || b == b'\n' {
                            if let Some(t) = parse_status(&line) {
                                // si l'horloge ne part pas de l'instant demandé, on la recale sur lui
                                let o = *offset.get_or_insert_with(|| if (t - start).abs() > 1.0 { start - t } else { 0.0 });
                                tl.set(t + o);
                            }
                            line.clear();
                        } else if line.len() < 400 {
                            line.push(b as char);
                        }
                    }
                }
            });
        }
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = sync_channel::<Vec<u8>>(1);
        let (path, stop2, ctx, tl2) = (path.to_string(), stop.clone(), ctx.clone(), tl.clone());
        let shift = shift_ms / 1000.0;
        std::thread::spawn(move || {
            let filter = format!("fps=25,scale={W}:{H}:force_original_aspect_ratio=decrease,pad={W}:{H}:(ow-iw)/2:(oh-ih)/2");
            let spawned = tools::cmd("ffmpeg")
                .args(["-v", "error", "-ss", &format!("{start:.3}"), "-i", &path, "-t", &format!("{dur:.3}"), "-an", "-vf", &filter])
                .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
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
                let due = start + i as f64 / FPS + shift;
                i += 1;
                loop {
                    if stop2.load(Ordering::Relaxed) {
                        break 'frames;
                    }
                    let now = tl2.now();
                    if now >= due - 0.005 {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs_f64((due - now).min(0.02)));
                }
                if tl2.now() > due + 0.15 {
                    continue; // image trop en retard : on la saute pour rattraper le son
                }
                if tx.send(frame).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
            let _ = child.kill();
            let _ = child.wait();
        });
        Player { start, end, tl, stop, rx, audio }
    }

    /// Instant actuel de la lecture, en secondes dans la vidéo.
    pub fn pos(&self) -> f64 {
        self.tl.now()
    }

    pub fn finished(&self) -> bool {
        self.tl.now() >= self.end - 0.02 || self.tl.spawned.elapsed().as_secs_f64() > (self.end - self.start) + 4.0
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
