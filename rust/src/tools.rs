//! Accès à ffmpeg et ffprobe : dossier choisi par l'application, sinon le PATH.
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Indique le dossier qui contient ffmpeg et ffprobe (installés par l'application).
pub fn set_dir(p: PathBuf) {
    let _ = DIR.set(p);
}

/// Crée une commande ffmpeg ou ffprobe, sans fenêtre de console sous Windows.
#[allow(unused_mut)]
pub fn cmd(name: &str) -> Command {
    let mut c = match DIR.get() {
        Some(d) => {
            let mut p = d.join(name);
            if cfg!(windows) {
                p.set_extension("exe");
            }
            Command::new(p)
        }
        None => Command::new(name),
    };
    // Sans console (application Windows), ffmpeg ne doit hériter d'aucune entrée ni sortie.
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// Vrai si ffmpeg répond.
pub fn available() -> bool {
    cmd("ffmpeg").arg("-version").output().map(|o| o.status.success()).unwrap_or(false)
        && cmd("ffprobe").arg("-version").output().map(|o| o.status.success()).unwrap_or(false)
}
