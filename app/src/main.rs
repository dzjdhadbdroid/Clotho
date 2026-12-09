#![windows_subsystem = "windows"]

mod setup;

use clotho_core::analysis::{self, Analysis};
use clotho_core::export;
use clotho_core::select::{self, Clip, Params, CRIT, PRESETS};
use eframe::egui::{self, Color32, RichText};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

const GOLD: Color32 = Color32::from_rgb(224, 180, 87);
const BG: Color32 = Color32::from_rgb(15, 14, 19);
const PANEL: Color32 = Color32::from_rgb(23, 22, 29);
const DIM: Color32 = Color32::from_rgb(74, 72, 83);
const MUTED: Color32 = Color32::from_rgb(162, 159, 171);
const LABELS: [&str; 5] = ["Équilibré", "Action", "Paroles", "Fête", "Voyage"];

enum Msg {
    Setup(setup::State),
    Progress(f32, String),
    Analysed(Result<Analysis, String>),
    Thumb(i64, Option<(usize, usize, Vec<u8>)>),
    Exported(Result<PathBuf, String>),
    Preview(Result<PathBuf, String>),
}

fn emit(tx: &Sender<Msg>, ctx: &egui::Context, m: Msg) {
    let _ = tx.send(m);
    ctx.request_repaint();
}

fn clock(s: f64) -> String {
    let t = (s * 10.0).round() as u64;
    format!("{}:{:04.1}", t / 600, (t % 600) as f64 / 10.0)
}

fn fmt(s: f64) -> String {
    let s = s as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn thumb_key(c: &Clip) -> i64 {
    ((c.start + c.end) * 5.0).round() as i64
}

#[allow(unused_variables)]
fn open_file(p: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(p).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(p).spawn();
    }
}

struct App {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    setup: setup::State,
    path: Option<PathBuf>,
    analysis: Option<Analysis>,
    progress: Option<(f32, String)>,
    weights: [f64; 6],
    preset: Option<usize>,
    count: usize,
    len: f64,
    snap: bool,
    trim: bool,
    spread: bool,
    show_settings: bool,
    clips: Vec<(Clip, bool)>,
    thumbs: HashMap<i64, egui::TextureHandle>,
    requested: HashSet<i64>,
    busy: bool,
    status: String,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.selection.bg_fill = Color32::from_rgb(92, 74, 32);
        v.selection.stroke = egui::Stroke::new(1.0, GOLD);
        v.hyperlink_color = GOLD;
        cc.egui_ctx.set_visuals(v);
        let (tx, rx) = channel();
        let app = App {
            tx,
            rx,
            setup: setup::State::Checking,
            path: None,
            analysis: None,
            progress: None,
            weights: PRESETS[0].1,
            preset: Some(0),
            count: 5,
            len: 10.0,
            snap: true,
            trim: false,
            spread: false,
            show_settings: false,
            clips: Vec::new(),
            thumbs: HashMap::new(),
            requested: HashSet::new(),
            busy: false,
            status: String::new(),
        };
        app.start_setup(&cc.egui_ctx);
        app
    }

    fn start_setup(&self, ctx: &egui::Context) {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = setup::run(&|s| emit(&tx, &ctx, Msg::Setup(s)));
            let end = match r {
                Ok(()) => setup::State::Ready,
                Err(e) => setup::State::Failed(e),
            };
            emit(&tx, &ctx, Msg::Setup(end));
        });
    }

    fn open(&mut self, ctx: &egui::Context, p: PathBuf) {
        self.analysis = None;
        self.clips.clear();
        self.thumbs.clear();
        self.requested.clear();
        self.status.clear();
        self.progress = Some((0.0, "Ouverture…".into()));
        self.path = Some(p.clone());
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = analysis::analyse(&p.to_string_lossy(), &|f, t| emit(&tx, &ctx, Msg::Progress(f, t.to_string())));
            emit(&tx, &ctx, Msg::Analysed(r));
        });
    }

    fn repick(&mut self, ctx: &egui::Context) {
        let p = Params { weights: self.weights, count: self.count, len: self.len, snap: self.snap, trim: self.trim, spread: self.spread };
        let picked = match &self.analysis {
            Some(a) => select::pick(a, &p),
            None => return,
        };
        self.clips = picked.into_iter().map(|c| (c, true)).collect();
        let Some(path) = self.path.clone() else { return };
        for (c, _) in &self.clips {
            let key = thumb_key(c);
            if self.requested.insert(key) {
                let (tx, ctx, path, t) = (self.tx.clone(), ctx.clone(), path.clone(), (c.start + c.end) / 2.0);
                std::thread::spawn(move || {
                    let img = analysis::thumbnail(&path.to_string_lossy(), t);
                    emit(&tx, &ctx, Msg::Thumb(key, img));
                });
            }
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Setup(s) => self.setup = s,
                Msg::Progress(p, t) => self.progress = Some((p, t)),
                Msg::Analysed(r) => {
                    self.progress = None;
                    match r {
                        Ok(a) => {
                            self.analysis = Some(a);
                            self.repick(ctx);
                        }
                        Err(e) => self.status = format!("Erreur : {e}"),
                    }
                }
                Msg::Thumb(k, img) => {
                    if let Some((w, h, rgb)) = img {
                        let tex = ctx.load_texture(format!("thumb{k}"), egui::ColorImage::from_rgb([w, h], &rgb), Default::default());
                        self.thumbs.insert(k, tex);
                    }
                }
                Msg::Exported(r) => {
                    self.busy = false;
                    self.status = match r {
                        Ok(p) => format!("Montage enregistré : {}", p.display()),
                        Err(e) => format!("Erreur : {e}"),
                    };
                }
                Msg::Preview(r) => {
                    self.busy = false;
                    match r {
                        Ok(p) => {
                            open_file(&p);
                            self.status = "Aperçu ouvert dans votre lecteur vidéo.".into();
                        }
                        Err(e) => self.status = format!("Erreur : {e}"),
                    }
                }
            }
        }
    }

    fn with_audio(&self) -> bool {
        self.analysis.as_ref().map(|a| a.audio.is_some()).unwrap_or(false)
    }

    fn export(&mut self, ctx: &egui::Context) {
        let Some(path) = self.path.clone() else { return };
        let clips: Vec<Clip> = self.clips.iter().filter(|c| c.1).map(|c| c.0.clone()).collect();
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "video".into());
        let Some(out) = rfd::FileDialog::new().set_file_name(format!("{stem}-clotho.mp4")).add_filter("Vidéo MP4", &["mp4"]).save_file() else {
            return;
        };
        self.busy = true;
        self.status = "Création du montage…".into();
        let (tx, ctx, audio) = (self.tx.clone(), ctx.clone(), self.with_audio());
        std::thread::spawn(move || {
            let r = export::export(&path.to_string_lossy(), &out.to_string_lossy(), &clips, audio).map(|_| out.clone());
            emit(&tx, &ctx, Msg::Exported(r));
        });
    }

    fn preview(&mut self, ctx: &egui::Context, idx: usize) {
        let Some(path) = self.path.clone() else { return };
        let clip = self.clips[idx].0.clone();
        let tmp = std::env::temp_dir().join(format!("clotho-apercu-{idx}.mp4"));
        self.busy = true;
        self.status = "Préparation de l'aperçu…".into();
        let (tx, ctx, audio) = (self.tx.clone(), ctx.clone(), self.with_audio());
        std::thread::spawn(move || {
            let r = export::export(&path.to_string_lossy(), &tmp.to_string_lossy(), &[clip], audio).map(|_| tmp.clone());
            emit(&tx, &ctx, Msg::Preview(r));
        });
    }

    fn pick_file(&mut self, ctx: &egui::Context) {
        if let Some(p) = rfd::FileDialog::new().add_filter("Vidéos", &["mp4", "mov", "mkv", "avi", "webm", "m4v"]).pick_file() {
            self.open(ctx, p);
        }
    }

    fn setup_screen(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(140.0);
                match self.setup.clone() {
                    setup::State::Failed(e) => {
                        ui.label(RichText::new("Préparation impossible").size(20.0));
                        ui.add_space(8.0);
                        ui.label(RichText::new(e).color(MUTED));
                        ui.add_space(12.0);
                        if ui.button("Réessayer").clicked() {
                            self.setup = setup::State::Checking;
                            self.start_setup(ctx);
                        }
                    }
                    setup::State::Downloading(p, t) => {
                        ui.label(RichText::new("Premier lancement : installation de ffmpeg").size(20.0));
                        ui.label(RichText::new("Cela ne se produit qu'une seule fois.").color(MUTED));
                        ui.add_space(12.0);
                        ui.add(egui::ProgressBar::new(p).text(t).fill(GOLD).desired_width(420.0));
                    }
                    _ => {
                        ui.label(RichText::new("Préparation…").size(20.0));
                        ui.add_space(12.0);
                        ui.add(egui::ProgressBar::new(0.0).animate(true).fill(GOLD).desired_width(420.0));
                    }
                }
            });
        });
    }

    fn start_screen(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(140.0);
                ui.label(RichText::new("Déposez votre vidéo ici").size(22.0));
                ui.label(RichText::new("Elle reste sur votre ordinateur.").color(MUTED));
                ui.add_space(14.0);
                match self.progress.clone() {
                    Some((p, t)) => {
                        ui.add(egui::ProgressBar::new(p).text(t).fill(GOLD).desired_width(420.0));
                    }
                    None => {
                        if ui.button("Choisir une vidéo…").clicked() {
                            self.pick_file(ctx);
                        }
                    }
                }
                if !self.status.is_empty() {
                    ui.add_space(12.0);
                    ui.label(RichText::new(&self.status).color(MUTED));
                }
            });
        });
    }

    fn main_screen(&mut self, ctx: &egui::Context, a: Analysis) -> Analysis {
        let (mut changed, mut export_req, mut preview) = (false, false, None);
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                waveform(ui, &a, &self.clips);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    for i in 0..PRESETS.len() {
                        if ui.selectable_label(self.preset == Some(i), LABELS[i]).clicked() {
                            self.weights = PRESETS[i].1;
                            self.preset = Some(i);
                            changed = true;
                        }
                    }
                    ui.separator();
                    if ui.selectable_label(self.show_settings, "Réglages").clicked() {
                        self.show_settings = !self.show_settings;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let kept: f64 = self.clips.iter().filter(|c| c.1).map(|c| c.0.end - c.0.start).sum();
                        let label = RichText::new("Exporter").strong().color(Color32::from_rgb(28, 22, 8));
                        let btn = egui::Button::new(label).fill(GOLD).rounding(20.0).min_size(egui::vec2(110.0, 32.0));
                        if ui.add_enabled(!self.busy && kept > 0.0, btn).clicked() {
                            export_req = true;
                        }
                        ui.label(RichText::new(format!("{} - {}", clock(a.dur), clock(kept))).color(MUTED));
                    });
                });
                if self.show_settings {
                    ui.add_space(8.0);
                    egui::Frame::none().fill(PANEL).inner_margin(12.0).rounding(8.0).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Extraits");
                            changed |= ui.add(egui::DragValue::new(&mut self.count).range(1..=30)).changed();
                            ui.label("Durée");
                            changed |= ui.add(egui::DragValue::new(&mut self.len).range(3.0..=120.0).suffix(" s")).changed();
                        });
                        ui.add_space(6.0);
                        for (k, (_, name, audio)) in CRIT.iter().enumerate() {
                            let off = *audio && a.audio.is_none();
                            let r = ui.add_enabled(!off, egui::Slider::new(&mut self.weights[k], 0.0..=100.0).step_by(10.0).text(*name));
                            if r.changed() {
                                self.preset = None;
                                changed = true;
                            }
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            changed |= ui.add_enabled(a.audio.is_some(), egui::Checkbox::new(&mut self.snap, "Couper pendant les silences")).changed();
                            changed |= ui.checkbox(&mut self.trim, "Ignorer le début et la fin (5 %)").changed();
                            changed |= ui.checkbox(&mut self.spread, "Répartir dans toute la vidéo").changed();
                        });
                        ui.label(RichText::new("La voix est une estimation : l'application ne comprend pas les paroles.").color(MUTED).small());
                    });
                }
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    for idx in 0..self.clips.len() {
                        let key = thumb_key(&self.clips[idx].0);
                        egui::Frame::none().fill(PANEL).inner_margin(8.0).rounding(8.0).show(ui, |ui| {
                            ui.set_width(192.0);
                            match self.thumbs.get(&key) {
                                Some(tex) => {
                                    ui.image(tex);
                                }
                                None => {
                                    ui.allocate_space(egui::vec2(192.0, 108.0));
                                }
                            }
                            let (start, end) = (self.clips[idx].0.start, self.clips[idx].0.end);
                            ui.horizontal(|ui| {
                                ui.label(format!("{} - {}", fmt(start), fmt(end)));
                                if ui.checkbox(&mut self.clips[idx].1, "").changed() {
                                    self.status.clear();
                                }
                            });
                            ui.label(RichText::new(self.clips[idx].0.reason.clone()).color(MUTED).small());
                            if ui.add_enabled(!self.busy, egui::Button::new("Voir")).clicked() {
                                preview = Some(idx);
                            }
                        });
                    }
                });
                if self.clips.is_empty() {
                    ui.label(RichText::new("Aucun passage ne correspond. Augmentez un critère ou changez de profil.").color(MUTED));
                }
                if !self.status.is_empty() {
                    ui.add_space(10.0);
                    ui.label(RichText::new(&self.status).color(MUTED));
                }
            });
        });
        self.analysis = Some(a);
        if changed {
            self.repick(ctx);
        }
        if export_req {
            self.export(ctx);
        }
        if let Some(i) = preview {
            self.preview(ctx, i);
        }
        self.analysis.take().unwrap()
    }
}

fn waveform(ui: &mut egui::Ui, a: &Analysis, clips: &[(Clip, bool)]) {
    const H: f32 = 68.0;
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, H), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let count = ((w / 6.0) as usize).max(1);
    let src: &[f64] = match &a.audio {
        Some(x) => &x.env,
        None => &a.video.motion,
    };
    let levels: Vec<f64> = (0..count)
        .map(|i| {
            let from = i * src.len() / count;
            let to = ((i + 1) * src.len() / count).max(from + 1).min(src.len());
            src[from..to].iter().cloned().fold(0.0, f64::max)
        })
        .collect();
    let max = levels.iter().cloned().fold(1e-9, f64::max);
    for (i, v) in levels.iter().enumerate() {
        let t = (i as f64 + 0.5) / count as f64 * a.dur;
        let kept = clips.iter().any(|(c, keep)| *keep && t >= c.start && t <= c.end);
        let color = if kept { GOLD } else { DIM };
        let k = (v / max) as f32;
        let x = rect.left() + i as f32 * 6.0;
        let r = if k < 0.04 {
            egui::Rect::from_min_size(egui::pos2(x, rect.center().y - 0.5), egui::vec2(4.0, 1.0))
        } else {
            let h = (k * (H - 8.0)).max(4.0);
            egui::Rect::from_min_size(egui::pos2(x, rect.center().y - h / 2.0), egui::vec2(4.0, h))
        };
        painter.rect_filled(r, 0.0, color);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        let ready = matches!(self.setup, setup::State::Ready);
        if self.progress.is_some() || self.busy || matches!(self.setup, setup::State::Downloading(..)) {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        if ready && self.progress.is_none() {
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            if let Some(p) = dropped.into_iter().find_map(|f| f.path) {
                self.open(ctx, p);
            }
        }
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("C L O T H O").size(22.0).strong().color(GOLD));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ready && self.progress.is_none() && self.analysis.is_some() && ui.button("Ouvrir une autre vidéo…").clicked() {
                        self.pick_file(ctx);
                    }
                    if let Some(p) = &self.path {
                        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        ui.label(RichText::new(name).color(MUTED));
                    }
                });
            });
            ui.add_space(8.0);
        });
        if !ready {
            self.setup_screen(ctx);
        } else if let Some(a) = self.analysis.take() {
            let a = self.main_screen(ctx, a);
            self.analysis = Some(a);
        } else {
            self.start_screen(ctx);
        }
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 760.0]).with_min_inner_size([640.0, 480.0]).with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("Clotho", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
