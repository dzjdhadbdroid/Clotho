//! Création du montage avec ffmpeg (filtres trim + concat).
use crate::select::Clip;
use crate::tools;
use std::process::Stdio;

pub fn export(input: &str, output: &str, clips: &[Clip], with_audio: bool) -> Result<(), String> {
    if clips.is_empty() {
        return Err("aucun extrait à exporter".into());
    }
    let mut script = String::new();
    let mut labels = String::new();
    for (i, c) in clips.iter().enumerate() {
        script += &format!("[0:v]trim=start={:.3}:end={:.3},setpts=PTS-STARTPTS[v{i}];", c.start, c.end);
        labels += &format!("[v{i}]");
        if with_audio {
            script += &format!("[0:a]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS[a{i}];", c.start, c.end);
            labels += &format!("[a{i}]");
        }
    }
    // dimensions paires exigées par H.264
    script += &format!("{labels}concat=n={}:v=1:a={}[vc]{};[vc]scale=trunc(iw/2)*2:trunc(ih/2)*2,setsar=1[v]", clips.len(), with_audio as u8, if with_audio { "[a]" } else { "" });
    let file = std::env::temp_dir().join(format!("clotho-{}.txt", std::process::id()));
    std::fs::write(&file, script).map_err(|e| e.to_string())?;
    let mut cmd = tools::cmd("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-y", "-i", input, "-filter_complex_script"])
        .arg(&file)
        .args(["-map", "[v]"]);
    if with_audio {
        cmd.args(["-map", "[a]", "-c:a", "aac"]);
    }
    cmd.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p", "-movflags", "+faststart", output]);
    cmd.stdout(Stdio::null()).stderr(Stdio::piped());
    let result = cmd.output().map_err(|e| format!("ffmpeg ne démarre pas ({e})."));
    let _ = std::fs::remove_file(&file);
    let out = result?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr).to_string();
    let tail: Vec<&str> = text.lines().rev().filter(|l| !l.trim().is_empty()).take(3).collect();
    Err(format!("ffmpeg a échoué : {}", tail.into_iter().rev().collect::<Vec<_>>().join(" | ")))
}
