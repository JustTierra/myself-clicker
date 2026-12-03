use crate::config::{self, Config, Mode, Pattern};
use crate::engine::Shared;
use crate::input::key_name;
use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Rounding, Sense, Stroke, TextureHandle, Vec2};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const LOGO: &[u8] = include_bytes!("../assets/logo.rgba");
const ACCENT: Color32 = Color32::from_rgb(143, 84, 255);
const BACKGROUND: Color32 = Color32::from_rgb(22, 22, 24);
const CARD: Color32 = Color32::from_rgb(31, 31, 34);
const FIELD: Color32 = Color32::from_rgb(44, 44, 48);
const FIELD_HOVER: Color32 = Color32::from_rgb(57, 57, 62);
const DARKEST: Color32 = Color32::from_rgb(17, 17, 19);
const TEXT: Color32 = Color32::from_rgb(232, 232, 236);
const DIM: Color32 = Color32::from_rgb(156, 156, 163);
const FAINT: Color32 = Color32::from_rgb(110, 110, 118);
const GOOD: Color32 = Color32::from_rgb(110, 220, 150);
const BAD: Color32 = Color32::from_rgb(245, 90, 105);

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Clicker,
    Settings,
    Configs,
}

pub struct App {
    shared: Arc<Shared>,
    config: Config,
    saved: Config,
    changed: Option<Instant>,
    tab: Tab,
    logo: TextureHandle,
    name: String,
    configs: Vec<String>,
    message: Option<(String, Instant)>,
    cps_text: Option<String>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shared: Arc<Shared>) -> App {
        style(&cc.egui_ctx);
        let logo = cc.egui_ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([264, 64], LOGO), egui::TextureOptions::LINEAR);
        let config = shared.config.read().map(|c| c.clone()).unwrap_or_default();
        App {
            shared,
            saved: config.clone(),
            config,
            changed: None,
            tab: Tab::Clicker,
            logo,
            name: String::new(),
            configs: config::list(),
            message: None,
            cps_text: None,
        }
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), Instant::now()));
    }

    fn apply(&mut self) {
        self.config.clamp();
        if self.config != self.saved {
            if self.config.mode != self.saved.mode {
                self.shared.mode_changed(self.config.mode);
            }
            if let Ok(mut shared) = self.shared.config.write() {
                *shared = self.config.clone();
            }
            self.saved = self.config.clone();
            self.changed = Some(Instant::now());
        }
        if let Some(when) = self.changed {
            if when.elapsed() > Duration::from_millis(400) {
                config::save_current(&self.config);
                self.changed = None;
            }
        }
    }
}

fn style(ctx: &egui::Context) {
    ctx.style_mut(|style| {
        let visuals = &mut style.visuals;
        *visuals = egui::Visuals::dark();
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = BACKGROUND;
        visuals.extreme_bg_color = DARKEST;
        visuals.faint_bg_color = CARD;
        visuals.override_text_color = Some(TEXT);
        visuals.selection.bg_fill = ACCENT;
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.hyperlink_color = ACCENT;
        visuals.slider_trailing_fill = true;
        let rounding = Rounding::same(6.0);
        for (widget, fill) in [
            (&mut visuals.widgets.noninteractive, CARD),
            (&mut visuals.widgets.inactive, FIELD),
            (&mut visuals.widgets.hovered, FIELD_HOVER),
            (&mut visuals.widgets.active, ACCENT),
            (&mut visuals.widgets.open, FIELD_HOVER),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.rounding = rounding;
            widget.bg_stroke = Stroke::NONE;
        }
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, DIM);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        style.spacing.item_spacing = Vec2::new(8.0, 8.0);
        style.spacing.button_padding = Vec2::new(12.0, 6.0);
        style.spacing.slider_width = 230.0;
        style.spacing.interact_size.y = 24.0;
    });
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(channel(a.r(), b.r()), channel(a.g(), b.g()), channel(a.b(), b.b()))
}

fn switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let size = Vec2::new(38.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool(response.id, *on);
        let off = if response.hovered() { FIELD_HOVER } else { FIELD };
        let radius = rect.height() * 0.5;
        ui.painter().rect_filled(rect, radius, mix(off, ACCENT, t));
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        ui.painter().circle_filled(egui::pos2(x, rect.center().y), radius - 4.0, Color32::from_rgb(245, 243, 250));
    }
    response
}

fn card(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(CARD)
        .rounding(10.0)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 40, 44)))
        .inner_margin(Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title.to_uppercase()).size(11.0).color(FAINT).strong());
            ui.add_space(2.0);
            add(ui);
        });
    ui.add_space(6.0);
}

fn row(ui: &mut egui::Ui, label: &str, hint: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(label).size(14.0).color(TEXT));
            if !hint.is_empty() {
                ui.label(RichText::new(hint).size(11.5).color(FAINT));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), add);
    });
}

fn toggle_row(ui: &mut egui::Ui, label: &str, hint: &str, value: &mut bool) {
    row(ui, label, hint, |ui| {
        switch(ui, value);
    });
}

fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (option, label) in options.iter().rev() {
            let selected = *value == *option;
            let text = RichText::new(*label).size(13.0).color(if selected { Color32::WHITE } else { DIM });
            let button = egui::Button::new(text).fill(if selected { ACCENT } else { FIELD }).min_size(Vec2::new(74.0, 26.0));
            if ui.add(button).clicked() {
                *value = *option;
            }
        }
    });
}

fn cps_field(ui: &mut egui::Ui, value: &mut f32, editing: &mut Option<String>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let plus = egui::Button::new(RichText::new("+").size(16.0).strong().color(TEXT)).fill(FIELD).min_size(Vec2::new(30.0, 28.0));
        if ui.add(plus).clicked() {
            *value = (*value + 0.5).min(30.0);
            *editing = None;
        }
        if let Some(text) = editing.as_mut() {
            let box_frame = egui::Frame::none().fill(DARKEST).stroke(Stroke::new(1.0_f32, ACCENT)).rounding(6.0).inner_margin(Margin::symmetric(4.0, 4.0));
            let response = box_frame
                .show(ui, |ui| {
                    ui.set_min_size(Vec2::new(54.0, 18.0));
                    ui.set_max_width(54.0);
                    ui.add(
                        egui::TextEdit::singleline(text)
                            .frame(false)
                            .horizontal_align(Align::Center)
                            .char_limit(5)
                            .font(egui::FontId::proportional(15.0))
                            .text_color(Color32::WHITE)
                            .desired_width(54.0)
                            .margin(Margin::ZERO),
                    )
                })
                .inner;
            if !response.has_focus() && !response.lost_focus() {
                response.request_focus();
            }
            let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
            if response.lost_focus() || cancel {
                if !cancel {
                    if let Ok(typed) = text.trim().replace(',', ".").parse::<f32>() {
                        *value = typed.clamp(1.0, 30.0);
                    }
                }
                *editing = None;
            }
        } else {
            let label = RichText::new(format!("{:.1}", value)).size(15.0).strong().color(Color32::WHITE);
            let field = egui::Button::new(label).fill(DARKEST).stroke(Stroke::new(1.0_f32, FIELD_HOVER)).min_size(Vec2::new(64.0, 28.0));
            if ui.add(field).on_hover_text("Click to type an exact value").clicked() {
                *editing = Some(format!("{:.1}", value));
            }
        }
        let minus = egui::Button::new(RichText::new("-").size(16.0).strong().color(TEXT)).fill(FIELD).min_size(Vec2::new(30.0, 28.0));
        if ui.add(minus).clicked() {
            *value = (*value - 0.5).max(1.0);
            *editing = None;
        }
    });
}

fn hotbar(ui: &mut egui::Ui, slots: &mut u16, current: usize, enabled: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for slot in 0..9 {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
            let marked = (*slots >> slot) & 1 == 1;
            if enabled && response.clicked() {
                *slots ^= 1 << slot;
            }
            let painter = ui.painter();
            let fill = if marked { if enabled { ACCENT } else { mix(FIELD, ACCENT, 0.4) } } else if response.hovered() && enabled { FIELD_HOVER } else { FIELD };
            painter.rect_filled(rect, 6.0, fill);
            if slot == current {
                painter.rect_stroke(rect.shrink(1.0), 6.0, Stroke::new(2.0_f32, Color32::WHITE));
            }
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, (slot + 1).to_string(), egui::FontId::proportional(15.0), if marked { Color32::WHITE } else { DIM });
        }
    });
}

impl App {
    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.add(egui::Image::new(egui::load::SizedTexture::new(self.logo.id(), Vec2::new(132.0, 32.0))));
            ui.label(RichText::new("clicker").size(15.0).color(FAINT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut active = self.shared.status.active.load(Ordering::Relaxed);
                if switch(ui, &mut active).changed() {
                    self.shared.status.active.store(active, Ordering::Relaxed);
                }
                let label = if active { "ON" } else { "OFF" };
                ui.label(RichText::new(label).strong().size(13.0).color(if active { ACCENT } else { FAINT }));
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            for (tab, label) in [(Tab::Clicker, "Clicker"), (Tab::Settings, "Settings"), (Tab::Configs, "Configs")] {
                let selected = self.tab == tab;
                let text = RichText::new(label).size(14.0).strong().color(if selected { Color32::WHITE } else { DIM });
                let response = ui.add(egui::Button::new(text).fill(Color32::TRANSPARENT).min_size(Vec2::new(0.0, 28.0)));
                if selected {
                    let rect = response.rect;
                    ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(rect.left() + 10.0, rect.bottom() - 2.0), Vec2::new(rect.width() - 20.0, 2.0)), 1.0, ACCENT);
                }
                if response.clicked() {
                    self.tab = tab;
                    if tab == Tab::Configs {
                        self.configs = config::list();
                    }
                }
            }
        });
        ui.add_space(4.0);
    }

    fn warnings(&mut self, ui: &mut egui::Ui) {
        let status = &self.shared.status;
        let mut problems = Vec::new();
        if status.denied.load(Ordering::Relaxed) {
            problems.push("Can't read your mouse. Run  sudo usermod -aG input $USER  then log out and back in.".to_string());
        }
        if let Some(error) = status.uinput_error.lock().ok().and_then(|e| e.clone()) {
            problems.push(format!("Can't create the virtual mouse ({error}). Make sure /dev/uinput is writable for your user."));
        }
        if !self.shared.detection() {
            problems.push("Can't see which window is focused (needs KDE Plasma or an XWayland game). Game and menu detection is off.".to_string());
        }
        for problem in problems {
            egui::Frame::none()
                .fill(Color32::from_rgb(52, 24, 32))
                .rounding(8.0)
                .inner_margin(Margin::same(10.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(problem).size(12.5).color(Color32::from_rgb(255, 190, 198)));
                });
            ui.add_space(6.0);
        }
    }

    fn clicker_tab(&mut self, ui: &mut egui::Ui) {
        let config = &mut self.config;
        let editing = &mut self.cps_text;
        card(ui, "Autoclicker", |ui| {
            toggle_row(ui, "Enabled", "Clicks while you hold left click", &mut config.left_enabled);
            ui.add_enabled_ui(config.left_enabled, |ui| {
                row(ui, "CPS", "Average clicks per second", |ui| cps_field(ui, &mut config.left_cps, editing));
                row(ui, "Pattern", "Butterfly adds quick double taps", |ui| {
                    segmented(ui, &mut config.pattern, &[(Pattern::Normal, "Normal"), (Pattern::Butterfly, "Butterfly")]);
                });
                toggle_row(ui, "Randomize", "Natural drift and jitter in speed", &mut config.randomize);
                toggle_row(ui, "Exhaust", "Occasional slower clicks, more when turning", &mut config.exhaust);
            });
        });
    }

    fn settings_tab(&mut self, ui: &mut egui::Ui) {
        let capturing = self.shared.status.capture.load(Ordering::SeqCst);
        let captured = self.shared.status.captured.swap(-1, Ordering::SeqCst);
        if captured >= 0 {
            self.config.bind = captured as u16;
        }
        let shared = self.shared.clone();
        let config = &mut self.config;
        card(ui, "Activation", |ui| {
            row(ui, "Keybind", "Esc while picking clears it", |ui| {
                let label = if capturing { "Press a key...".to_string() } else { key_name(config.bind) };
                let button = egui::Button::new(RichText::new(label).size(13.0).color(if capturing { Color32::WHITE } else { TEXT }))
                    .fill(if capturing { ACCENT } else { FIELD })
                    .min_size(Vec2::new(120.0, 26.0));
                if ui.add(button).clicked() {
                    shared.status.capture.store(!capturing, Ordering::SeqCst);
                }
            });
            row(ui, "Mode", "How the keybind turns the clicker on", |ui| {
                segmented(ui, &mut config.mode, &[(Mode::Toggle, "Toggle"), (Mode::Hold, "Hold"), (Mode::Always, "Always")]);
            });
        });
        let slot = shared.status.slot.load(Ordering::Relaxed);
        card(ui, "Weapon", |ui| {
            toggle_row(ui, "Only with a weapon", "Clicks only when a marked hotbar slot is selected", &mut config.weapon_only);
            ui.add_space(2.0);
            ui.label(RichText::new("Click the slots where you keep weapons. The white outline is your current slot.").size(11.5).color(FAINT));
            hotbar(ui, &mut config.weapon_slots, slot, config.weapon_only);
        });
        card(ui, "Inventory", |ui| {
            toggle_row(ui, "Shift-click items", "Hold shift + left click in a menu to move items fast", &mut config.inventory);
            ui.add_enabled_ui(config.inventory, |ui| {
                toggle_row(ui, "Randomize", "Human-like pauses between items", &mut config.inventory_randomize);
            });
        });
        card(ui, "Interface", |ui| {
            toggle_row(ui, "Status bar", "Show game, CPS and click count at the bottom", &mut config.show_status);
        });
    }

    fn configs_tab(&mut self, ui: &mut egui::Ui) {
        let mut action: Option<(bool, String)> = None;
        let mut save = false;
        card(ui, "Save current setup", |ui| {
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut self.name).hint_text("Config name").desired_width(ui.available_width() - 90.0);
                let response = ui.add(edit);
                let pressed = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.add(egui::Button::new(RichText::new("Save").strong().color(Color32::WHITE)).fill(ACCENT).min_size(Vec2::new(80.0, 26.0))).clicked() || pressed {
                    save = true;
                }
            });
        });
        let configs = self.configs.clone();
        card(ui, "Saved configs", |ui| {
            if configs.is_empty() {
                ui.label(RichText::new("No saved configs yet").color(FAINT));
            }
            for name in &configs {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).size(14.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(egui::Button::new(RichText::new("Delete").color(BAD)).fill(FIELD)).clicked() {
                            action = Some((false, name.clone()));
                        }
                        if ui.add(egui::Button::new(RichText::new("Load").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                            action = Some((true, name.clone()));
                        }
                    });
                });
            }
            ui.add_space(4.0);
            if ui.add(egui::Button::new(RichText::new("Open config folder").color(DIM)).fill(FIELD)).clicked() {
                let directory = config::directory();
                let _ = std::fs::create_dir_all(&directory);
                let _ = std::process::Command::new("xdg-open").arg(directory).spawn();
            }
        });
        if save {
            let name = config::clean_name(&self.name);
            if config::save(&name, &self.config) {
                self.notify(format!("Saved \"{name}\""));
                self.name.clear();
                self.configs = config::list();
            } else {
                self.notify("Type a name first");
            }
        }
        match action {
            Some((true, name)) => {
                if let Some(loaded) = config::load(&name) {
                    self.config = loaded;
                    self.notify(format!("Loaded \"{name}\""));
                }
            }
            Some((false, name)) => {
                config::delete(&name);
                self.configs = config::list();
                self.notify(format!("Deleted \"{name}\""));
            }
            None => {}
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let status = &self.shared.status;
        let game = self.shared.game_name();
        let focused = self.shared.game_focused();
        let in_game = self.shared.in_game_now();
        let clicking = status.clicking[0].load(Ordering::Relaxed);
        let cps = status.cps[0].load(Ordering::Relaxed);
        ui.horizontal(|ui| {
            let (color, text) = if clicking {
                (ACCENT, format!("Clicking  {cps} CPS"))
            } else if !game.is_empty() && focused {
                (GOOD, if in_game { format!("{game} - in game") } else { format!("{game} - in a menu") })
            } else {
                (FAINT, "Waiting for Minecraft".to_string())
            };
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.0, color);
            ui.label(RichText::new(text).size(12.5).color(DIM));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{} clicks", status.clicks.load(Ordering::Relaxed))).size(12.5).color(FAINT));
                if let Some((message, when)) = &self.message {
                    if when.elapsed() < Duration::from_secs(3) {
                        ui.label(RichText::new(message).size(12.5).color(ACCENT));
                    }
                }
            });
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.config.show_status {
            egui::TopBottomPanel::bottom("footer")
            .frame(egui::Frame::none().fill(DARKEST).inner_margin(Margin::symmetric(14.0, 8.0)))
            .show(ctx, |ui| self.footer(ui));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BACKGROUND).inner_margin(Margin::same(14.0)))
            .show(ctx, |ui| {
                self.header(ui);
                self.warnings(ui);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
                    Tab::Clicker => self.clicker_tab(ui),
                    Tab::Settings => self.settings_tab(ui),
                    Tab::Configs => self.configs_tab(ui),
                });
            });
        self.apply();
        ctx.request_repaint_after(Duration::from_millis(120));
    }
}
