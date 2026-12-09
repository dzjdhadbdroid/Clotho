use clotho_core::select::{self, Clip, Params};
use clotho_core::{analysis, export};

const AIDE: &str = "Clotho : repère les moments forts d'une vidéo (nécessite ffmpeg).

Usage : clotho <video> [options]

  -p, --profil <nom>   equilibre (défaut), action, paroles, fete, voyage
  -n, --extraits <n>   nombre d'extraits (5)
  -l, --duree <s>      durée de chaque extrait en secondes (10)
      --vol, --sursauts, --voix, --mouvement, --plans, --image <0-100>
                       poids de chaque critère (remplace le profil)
      --sans-silences  ne pas caler les coupes sur les silences
      --bords          ignorer les 5 % du début et de la fin
      --repartir       répartir les extraits dans toute la vidéo
      --csv <fichier>  écrire les minutages en CSV
  -o, --sortie <f>     créer le montage (par exemple montage.mp4)
  -h, --aide           afficher cette aide";

fn fmt(s: f64) -> String {
    let s = s as u64;
    let (h, m) = (s / 3600, s / 60 % 60);
    if h > 0 { format!("{h}:{m:02}:{:02}", s % 60) } else { format!("{m:02}:{:02}", s % 60) }
}

struct Args {
    input: String,
    params: Params,
    csv: Option<String>,
    output: Option<String>,
}

fn parse() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let mut input = None;
    let mut params = Params { weights: select::preset("equilibre").unwrap(), count: 5, len: 10.0, snap: true, trim: false, spread: false };
    let (mut csv, mut output) = (None, None);
    let mut overrides: Vec<(usize, f64)> = Vec::new();
    let mut profil = None;
    while let Some(a) = it.next() {
        let mut val = |name: &str| it.next().ok_or(format!("{name} attend une valeur"));
        let num = |s: String, name: &str| s.replace(',', ".").parse::<f64>().map_err(|_| format!("{name} : « {s} » n'est pas un nombre"));
        match a.as_str() {
            "-h" | "--aide" | "--help" => {
                println!("{AIDE}");
                std::process::exit(0);
            }
            "-p" | "--profil" => profil = Some(val("--profil")?),
            "-n" | "--extraits" => params.count = num(val("--extraits")?, "--extraits")?.max(1.0) as usize,
            "-l" | "--duree" => params.len = num(val("--duree")?, "--duree")?.max(1.0),
            "--vol" => overrides.push((0, num(val("--vol")?, "--vol")?)),
            "--sursauts" => overrides.push((1, num(val("--sursauts")?, "--sursauts")?)),
            "--voix" => overrides.push((2, num(val("--voix")?, "--voix")?)),
            "--mouvement" => overrides.push((3, num(val("--mouvement")?, "--mouvement")?)),
            "--plans" => overrides.push((4, num(val("--plans")?, "--plans")?)),
            "--image" => overrides.push((5, num(val("--image")?, "--image")?)),
            "--sans-silences" => params.snap = false,
            "--bords" => params.trim = true,
            "--repartir" => params.spread = true,
            "--csv" => csv = Some(val("--csv")?),
            "-o" | "--sortie" => output = Some(val("--sortie")?),
            s if s.starts_with('-') => return Err(format!("option inconnue : {s}")),
            _ => input = Some(a),
        }
    }
    if let Some(p) = profil {
        params.weights = select::preset(&p).ok_or(format!("profil inconnu : {p}"))?;
    }
    if !overrides.is_empty() {
        params.weights = [0.0; 6];
        for (k, w) in overrides {
            params.weights[k] = w.clamp(0.0, 100.0);
        }
    }
    Ok(Args { input: input.ok_or("indiquez une vidéo (clotho --aide)")?, params, csv, output })
}

fn run() -> Result<(), String> {
    let args = parse()?;
    eprintln!("Analyse de {}…", args.input);
    let a = analysis::analyse(&args.input, &|_, _| {})?;
    if a.audio.is_none() {
        eprintln!("Pas de son exploitable : analyse de l'image seulement.");
    }
    let clips = select::pick(&a, &args.params);
    if clips.is_empty() {
        return Err("aucun passage ne correspond ; augmentez un critère ou changez de profil".into());
    }
    let best = clips.iter().map(|c| c.score).fold(0.0, f64::max);
    println!("Durée {} · {} extrait(s)", fmt(a.dur), clips.len());
    for c in &clips {
        println!("  {} → {}   {:>3}/100   {}", fmt(c.start), fmt(c.end), (c.score / best * 100.0).round(), c.reason);
    }
    let total: f64 = clips.iter().map(|c| c.end - c.start).sum();
    println!("Montage : {:.1} s sur {:.1} s", total, a.dur);
    if let Some(path) = &args.csv {
        write_csv(path, &clips)?;
        println!("Minutages écrits dans {path}");
    }
    if let Some(out) = &args.output {
        eprintln!("Création de {out}…");
        export::export(&args.input, out, &clips, a.audio.is_some())?;
        println!("Montage enregistré : {out}");
    }
    Ok(())
}

fn write_csv(path: &str, clips: &[Clip]) -> Result<(), String> {
    let mut s = String::from("debut;fin;raison\n");
    for c in clips {
        s += &format!("{};{};{}\n", fmt(c.start), fmt(c.end), c.reason);
    }
    std::fs::write(path, s).map_err(|e| e.to_string())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Erreur : {e}");
        std::process::exit(1);
    }
}
