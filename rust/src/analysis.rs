//! Mesures sur la vidéo : son (via ffmpeg, PCM mono 16 kHz) et image (images 64x36 une par pas).
use std::f64::consts::PI;
use std::io::Read;
use crate::tools;
use std::process::Stdio;

/// Rapport d'avancement : (part entre 0 et 1, texte).
pub type Progress<'a> = &'a dyn Fn(f32, &str);

pub struct Audio {
    pub vol: Vec<f64>,
    pub burst: Vec<f64>,
    pub voice: Vec<f64>,
    /// Enveloppe du volume, un point tous les 0,1 s (sert à caler les coupes sur les silences).
    pub env: Vec<f64>,
}

pub struct Video {
    pub motion: Vec<f64>,
    pub cut: Vec<f64>,
    pub look: Vec<f64>,
    pub dark: Vec<bool>,
}

pub struct Analysis {
    pub dur: f64,
    pub n: usize,
    pub audio: Option<Audio>,
    pub video: Video,
}

/// Ramène les valeurs entre 0 et 1 : le centile 10 vaut 0, le centile 95 vaut 1.
pub fn norm(a: &[f64]) -> Vec<f64> {
    if a.is_empty() {
        return vec![];
    }
    let mut s = a.to_vec();
    s.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let lo = s[s.len() / 10];
    let hi = s[(s.len() as f64 * 0.95) as usize];
    let top = if hi > lo { hi } else { s[s.len() - 1] };
    a.iter().map(|&v| if top > lo { ((v - lo) / (top - lo)).clamp(0.0, 1.0) } else { 0.0 }).collect()
}

pub fn probe_duration(path: &str) -> Result<f64, String> {
    let out = tools::cmd("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", path])
        .output()
        .map_err(|e| format!("ffprobe introuvable ({e}). Installez ffmpeg."))?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|d| *d > 0.0)
        .ok_or_else(|| format!("Impossible de lire la durée de « {path} »."))
}

pub fn has_audio(path: &str) -> bool {
    tools::cmd("ffprobe")
        .args(["-v", "error", "-select_streams", "a", "-show_entries", "stream=index", "-of", "csv=p=0", path])
        .output()
        .map(|o| !o.stdout.iter().all(|b| b.is_ascii_whitespace()))
        .unwrap_or(false)
}

fn push_hop(env: &mut Vec<f64>, band: &mut Vec<f64>, all: f64, voc: f64, cnt: usize) {
    env.push((all / cnt as f64).sqrt());
    band.push(if all > 0.0 { (voc / all).min(1.0) } else { 0.0 });
}

fn analyse_audio(path: &str, dur: f64, n: usize, progress: Progress) -> Result<Audio, String> {
    const SR: f64 = 16000.0;
    const HOP: usize = 1600; // 0,1 s
    let mut child = tools::cmd("ffmpeg")
        .args(["-v", "error", "-i", path, "-vn", "-ac", "1", "-ar", "16000", "-f", "f32le", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("ffmpeg introuvable ({e}). Installez ffmpeg."))?;
    let mut out = child.stdout.take().unwrap();
    // filtre passe-bande simple autour de la voix (300 à 3000 Hz)
    let a = 1.0 / (1.0 + 2.0 * PI * 300.0 / SR);
    let b = 1.0 - (-2.0 * PI * 3000.0 / SR).exp();
    let (mut hp, mut lp, mut prev) = (0.0f64, 0.0f64, 0.0f64);
    let (mut all, mut voc, mut cnt) = (0.0f64, 0.0f64, 0usize);
    let (mut env, mut band) = (Vec::new(), Vec::new());
    let mut buf = vec![0u8; 1 << 16];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let k = out.read(&mut buf).map_err(|e| e.to_string())?;
        if k == 0 {
            break;
        }
        carry.extend_from_slice(&buf[..k]);
        let usable = carry.len() / 4 * 4;
        for c in carry[..usable].chunks_exact(4) {
            let x = f32::from_le_bytes([c[0], c[1], c[2], c[3]]) as f64;
            hp = a * (hp + x - prev);
            prev = x;
            lp += b * (hp - lp);
            all += x * x;
            voc += lp * lp;
            cnt += 1;
            if cnt == HOP {
                push_hop(&mut env, &mut band, all, voc, cnt);
                if env.len() % 50 == 0 {
                    progress(0.55 + 0.45 * (env.len() as f32 * 0.1 / dur as f32).min(1.0), "Analyse du son…");
                }
                all = 0.0;
                voc = 0.0;
                cnt = 0;
            }
        }
        carry.drain(..usable);
    }
    if cnt > 0 {
        push_hop(&mut env, &mut band, all, voc, cnt);
    }
    let _ = child.wait();
    if env.is_empty() {
        return Err("aucun son lisible".into());
    }
    let mut sorted = env.clone();
    sorted.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let loud = sorted[(sorted.len() as f64 * 0.95) as usize];
    let (mut vol, mut burst, mut voice) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let from = ((i as f64 * dur / n as f64 * 10.0) as usize).min(env.len() - 1);
        let to = (((i + 1) as f64 * dur / n as f64 * 10.0) as usize).max(from + 1).min(env.len());
        let e = &env[from..to];
        let len = e.len() as f64;
        let m = e.iter().sum::<f64>() / len;
        let ratio = band[from..to].iter().sum::<f64>() / len;
        // la parole alterne syllabes et micro-pauses : son niveau varie beaucoup
        let varia = if m > 0.0 { (e.iter().map(|y| (y - m).powi(2)).sum::<f64>() / len).sqrt() / m } else { 0.0 };
        vol.push(m);
        burst.push(if i > 0 { (m - vol[i - 1]).max(0.0) } else { 0.0 });
        voice.push(if m > loud * 0.08 { (ratio * 1.4).min(1.0) * (varia * 2.0).min(1.0) } else { 0.0 });
    }
    Ok(Audio { vol: norm(&vol), burst: norm(&burst), voice, env })
}

fn analyse_video(path: &str, dur: f64, n: usize, progress: Progress) -> Result<Video, String> {
    const W: usize = 64;
    const H: usize = 36;
    const FRAME: usize = W * H * 3;
    let fps = format!("fps={:.6},scale={W}:{H}", n as f64 / dur);
    let mut child = tools::cmd("ffmpeg")
        .args(["-v", "error", "-i", path, "-an", "-vf", &fps, "-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("ffmpeg introuvable ({e}). Installez ffmpeg."))?;
    let mut out = child.stdout.take().unwrap();
    let (mut motion, mut cut, mut look, mut dark) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![false; n]);
    let mut prev: Option<(Vec<u8>, [f64; 64])> = None;
    let mut frame = vec![0u8; FRAME];
    let npx = (W * H) as f64;
    let mut i = 0;
    while i < n {
        let mut got = 0;
        while got < FRAME {
            let k = out.read(&mut frame[got..]).map_err(|e| e.to_string())?;
            if k == 0 {
                break;
            }
            got += k;
        }
        if got < FRAME {
            break;
        }
        let mut h = [0f64; 64];
        let (mut lum, mut lum2, mut sat) = (0.0, 0.0, 0.0);
        for p in frame.chunks_exact(3) {
            let (r, g, b) = (p[0] as f64, p[1] as f64, p[2] as f64);
            let l = 0.3 * r + 0.59 * g + 0.11 * b;
            lum += l;
            lum2 += l * l;
            sat += r.max(g).max(b) - r.min(g).min(b);
            h[((p[0] >> 6) * 16 + (p[1] >> 6) * 4 + (p[2] >> 6)) as usize] += 1.0;
        }
        lum /= npx;
        dark[i] = lum < 20.0;
        look[i] = sat / npx + (lum2 / npx - lum * lum).max(0.0).sqrt();
        if let Some((pf, ph)) = &prev {
            motion[i] = frame.iter().zip(pf).map(|(a, b)| (*a as f64 - *b as f64).abs()).sum();
            // changement de plan : la répartition des couleurs change nettement
            let d = h.iter().zip(ph.iter()).map(|(a, b)| (a - b).abs()).sum::<f64>() / (2.0 * npx);
            cut[i] = if d > 0.3 { (d * 1.5).min(1.0) } else { 0.0 };
        }
        prev = Some((frame.clone(), h));
        i += 1;
        if i % 5 == 0 {
            progress(0.03 + 0.52 * i as f32 / n as f32, "Analyse de l'image…");
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    if i < 2 {
        return Err("aucune image lisible".into());
    }
    Ok(Video { motion: norm(&motion), cut, look: norm(&look), dark })
}

pub fn analyse(path: &str, progress: Progress) -> Result<Analysis, String> {
    progress(0.01, "Lecture de la vidéo…");
    let dur = probe_duration(path)?;
    let n = (dur.ceil() as usize).clamp(2, 900);
    let video = analyse_video(path, dur, n, progress)?;
    let audio = if has_audio(path) { analyse_audio(path, dur, n, progress).ok() } else { None };
    Ok(Analysis { dur, n, audio, video })
}

/// Une image du film à l'instant `t` (RGB, w x h, bandes noires si besoin).
pub fn thumbnail(path: &str, t: f64, w: usize, h: usize) -> Option<(usize, usize, Vec<u8>)> {
    let filter = format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2");
    let out = tools::cmd("ffmpeg")
        .args(["-v", "error", "-ss", &format!("{t:.2}"), "-i", path, "-frames:v", "1", "-vf"])
        .arg(filter)
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    (out.stdout.len() == w * h * 3).then(|| (w, h, out.stdout))
}
