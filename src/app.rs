//! The window. All Windows work runs on a background thread so the UI never freezes;
//! the UI only reads a cached snapshot (`View`).

use crate::diag::{self, Diag, Finding, Level};
use crate::engine::Engine;
use crate::model::*;
use crate::programs::{self, Program};
use crate::startup::{self, StartupEntry};
use eframe::egui::{self, Color32, RichText};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct View {
    busy: Option<String>,
    ready: bool,
    states: HashMap<&'static str, FeatureState>,
    startup: Vec<StartupEntry>,
    programs: Vec<Program>,
    diag: Option<Result<Diag, String>>,
    log: Vec<(bool, String)>,
    has_backup: bool,
    admin: bool,
    restart_needed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Overview,
    Cat(Category),
    Startup,
    Programs,
    Never,
}

struct Confirm {
    title: String,
    text: String,
    job: Job,
}

#[derive(Clone)]
enum Job {
    Feature { id: &'static str, enable: bool },
    ApplySafe,
    RestoreAll,
    RestorePoint,
    Startup { entry: StartupEntry, enable: bool },
    Uninstall { name: String, command: String },
    Open(&'static str),
    Rescan,
}

pub struct App {
    engine: Arc<Mutex<Engine>>,
    view: Arc<Mutex<View>>,
    tweaks: Vec<Tweak>,
    page: Page,
    confirm: Option<Confirm>,
}

// Palette
const GREEN: Color32 = Color32::from_rgb(74, 201, 123);
const AMBER: Color32 = Color32::from_rgb(240, 180, 60);
const RED: Color32 = Color32::from_rgb(235, 100, 90);
const BLUE: Color32 = Color32::from_rgb(110, 165, 255);
const MUTED: Color32 = Color32::from_rgb(150, 156, 168);

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, engine: Engine) -> Self {
        let mut style = (*cc.egui_ctx.global_style()).clone();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        for (ts, size) in [
            (egui::TextStyle::Body, 15.0),
            (egui::TextStyle::Button, 15.0),
            (egui::TextStyle::Heading, 22.0),
            (egui::TextStyle::Small, 12.5),
        ] {
            if let Some(f) = style.text_styles.get_mut(&ts) {
                f.size = size;
            }
        }
        cc.egui_ctx.set_global_style(style);
        cc.egui_ctx.set_theme(egui::Theme::Dark);

        let tweaks = engine.tweaks.clone();
        let app = App {
            engine: Arc::new(Mutex::new(engine)),
            view: Arc::new(Mutex::new(View::default())),
            tweaks,
            page: Page::Overview,
            confirm: None,
        };
        // Development aid: open a given page when previewing on Linux.
        #[cfg(not(windows))]
        let app = {
            let mut app = app;
            if let Ok(p) = std::env::var("CBK_PREVIEW_PAGE") {
                app.page = match p.as_str() {
                    "startup" => Page::Startup,
                    "programs" => Page::Programs,
                    "never" => Page::Never,
                    "overview" => Page::Overview,
                    other => Category::ALL.iter().copied().find(|c| format!("{c:?}").eq_ignore_ascii_case(other)).map(Page::Cat).unwrap_or(Page::Overview),
                };
            }
            app
        };
        app.run(&cc.egui_ctx, Job::Rescan);
        app
    }

    /// Run a job on a worker thread, then refresh the cached view.
    fn run(&self, ctx: &egui::Context, job: Job) {
        {
            let mut v = self.view.lock().unwrap();
            if v.busy.is_some() {
                return;
            }
            v.busy = Some(match &job {
                Job::Rescan => "Checking your PC…".into(),
                Job::ApplySafe => "Turning off safe extras…".into(),
                Job::RestoreAll => "Putting everything back…".into(),
                Job::RestorePoint => "Creating a restore point (can take a minute)…".into(),
                Job::Feature { .. } | Job::Startup { .. } => "Applying…".into(),
                Job::Uninstall { name, .. } => format!("Starting the {name} uninstaller…"),
                Job::Open(_) => "Opening…".into(),
            });
        }
        let engine = self.engine.clone();
        let view = self.view.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut e = engine.lock().unwrap();
            let mut msgs: Vec<(bool, String)> = Vec::new();
            let mut restart = false;
            let mut full = false;
            match job {
                Job::Rescan => {
                    full = true;
                }
                Job::Feature { id, enable } => {
                    if let Some(t) = e.tweak(id) {
                        restart = t.effect != Effect::Immediate;
                    }
                    msgs.push(match e.set_feature(id, enable) {
                        Ok(m) => (true, m),
                        Err(m) => (false, m),
                    });
                }
                Job::ApplySafe => {
                    let (n, errs) = e.apply_safe();
                    restart = n > 0;
                    msgs.push((true, format!("Turned off {n} safe extras. Restart the laptop to finish.")));
                    msgs.extend(errs.into_iter().map(|m| (false, m)));
                }
                Job::RestoreAll => {
                    let (n, errs) = e.restore_all();
                    restart = n > 0;
                    msgs.push((true, format!("Put back {n} features to how Windows had them. Restart to finish.")));
                    msgs.extend(errs.into_iter().map(|m| (false, m)));
                }
                Job::RestorePoint => msgs.push(match e.backend.create_restore_point() {
                    Ok(m) => (true, m),
                    Err(m) => (false, format!("Restore point failed: {m}")),
                }),
                Job::Startup { entry, enable } => {
                    msgs.push(match startup::set_enabled(e.backend.as_mut(), &entry, enable) {
                        Ok(()) => (true, format!("{} will {}start with Windows", entry.name, if enable { "" } else { "no longer " })),
                        Err(m) => (false, m),
                    });
                }
                Job::Uninstall { name, command } => msgs.push(match e.backend.run_uninstaller(&command) {
                    Ok(()) => (true, format!("{name}: follow the uninstaller window, then press Rescan.")),
                    Err(m) => (false, m),
                }),
                Job::Open(uri) => {
                    if let Err(m) = e.backend.open_uri(uri) {
                        msgs.push((false, m));
                    }
                }
            }
            // Refresh the snapshot.
            if full {
                e.refresh_appx();
            }
            let states: HashMap<&'static str, FeatureState> = e.tweaks.iter().map(|t| (t.id, e.state(t))).collect();
            let startup_list = startup::scan(e.backend.as_ref());
            let programs_list = programs::scan(e.backend.as_ref());
            let diag = if full { Some(e.backend.diagnostics_json().and_then(|j| diag::parse(&j))) } else { None };
            let admin = e.backend.is_admin();
            let has_backup = e.has_backup();
            drop(e);

            let mut v = view.lock().unwrap();
            v.states = states;
            v.startup = startup_list;
            v.programs = programs_list;
            if diag.is_some() {
                v.diag = diag;
            }
            v.admin = admin;
            v.has_backup = has_backup;
            v.restart_needed |= restart;
            v.ready = true;
            v.log.extend(msgs);
            let len = v.log.len();
            if len > 50 {
                v.log.drain(0..len - 50);
            }
            v.busy = None;
            ctx.request_repaint();
        });
    }

    fn ask(&mut self, title: impl Into<String>, text: impl Into<String>, job: Job) {
        self.confirm = Some(Confirm { title: title.into(), text: text.into(), job });
    }
}

/// An iOS-style switch. `on` = the Windows feature is running.
fn switch(ui: &mut egui::Ui, on: bool, enabled: bool) -> egui::Response {
    let size = egui::vec2(46.0, 24.0);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(resp.id, on);
        let off_col = Color32::from_rgb(70, 74, 84);
        let mut bg = egui::lerp(egui::Rgba::from(off_col)..=egui::Rgba::from(GREEN), t).into();
        if !enabled {
            bg = Color32::from_rgb(50, 52, 58);
        }
        let r = rect.height() / 2.0;
        ui.painter().rect_filled(rect, r, bg);
        if resp.hovered() && enabled {
            ui.painter().rect_stroke(rect, r, egui::Stroke::new(1.5, Color32::WHITE.gamma_multiply(0.5)), egui::StrokeKind::Outside);
        }
        let x = egui::lerp((rect.left() + r)..=(rect.right() - r), t);
        ui.painter().circle_filled(egui::pos2(x, rect.center().y), r - 3.0, Color32::WHITE);
    }
    resp.on_hover_cursor(if enabled { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default })
}

fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.18))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(color));
        });
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(Color32::from_rgb(36, 39, 46))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let busy = self.view.lock().unwrap().busy.clone();
        let mut job: Option<Job> = None;

        // ---------------------------------------------------------- top bar
        egui::Panel::top("top").frame(egui::Frame::new().fill(Color32::from_rgb(24, 26, 31)).inner_margin(egui::Margin::symmetric(16, 12))).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("CBK Low End Optimizer").heading().strong());
                ui.label(RichText::new("  A switch for every Windows 11 extra your laptop can live without. Every switch can be flipped back.").color(MUTED));
            });
            ui.add_space(4.0);
            {
                {
                    ui.add_enabled_ui(busy.is_none(), |ui| ui.horizontal(|ui| {
                        if ui.button("Create restore point").clicked() {
                            job = Some(Job::RestorePoint);
                        }
                        let has_backup = self.view.lock().unwrap().has_backup;
                        if ui.add_enabled(has_backup, egui::Button::new("Undo everything")).on_hover_text("Restore every value this app changed").clicked() {
                            self.ask("Undo everything?", "Every Windows setting this app changed goes back to the value it had before. Removed Store apps are not reinstalled automatically.", Job::RestoreAll);
                        }
                        if ui.add(egui::Button::new(RichText::new("Turn off all safe extras").strong().color(Color32::BLACK)).fill(GREEN)).on_hover_text("Turns off every switch marked SAFE (not trade-offs, not apps)").clicked() {
                            self.ask(
                                "Turn off all safe extras?",
                                "This turns off every switch marked SAFE: Widgets, Copilot button, Recall, Edge background running, Bing in Start, ads & tips, optional diagnostics, update sharing, transparency, animations and game recording.\n\nTrade-offs, Cool mode and app removal are left for you to choose. Tip: create a restore point first.",
                                Job::ApplySafe,
                            );
                        }
                        if ui.button("Rescan").clicked() {
                            job = Some(Job::Rescan);
                        }
                    }));
                }
            }
        });

        // ---------------------------------------------------------- status bar
        egui::Panel::bottom("status").frame(egui::Frame::new().fill(Color32::from_rgb(24, 26, 31)).inner_margin(egui::Margin::symmetric(16, 8))).show(ui, |ui| {
            let v = self.view.lock().unwrap();
            ui.horizontal(|ui| {
                if let Some(b) = &v.busy {
                    ui.spinner();
                    ui.label(b);
                } else if let Some((ok, m)) = v.log.last() {
                    ui.label(RichText::new(m).color(if *ok { GREEN } else { RED }));
                } else {
                    ui.label(RichText::new("Ready").color(MUTED));
                }
                if v.restart_needed {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        badge(ui, "Restart the laptop to apply all changes", AMBER);
                    });
                }
            });
        });

        // ---------------------------------------------------------- navigation
        egui::Panel::left("nav").resizable(false).exact_size(220.0).frame(egui::Frame::new().fill(Color32::from_rgb(28, 30, 36)).inner_margin(egui::Margin::same(10))).show(ui, |ui| {
            let v = self.view.lock().unwrap();
            let mut nav = |ui: &mut egui::Ui, page: Page, label: &str, count: String| {
                let sel = self.page == page;
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 32.0), egui::Sense::click());
                let bg = if sel { Color32::from_rgb(52, 84, 130) } else if resp.hovered() { Color32::from_rgb(40, 43, 51) } else { Color32::TRANSPARENT };
                ui.painter().rect_filled(rect, 6.0, bg);
                let font = egui::TextStyle::Body.resolve(ui.style());
                let col = if sel { Color32::WHITE } else { Color32::from_rgb(210, 214, 222) };
                ui.painter().text(rect.left_center() + egui::vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, label, font.clone(), col);
                ui.painter().text(rect.right_center() - egui::vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, count, font, MUTED);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.page = page;
                }
            };
            nav(ui, Page::Overview, "Health check", String::new());
            ui.separator();
            for c in Category::ALL {
                let items: Vec<&Tweak> = self.tweaks.iter().filter(|t| t.category == c && v.states.get(t.id).is_some_and(|s| *s != FeatureState::NotPresent)).collect();
                if v.ready && items.is_empty() {
                    continue;
                }
                let off = items.iter().filter(|t| v.states.get(t.id) == Some(&FeatureState::Off)).count();
                nav(ui, Page::Cat(c), c.title(), format!("{}/{}", off, items.len()));
            }
            ui.separator();
            nav(ui, Page::Startup, "Startup apps", format!("{} on", v.startup.iter().filter(|e| e.enabled).count()));
            nav(ui, Page::Programs, "Bloat programs", format!("{}", v.programs.len()));
            nav(ui, Page::Never, "Never touched", String::new());
            ui.add_space(8.0);
            ui.label(RichText::new("2/7 = 2 of 7 features turned off").small().color(MUTED));
        });

        // ---------------------------------------------------------- content
        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::from_rgb(30, 32, 38)).inner_margin(egui::Margin::same(18))).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(860.0);
                let v = self.view.lock().unwrap();
                if !v.ready {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Checking your PC…");
                    });
                    return;
                }
                if !v.admin {
                    card(ui, |ui| {
                        ui.label(RichText::new("Not running as administrator").color(AMBER).strong());
                        ui.label("Most switches need admin rights. Close the app, right-click it and choose 'Run as administrator'.");
                    });
                    ui.add_space(6.0);
                }
                let enabled = busy.is_none();
                match self.page {
                    Page::Overview => page_overview(ui, &v, &mut job),
                    Page::Cat(c) => {
                        ui.label(RichText::new(c.title()).heading().strong());
                        ui.label(RichText::new(c.blurb()).color(MUTED));
                        ui.add_space(6.0);
                        let tweaks: Vec<Tweak> = self.tweaks.iter().filter(|t| t.category == c).cloned().collect();
                        let states = v.states.clone();
                        drop(v);
                        for t in tweaks {
                            let st = states.get(t.id).copied().unwrap_or(FeatureState::NotPresent);
                            if st == FeatureState::NotPresent {
                                continue;
                            }
                            if let Some((enable, needs_confirm)) = tweak_card(ui, &t, st, enabled) {
                                let j = Job::Feature { id: t.id, enable };
                                if needs_confirm {
                                    let text = if t.category == Category::StoreApps {
                                        format!("{}\n\nThe app is removed for all users. To get it back, reinstall it from the Microsoft Store.", t.description)
                                    } else {
                                        format!("{}\n\nYou can switch it back on at any time.", t.description)
                                    };
                                    self.ask(format!("Turn off {}?", t.name), text, j);
                                } else {
                                    job = Some(j);
                                }
                            }
                        }
                    }
                    Page::Startup => {
                        ui.label(RichText::new("Startup apps").heading().strong());
                        ui.label(RichText::new("Programs that start when you sign in. Turning one off doesn't uninstall it; it just waits until you open it. Same as Task Manager's Startup tab.").color(MUTED));
                        ui.add_space(6.0);
                        if v.startup.is_empty() {
                            ui.label("No startup apps found.");
                        }
                        for e in v.startup.clone() {
                            card(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_max_width(ui.available_width() - 70.0);
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(&e.name).strong());
                                            if e.keep {
                                                badge(ui, "KEEP", BLUE);
                                            }
                                        });
                                        if let Some(h) = e.hint {
                                            ui.label(RichText::new(h).color(if e.keep { BLUE } else { MUTED }));
                                        }
                                        ui.label(RichText::new(&e.command).small().monospace().color(MUTED));
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if switch(ui, e.enabled, enabled).clicked() {
                                            job = Some(Job::Startup { entry: e.clone(), enable: !e.enabled });
                                        }
                                    });
                                });
                            });
                        }
                    }
                    Page::Programs => {
                        ui.label(RichText::new("Bloat programs").heading().strong());
                        ui.label(RichText::new("Preinstalled extras and antivirus trials found on this PC. They can only be removed with their own uninstaller, which opens in its own window. AcerSense / TravelMate Sense, audio and touchpad drivers are never listed here.").color(MUTED));
                        ui.add_space(6.0);
                        if v.programs.is_empty() {
                            card(ui, |ui| ui.label(RichText::new("No known bloat programs found.").color(GREEN)));
                        }
                        for p in v.programs.clone() {
                            card(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_max_width(ui.available_width() - 120.0);
                                        ui.label(RichText::new(&p.name).strong());
                                        ui.label(RichText::new(p.why).color(MUTED));
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add_enabled(enabled, egui::Button::new("Uninstall…")).clicked() {
                                            job = Some(Job::Uninstall { name: p.name.clone(), command: p.uninstall.clone() });
                                        }
                                    });
                                });
                            });
                        }
                    }
                    Page::Never => {
                        ui.label(RichText::new("Never touched").heading().strong());
                        ui.label(RichText::new("Windows needs these to stay secure and updatable, so this app has no switch for them, on purpose.").color(MUTED));
                        ui.add_space(6.0);
                        for (what, why) in crate::catalog::NEVER_TOUCHED {
                            card(ui, |ui| {
                                ui.label(RichText::new(what.to_string()).strong());
                                ui.label(RichText::new(*why).color(MUTED));
                            });
                        }
                    }
                }
            });
        });

        // ---------------------------------------------------------- confirm dialog
        if let Some(c) = &self.confirm {
            let mut close = false;
            let mut go = false;
            egui::Modal::new(egui::Id::unique("confirm")).show(&ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(RichText::new(&c.title).heading().strong());
                ui.add_space(4.0);
                ui.label(&c.text);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Yes, do it").strong().color(Color32::BLACK)).fill(GREEN)).clicked() {
                        go = true;
                    }
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
            if go {
                job = Some(c.job.clone());
                self.confirm = None;
            } else if close {
                self.confirm = None;
            }
        }

        if let Some(j) = job {
            if let Job::Open(uri) = j {
                // Opening Settings is instant; keep it off the busy flag.
                let _ = self.engine.lock().map(|mut e| e.backend.open_uri(uri));
            } else {
                self.run(&ctx, j);
            }
        }
        if busy.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

/// Returns Some((enable, needs_confirm)) when the switch was clicked.
fn tweak_card(ui: &mut egui::Ui, t: &Tweak, st: FeatureState, enabled: bool) -> Option<(bool, bool)> {
    let mut clicked = None;
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width() - 120.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(t.name).strong().size(16.0));
                    match t.tier {
                        Tier::Safe => badge(ui, "SAFE", GREEN),
                        Tier::TradeOff => badge(ui, "TRADE-OFF", AMBER),
                    }
                    if t.community {
                        badge(ui, "community-tested", MUTED);
                    }
                    if t.effect != Effect::Immediate {
                        badge(ui, t.effect.label(), BLUE);
                    }
                });
                ui.label(RichText::new(t.description).color(MUTED));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let on = st != FeatureState::Off;
                let label = match st {
                    FeatureState::On => RichText::new("On").color(MUTED),
                    FeatureState::Off => RichText::new("Off").color(GREEN),
                    FeatureState::Mixed => RichText::new("Partly off").color(AMBER),
                    FeatureState::NotPresent => RichText::new("—"),
                };
                if switch(ui, on, enabled).clicked() {
                    // Mixed counts as on: clicking turns it fully off.
                    let enable = !on;
                    let needs_confirm = !enable && (t.tier == Tier::TradeOff || t.category == Category::StoreApps);
                    clicked = Some((enable, needs_confirm));
                }
                ui.label(label);
            });
        });
    });
    clicked
}

fn page_overview(ui: &mut egui::Ui, v: &View, job: &mut Option<Job>) {
    ui.label(RichText::new("Health check").heading().strong());
    ui.label(RichText::new("The biggest wins on a low-end laptop come first: an up-to-date Windows and a second RAM stick beat any switch.").color(MUTED));
    ui.add_space(6.0);
    match &v.diag {
        None => {
            ui.spinner();
        }
        Some(Err(e)) => {
            card(ui, |ui| ui.label(RichText::new(e).color(RED)));
        }
        Some(Ok(d)) => {
            let findings: Vec<Finding> = diag::findings(d);
            for f in findings {
                card(ui, |ui| {
                    let (tag, col) = match f.level {
                        Level::Good => ("GOOD", GREEN),
                        Level::Tip => ("TIP", BLUE),
                        Level::Warn => ("FIX THIS", AMBER),
                    };
                    ui.horizontal_wrapped(|ui| {
                        badge(ui, tag, col);
                        ui.label(RichText::new(&f.title).strong().color(col));
                    });
                    ui.label(RichText::new(&f.detail).color(MUTED));
                    if let Some((label, uri)) = f.action {
                        if ui.button(label).clicked() {
                            *job = Some(Job::Open(uri));
                        }
                    }
                });
            }
        }
    }
    ui.add_space(8.0);
    ui.label(RichText::new("Where to start").strong());
    card(ui, |ui| {
        ui.label("1. Create a restore point (top right).");
        ui.label("2. Press 'Turn off all safe extras'.");
        ui.label("3. Preinstalled apps: remove the Copilot app and anything you don't use.");
        ui.label("4. Startup apps: turn off what you don't need at sign-in.");
        ui.label("5. Running hot? Cool mode: turn off turbo boost (on battery first).");
        ui.label("6. Restart the laptop.");
    });
}
