#![windows_subsystem = "windows"]
mod adb;
use base64::Engine;
use eframe::egui::{self, Color32, RichText};
use std::{io::Write, sync::mpsc, thread};

const PRIMARY: Color32 = Color32::from_rgb(0, 106, 96);
const TONAL: Color32 = Color32::from_rgb(204, 232, 226);
const SURFACE: Color32 = Color32::from_rgb(244, 251, 248);
const CARD: Color32 = Color32::from_rgb(233, 239, 237);
/// Removing these can stop the phone from booting or being usable.
const CRITICAL: [&str; 9] = ["android", "com.android.systemui", "com.android.settings", "com.android.shell",
    "com.android.phone", "com.android.providers.settings", "com.google.android.packageinstaller",
    "com.android.packageinstaller", "com.google.android.gms"];

/// Panduan kasar berdasarkan nama package, bukan jaminan.
fn rating(id: &str, system: bool) -> (&'static str, Color32) {
    const RISK: [&str; 14] = ["systemui", "provider", "telephony", "telecom", ".phone", ".ims", "bluetooth",
        "inputmethod", "webview", "permissioncontroller", "packageinstaller", "launcher", "framework", "com.android.server"];
    const SAFE: [&str; 9] = ["com.facebook.", "com.google.android.youtube", "com.google.android.apps.tachyon",
        "com.google.android.videos", "com.google.android.apps.youtube.music", "com.google.android.apps.magazines",
        "com.google.android.feedback", "com.vivo.Tips", "com.netflix."];
    if CRITICAL.contains(&id) || (system && RISK.iter().any(|k| id.contains(k))) {
        ("Tidak aman", Color32::from_rgb(186, 26, 26))
    } else if !system || SAFE.iter().any(|k| id.starts_with(k)) {
        ("Aman", PRIMARY)
    } else {
        ("Hati-hati", Color32::from_rgb(150, 90, 0))
    }
}

struct Pkg { id: String, name: String, system: bool, installed: bool, enabled: bool, icon: Option<egui::TextureHandle>, selected: bool }
struct Raw { id: String, name: String, system: bool, installed: bool, enabled: bool, icon: Option<egui::ColorImage> }
enum Msg { Apps(Vec<Raw>), Status(String) }
#[derive(Clone, Copy, PartialEq)]
enum Action { Disable, Enable, Uninstall, Restore, Stop }
#[derive(Clone, Copy, PartialEq)]
enum Filter { All, User, System, Disabled, Removed }

fn load() -> Result<Vec<Raw>, String> {
    if adb::run(&["get-state"])?.trim() != "device" { return Err("HP belum siap".into()); }
    let dex = adb::dir().join("icons.dex");
    adb::run(&["push", &dex.to_string_lossy(), "/data/local/tmp/debloater.dex"])?;
    let out = adb::run(&["shell", "CLASSPATH=/data/local/tmp/debloater.dex app_process /system/bin Icons"])?;
    let mut apps: Vec<Raw> = out.lines().filter_map(|l| {
        let f: Vec<&str> = l.trim_end().split('\t').collect();
        if f.first() != Some(&"APP") || f.len() < 6 { return None; }
        let icon = f.get(6).and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok())
            .and_then(|b| image::load_from_memory(&b).ok())
            .map(|i| { let i = i.to_rgba8(); egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i) });
        Some(Raw { id: f[1].into(), name: f[2].into(), system: f[3] != "0", installed: f[4] != "0", enabled: f[5] != "0", icon })
    }).collect();
    if apps.is_empty() { return Err(format!("Gagal membaca aplikasi: {out}")); }
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(apps)
}

fn apply(action: Action, id: &str, root: bool) -> String {
    let args: &[&str] = match action {
        Action::Disable => &["shell", "pm", "disable-user", "--user", "0", id],
        Action::Enable => &["shell", "pm", "enable", id],
        Action::Uninstall => &["shell", "pm", "uninstall", "-k", "--user", "0", id],
        Action::Restore => &["shell", "cmd", "package", "install-existing", id],
        Action::Stop => &["shell", "am", "force-stop", id],
    };
    let command = args[1..].join(" ");
    let result = if root {
        // With root, "pm disable" also works on many packages that refuse disable-user
        let command = command.replace("disable-user", "disable");
        adb::run(&["shell", &format!("su -c '{command}'")])
    } else {
        adb::run(args)
    }.unwrap_or_else(|e| e);
    let line = format!("{}{command}: {}", if root { "[root] " } else { "" }, result.trim());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(adb::dir().join("riwayat.txt")) {
        let _ = writeln!(f, "{line}");
    }
    line
}

struct App { root: bool, apps: Vec<Pkg>, query: String, filter: Filter, status: String, busy: bool,
    pending: Option<(Action, Vec<String>)>, tx: mpsc::Sender<Msg>, rx: mpsc::Receiver<Msg> }

impl App {
    fn work(&mut self, ctx: &egui::Context, job: Option<(Action, Vec<String>)>) {
        self.busy = true;
        self.status = "Memproses, tunggu sebentar...".into();
        let (tx, ctx, root) = (self.tx.clone(), ctx.clone(), self.root);
        thread::spawn(move || {
            let log: Vec<String> = job.map(|(a, ids)| {
                if root && !adb::run(&["shell", "su -c id"]).is_ok_and(|o| o.contains("uid=0")) {
                    return vec!["Akses root tidak tersedia. Pastikan HP sudah root dan izinkan Shell di aplikasi root.".into()];
                }
                ids.iter().map(|i| apply(a, i, root)).collect()
            }).unwrap_or_default();
            match load() {
                Ok(apps) => { let _ = tx.send(Msg::Apps(apps)); let _ = tx.send(Msg::Status(log.join("\n"))); }
                Err(e) => { let _ = tx.send(Msg::Status(format!("{}\n{e}", log.join("\n")))); }
            }
            ctx.request_repaint();
        });
    }
    fn selected(&self) -> Vec<String> { self.apps.iter().filter(|a| a.selected).map(|a| a.id.clone()).collect() }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Apps(list) => self.apps = list.into_iter().map(|r| Pkg {
                    icon: r.icon.map(|i| ctx.load_texture(&r.id, i, Default::default())),
                    id: r.id, name: r.name, system: r.system, installed: r.installed, enabled: r.enabled, selected: false }).collect(),
                Msg::Status(s) => { self.busy = false; self.status = if s.is_empty() { "Siap.".into() } else { s }; }
            }
        }
        let bar = egui::Frame::none().fill(SURFACE).inner_margin(16.0);
        egui::TopBottomPanel::top("top").frame(bar).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Android Debloater");
                if ui.add_enabled(!self.busy, egui::Button::new("Muat ulang")).clicked() { self.work(ctx, None); }
                ui.add_enabled(!self.busy, egui::Checkbox::new(&mut self.root, "Mode root"));
                if self.busy { ui.spinner(); }
            });
            ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Cari nama atau package").desired_width(f32::INFINITY).margin(10.0));
            ui.horizontal(|ui| for (f, t) in [(Filter::All, "Semua"), (Filter::User, "Pengguna"), (Filter::System, "Sistem"),
                (Filter::Disabled, "Nonaktif"), (Filter::Removed, "Dicopot")] { ui.selectable_value(&mut self.filter, f, t); });
        });
        egui::TopBottomPanel::bottom("bottom").frame(bar).show(ctx, |ui| {
            let n = self.apps.iter().filter(|a| a.selected).count();
            ui.horizontal(|ui| {
                ui.label(format!("{n} dipilih"));
                for (a, t) in [(Action::Disable, "Nonaktifkan"), (Action::Uninstall, "Copot"), (Action::Enable, "Aktifkan"),
                    (Action::Restore, "Pulihkan"), (Action::Stop, "Paksa berhenti")] {
                    if ui.add_enabled(n > 0 && !self.busy, egui::Button::new(t).fill(TONAL)).clicked() { self.pending = Some((a, self.selected())); }
                }
            });
            egui::ScrollArea::vertical().max_height(60.0).show(ui, |ui| ui.label(&self.status));
        });
        egui::CentralPanel::default().frame(bar).show(ctx, |ui| {
            let q = self.query.to_lowercase();
            let f = self.filter;
            let rows: Vec<usize> = (0..self.apps.len()).filter(|&i| {
                let a = &self.apps[i];
                (a.name.to_lowercase().contains(&q) || a.id.to_lowercase().contains(&q)) && match f {
                    Filter::All => true, Filter::User => !a.system, Filter::System => a.system,
                    Filter::Disabled => a.installed && !a.enabled, Filter::Removed => !a.installed }
            }).collect();
            egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 60.0, rows.len(), |ui, range| {
                for &i in &rows[range] {
                    let a = &mut self.apps[i];
                    egui::Frame::none().fill(if a.selected { TONAL } else { CARD }).rounding(16.0).inner_margin(10.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_height(40.0);
                        ui.horizontal(|ui| {
                            let critical = CRITICAL.contains(&a.id.as_str());
                            ui.add_enabled(!critical, egui::Checkbox::without_text(&mut a.selected));
                            match &a.icon {
                                Some(t) => { ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(40.0, 40.0))); }
                                None => { ui.add_sized([40.0, 40.0], egui::Label::new("📦")); }
                            }
                            ui.vertical(|ui| { ui.label(RichText::new(&a.name).strong()); ui.small(&a.id); });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if !critical {
                                    ui.add_enabled_ui(!self.busy, |ui| ui.menu_button("Menu", |ui| {
                                        for (act, text) in [(Action::Disable, "Disable"), (Action::Uninstall, "Uninstall"),
                                            (Action::Enable, "Re-enable"), (Action::Restore, "Install kembali")] {
                                            if ui.button(text).clicked() {
                                                self.pending = Some((act, vec![a.id.clone()]));
                                                ui.close_menu();
                                            }
                                        }
                                    }));
                                }
                                let (text, color) = rating(&a.id, a.system);
                                ui.label(RichText::new(text).color(color).strong());
                                ui.small(if !a.installed { "Dicopot" } else if !a.enabled { "Nonaktif" }
                                    else if a.system { "Sistem" } else { "Pengguna" });
                            });
                        });
                    });
                }
            });
        });
        if let Some((action, ids)) = self.pending.clone() {
            egui::Window::new("Konfirmasi").collapsible(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(format!("Tindakan: {}", match action { Action::Disable => "Disable", Action::Uninstall => "Uninstall",
                    Action::Enable => "Re-enable", Action::Restore => "Install kembali", Action::Stop => "Paksa berhenti" }));
                ui.label("Salah pilih app sistem bisa membuat HP bermasalah. Lanjutkan untuk:");
                egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| for id in &ids { ui.monospace(id); });
                ui.horizontal(|ui| {
                    if ui.button("Batal").clicked() { self.pending = None; }
                    if ui.add(egui::Button::new(RichText::new("Lanjutkan").color(Color32::WHITE)).fill(PRIMARY)).clicked() {
                        self.pending = None;
                        self.work(ctx, Some((action, ids.clone())));
                    }
                });
            });
        }
    }
}

fn main() -> eframe::Result {
    adb::setup();
    let options = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([820.0, 680.0]), ..Default::default() };
    eframe::run_native("Android Debloater", options, Box::new(|cc| {
        let mut v = egui::Visuals::light();
        v.panel_fill = SURFACE;
        v.window_fill = CARD;
        v.selection.bg_fill = TONAL;
        v.selection.stroke.color = PRIMARY;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] { w.rounding = 16.0.into(); }
        cc.egui_ctx.set_visuals(v);
        cc.egui_ctx.style_mut(|s| s.spacing.button_padding = egui::vec2(16.0, 8.0));
        let (tx, rx) = mpsc::channel();
        let mut app = App { root: false, apps: vec![], query: String::new(), filter: Filter::All, status: String::new(), busy: false, pending: None, tx, rx };
        app.work(&cc.egui_ctx, None);
        Ok(Box::new(app))
    }))
}
