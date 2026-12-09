//! Premier lancement : télécharge ffmpeg dans le dossier de l'utilisateur, sans rien demander.
use clotho_core::tools;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;

#[derive(Clone)]
pub enum State {
    Checking,
    /// (avancement entre 0 et 1, texte)
    Downloading(f32, String),
    Ready,
    Failed(String),
}

const URLS: [&str; 2] = [
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
];

fn base_dir() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .map(|d| d.join("Clotho").join("bin"))
        .ok_or_else(|| "Dossier de l'utilisateur introuvable.".to_string())
}

pub fn run(report: &dyn Fn(State)) -> Result<(), String> {
    report(State::Checking);
    let dir = base_dir()?;
    if ["ffmpeg.exe", "ffprobe.exe", "ffplay.exe"].iter().all(|f| dir.join(f).exists()) {
        tools::set_dir(dir);
        if tools::available() {
            return Ok(());
        }
        return Err("ffmpeg est installé mais ne démarre pas. Supprimez le dossier %LOCALAPPDATA%\\Clotho puis relancez.".into());
    }
    if tools::available() {
        return Ok(());
    }
    if !cfg!(windows) {
        return Err("ffmpeg est introuvable. Installez-le (par exemple : sudo apt install ffmpeg).".into());
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("Impossible de créer {} : {e}", dir.display()))?;
    let zip_path = dir.join("ffmpeg.zip");
    let mut last = String::new();
    let mut done = false;
    for url in URLS {
        match download(url, &zip_path, report) {
            Ok(()) => {
                done = true;
                break;
            }
            Err(e) => last = e,
        }
    }
    if !done {
        return Err(format!("Téléchargement de ffmpeg impossible. Vérifiez votre connexion internet. ({last})"));
    }
    report(State::Downloading(1.0, "Installation de ffmpeg…".into()));
    let unzipped = unzip(&zip_path, &dir);
    let _ = std::fs::remove_file(&zip_path);
    unzipped?;
    tools::set_dir(dir);
    if tools::available() {
        Ok(())
    } else {
        Err("ffmpeg a été installé mais ne démarre pas.".into())
    }
}

fn download(url: &str, dest: &PathBuf, report: &dyn Fn(State)) -> Result<(), String> {
    let resp = ureq::get(url).call().map_err(|e| e.to_string())?;
    let total: Option<u64> = resp.header("Content-Length").and_then(|s| s.parse().ok());
    let mut reader = resp.into_reader();
    let mut file = File::create(dest).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 1 << 16];
    let (mut done, mut since) = (0u64, 0u64);
    loop {
        let k = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if k == 0 {
            break;
        }
        file.write_all(&buf[..k]).map_err(|e| e.to_string())?;
        done += k as u64;
        since += k as u64;
        if since > 512 * 1024 {
            since = 0;
            let mo = done / 1_000_000;
            let (p, t) = match total {
                Some(t) if t > 0 => (done as f32 / t as f32, format!("Téléchargement de ffmpeg : {mo} Mo sur {} Mo", t / 1_000_000)),
                _ => (0.0, format!("Téléchargement de ffmpeg : {mo} Mo")),
            };
            report(State::Downloading(p.min(0.99), t));
        }
    }
    if done < 1_000_000 {
        return Err("fichier incomplet".into());
    }
    Ok(())
}

fn unzip(zip_path: &PathBuf, dir: &PathBuf) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut found = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().replace('\\', "/");
        for exe in ["ffmpeg.exe", "ffprobe.exe", "ffplay.exe"] {
            if name.ends_with(&format!("/bin/{exe}")) {
                let mut out = File::create(dir.join(exe)).map_err(|e| e.to_string())?;
                std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
                found += 1;
            }
        }
    }
    if found < 3 {
        return Err("L'archive de ffmpeg ne contient pas ce qui est attendu.".into());
    }
    Ok(())
}
