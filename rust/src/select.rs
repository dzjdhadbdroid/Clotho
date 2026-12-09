//! Choix des extraits : note par seconde, meilleures fenêtres, coupes calées sur les silences.
use crate::analysis::Analysis;

/// (clé, nom affiché, vient du son)
pub const CRIT: [(&str, &str, bool); 6] = [
    ("vol", "Volume", true),
    ("burst", "Sursauts sonores", true),
    ("voice", "Voix (probable)", true),
    ("motion", "Mouvement", false),
    ("cut", "Changements de plan", false),
    ("look", "Image colorée et contrastée", false),
];

pub const PRESETS: [(&str, [f64; 6]); 5] = [
    ("equilibre", [50.0, 40.0, 40.0, 40.0, 20.0, 20.0]),
    ("action", [60.0, 80.0, 0.0, 90.0, 30.0, 0.0]),
    ("paroles", [20.0, 10.0, 100.0, 0.0, 0.0, 0.0]),
    ("fete", [80.0, 60.0, 20.0, 60.0, 30.0, 30.0]),
    ("voyage", [10.0, 0.0, 0.0, 30.0, 60.0, 100.0]),
];

pub fn preset(name: &str) -> Option<[f64; 6]> {
    let n = name.to_lowercase().replace(['é', 'è'], "e");
    PRESETS.iter().find(|(k, _)| *k == n).map(|(_, w)| *w)
}

pub struct Params {
    pub weights: [f64; 6],
    pub count: usize,
    pub len: f64,
    pub snap: bool,
    pub trim: bool,
    pub spread: bool,
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub start: f64,
    pub end: f64,
    pub score: f64,
    pub reason: String,
}

fn feature<'a>(a: &'a Analysis, k: usize) -> Option<&'a [f64]> {
    match k {
        0 => a.audio.as_ref().map(|x| &x.vol[..]),
        1 => a.audio.as_ref().map(|x| &x.burst[..]),
        2 => a.audio.as_ref().map(|x| &x.voice[..]),
        3 => Some(&a.video.motion[..]),
        4 => Some(&a.video.cut[..]),
        _ => Some(&a.video.look[..]),
    }
}

/// Déplace une coupe vers l'instant le plus calme à moins de 2 s.
fn quiet(env: &[f64], t: f64, dur: f64) -> f64 {
    let mid = (t * 10.0).round() as i64;
    let (mut best, mut val) = (mid.clamp(0, env.len() as i64 - 1), f64::INFINITY);
    for i in (mid - 20).max(0)..=(mid + 20).min(env.len() as i64 - 1) {
        let v = env[i as usize] * (1.0 + (i - mid).abs() as f64 / 40.0);
        if v < val {
            val = v;
            best = i;
        }
    }
    dur.min((best as f64 + 0.5) / 10.0)
}

pub fn pick(a: &Analysis, p: &Params) -> Vec<Clip> {
    let (dur, n) = (a.dur, a.n);
    let step = dur / n as f64;
    let used: Vec<(usize, f64)> = (0..6)
        .filter(|&k| p.weights[k] > 0.0 && feature(a, k).is_some())
        .map(|k| (k, p.weights[k]))
        .collect();
    let total: f64 = used.iter().map(|u| u.1).sum::<f64>().max(1e-9);
    let score: Vec<f64> = (0..n)
        .map(|i| {
            let s: f64 = used.iter().map(|&(k, w)| w * feature(a, k).unwrap()[i]).sum::<f64>() / total;
            if a.video.dark[i] { s * 0.3 } else { s }
        })
        .collect();
    let len = p.len.min(dur);
    let size = ((len / step).round() as usize).clamp(1, n);
    let edge = if p.trim && dur * 0.9 >= len { dur * 0.05 } else { 0.0 };
    let gap = if p.spread { (dur / p.count as f64 - len).max(0.0) } else { 0.0 };
    let mut wins: Vec<(usize, f64)> = (0..=n - size)
        .map(|i| (i, score[i..i + size].iter().sum::<f64>() / size as f64))
        .collect();
    wins.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap());
    let mut clips: Vec<Clip> = Vec::new();
    for (i, s) in wins {
        if clips.len() >= p.count || s <= 0.0 {
            break;
        }
        let start = (i as f64 * step).min(dur - len).max(0.0);
        let end = start + len;
        if start < edge - 0.01 || end > dur - edge + 0.01 {
            continue;
        }
        if clips.iter().any(|c| start < c.end + gap && end > c.start - gap) {
            continue;
        }
        let mut parts: Vec<(&str, f64)> = used
            .iter()
            .map(|&(k, w)| (CRIT[k].1, w * feature(a, k).unwrap()[i..i + size].iter().sum::<f64>()))
            .filter(|x| x.1 > 0.0)
            .collect();
        parts.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap());
        let reason = parts.iter().take(2).map(|x| x.0).collect::<Vec<_>>().join(" + ");
        clips.push(Clip { start, end, score: s, reason });
    }
    // on écarte le remplissage sans intérêt
    if let Some(best) = clips.first().map(|c| c.score) {
        clips.retain(|c| c.score >= best * 0.15);
    }
    clips.sort_by(|x, y| x.start.partial_cmp(&y.start).unwrap());
    if p.snap {
        if let Some(audio) = &a.audio {
            let mut last = 0.0f64;
            for k in 0..clips.len() {
                let next = clips.get(k + 1).map(|c| c.start).unwrap_or(dur);
                let (s, e) = (clips[k].start, clips[k].end);
                let from = last.max(quiet(&audio.env, s, dur));
                let to = next.max(e).min(quiet(&audio.env, e, dur));
                if to - from >= len * 0.6 {
                    clips[k].start = from;
                    clips[k].end = to;
                }
                clips[k].start = clips[k].start.max(last);
                last = clips[k].end;
            }
        }
    }
    clips
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{norm, Video};

    fn synthetic(n: usize, hot: std::ops::Range<usize>) -> Analysis {
        let motion: Vec<f64> = (0..n).map(|i| if hot.contains(&i) { 1.0 } else { 0.05 }).collect();
        Analysis {
            dur: n as f64,
            n,
            audio: None,
            video: Video { motion, cut: vec![0.0; n], look: vec![0.0; n], dark: vec![false; n] },
        }
    }

    fn params(count: usize, len: f64) -> Params {
        Params { weights: preset("action").unwrap(), count, len, snap: false, trim: false, spread: false }
    }

    #[test]
    fn norm_reste_entre_0_et_1() {
        let v = norm(&[0.0, 1.0, 2.0, 3.0, 100.0, 5.0, 6.0, 7.0, 8.0, 9.0]);
        assert!(v.iter().all(|x| (0.0..=1.0).contains(x)));
        assert!(norm(&[2.0; 5]).iter().all(|x| *x == 0.0));
    }

    #[test]
    fn trouve_la_zone_animee() {
        let a = synthetic(30, 10..15);
        let c = pick(&a, &params(1, 5.0));
        assert_eq!(c.len(), 1);
        assert!(c[0].start >= 9.0 && c[0].end <= 16.0, "{:?}", c[0]);
    }

    #[test]
    fn pas_de_chevauchement_et_ordre_chronologique() {
        let a = synthetic(60, 20..40);
        let c = pick(&a, &params(3, 5.0));
        for w in c.windows(2) {
            assert!(w[0].end <= w[1].start);
        }
    }

    #[test]
    fn ignore_les_bords_si_demande() {
        let a = synthetic(100, 0..10);
        let mut p = params(1, 5.0);
        p.trim = true;
        let c = pick(&a, &p);
        assert!(c.iter().all(|x| x.start >= 5.0 - 0.01));
    }
}
