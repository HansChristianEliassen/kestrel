//! The window's frame: the rail of areas on the far left, and next to it the list column with the open area's
//! pages, the Game Mode switch and your profile (which opens Settings).

use std::sync::OnceLock;

use eframe::egui::{self, vec2, Align, Align2, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Ui};

use super::components::*;
use crate::app::state::{AppsTab, Area, CleanupTab, DriversTab, Entry, Page, SettingsTab, ToolsTab};
use crate::app::App;

pub(crate) const RAIL_W: f32 = 72.0;
pub(crate) const LIST_W: f32 = 232.0;
const ITEM: f32 = 48.0;

/// The Windows account name, for the profile panel.
fn user_name() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| std::env::var("USERNAME").ok().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "You".into()))
}

/// One round rail icon. Hover or selection turns the circle into a rounded square, and a pill on the rail's left
/// edge marks it, so where you are is clear without reading. `left` is the rail's left edge.
fn rail_item(
    ui: &mut Ui,
    left: f32,
    tip: &str,
    selected: bool,
    attention: bool,
    draw: impl FnOnce(&egui::Painter, Rect),
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ITEM, ITEM), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, tip));
    let hot = ui.ctx().animate_bool(resp.id, selected || resp.hovered());
    let painter = ui.painter();
    let radius = (ITEM / 2.0 - hot * 10.0) as u8;
    // The Kestrel bird is orange, so Home stays neutral; its shape and the pill still mark it.
    let fill = if selected && tip != Area::Home.label() {
        ACCENT
    } else if selected || resp.hovered() {
        LAYER_HOVER
    } else {
        LAYER
    };
    painter.rect_filled(rect, CornerRadius::same(radius), fill);
    draw(painter, rect);
    let h = if selected { 36.0 } else { 18.0 * hot };
    if h > 1.0 {
        let pill = Rect::from_min_size(egui::pos2(left, rect.center().y - h / 2.0), vec2(4.0, h));
        painter.rect_filled(pill, CornerRadius { nw: 0, sw: 0, ne: 2, se: 2 }, TEXT);
    }
    if attention {
        let c = rect.right_bottom() - vec2(7.0, 7.0);
        painter.circle(c, 6.0, CAUTION, Stroke::new(3.0_f32, RAIL));
    }
    if resp.has_focus() {
        painter.rect_stroke(rect.expand(3.0), CornerRadius::same(radius + 3), Stroke::new(2.0_f32, TEXT), egui::StrokeKind::Outside);
    }
    resp.on_hover_text(tip)
}

/// One page in the list column.
fn entry_item(ui: &mut Ui, label: &str, selected: bool, badge: Option<&str>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), CONTROL_H), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label));
    let painter = ui.painter();
    if selected || resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(R_CONTROL), if selected { LAYER_HOVER } else { LAYER });
    }
    let color = if selected || resp.hovered() { TEXT } else { TEXT_2 };
    painter.text(rect.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, label, egui::FontId::proportional(BODY), color);
    // What is waiting here, matching the amber dot on the rail: a dot and a short count, right-aligned.
    if let Some(b) = badge {
        let end =
            painter.text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, b, egui::FontId::proportional(CAPTION), CAUTION);
        painter.circle_filled(egui::pos2(end.left() - 8.0, rect.center().y), 3.5, CAUTION);
    }
    if resp.has_focus() {
        painter.rect_stroke(rect.shrink(1.0_f32), CornerRadius::same(R_CONTROL), Stroke::new(2.0_f32, TEXT), egui::StrokeKind::Inside);
    }
    resp
}

impl App {
    /// What's waiting on an entry, as a short count: the list column shows it, and the rail dots its area.
    fn badge(&self, e: Entry) -> Option<String> {
        let some = |n: usize| (n > 0).then(|| n.to_string());
        match e {
            Entry::Cleanup(CleanupTab::Junk) => {
                let bytes: u64 = self.cleaner.items.iter().map(|i| i.found.bytes).sum();
                self.gamemode.config.junk_alert(bytes).then(|| fmt_bytes(bytes))
            }
            Entry::Apps(AppsTab::Updates) => some(self.upgrades.apps.as_ref().map_or(0, Vec::len)),
            Entry::Drivers(DriversTab::Devices) => {
                some(self.upgrades.devices.as_ref().map_or(0, |d| d.iter().filter(|f| !f.candidates.is_empty()).count()))
            }
            Entry::Tools(ToolsTab::Health) => some(self.gaming.checks.iter().filter(|c| c.attention).count()),
            _ => None,
        }
    }

    /// Whether an area has something worth a look: an amber dot on its rail icon, always matching an entry's badge.
    fn attention(&self, area: Area) -> bool {
        area.entries().iter().flat_map(|(_, list)| list.iter()).any(|(_, e)| self.badge(*e).is_some())
    }

    /// The tab an entry stands for is the one open on its page (whichever page is showing).
    fn tab_is(&self, e: Entry) -> bool {
        match e {
            Entry::Page(_) => true,
            Entry::Windows(t) => self.gaming.windows_tab == t,
            Entry::Cleanup(t) => self.cleaner.tab == t,
            Entry::Apps(t) => self.apps.tab == t,
            Entry::Drivers(t) => self.drivers_view == t,
            Entry::Tools(t) => self.tools_tab == t,
            Entry::Settings(t) => self.settings_tab == t,
        }
    }

    pub(crate) fn entry_selected(&self, e: Entry) -> bool {
        self.page == e.page() && self.tab_is(e)
    }

    /// The open entry's name, as the page title.
    pub(crate) fn entry_title(&self) -> &'static str {
        self.page
            .area()
            .entries()
            .iter()
            .flat_map(|(_, list)| list.iter())
            .find(|(_, e)| self.entry_selected(*e))
            .map_or(self.page.label(), |(label, _)| label)
    }

    pub(crate) fn rail(&mut self, ui: &mut Ui) {
        let left = ui.max_rect().left();
        let current = self.page.area();
        let brand = self
            .brand
            .get_or_insert_with(|| {
                let n = (28.0 * ui.ctx().pixels_per_point()).round() as usize;
                let image = egui::ColorImage::from_rgba_unmultiplied([n, n], &crate::logo::rgba(n, false));
                ui.ctx().load_texture("brand", image, egui::TextureOptions::LINEAR)
            })
            .id();
        let mut open = None;
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = S2;
            for (i, area) in Area::RAIL.into_iter().enumerate() {
                let resp = rail_item(ui, left, area.label(), area == current, self.attention(area), |p, rect| {
                    if area == Area::Home {
                        // Home is the Kestrel bird, like the top of a chat app's server list.
                        let r = Rect::from_center_size(rect.center(), vec2(28.0, 28.0));
                        p.image(brand, r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                    } else {
                        p.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            area.icon(),
                            icon_font(20.0),
                            if area == current { TEXT } else { TEXT_2 },
                        );
                    }
                });
                if resp.clicked() {
                    open = Some(area);
                }
                if i == 0 {
                    let (r, _) = ui.allocate_exact_size(vec2(32.0, 2.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(1), DIVIDER);
                }
            }
        });
        if let Some(area) = open {
            // Back to the tab you were on in that area, or its first page.
            let all: Vec<Entry> = area.entries().iter().flat_map(|(_, list)| list.iter().map(|(_, e)| *e)).collect();
            let e = all.iter().copied().find(|e| !matches!(e, Entry::Page(_)) && self.tab_is(*e)).unwrap_or(all[0]);
            self.open_entry(e, ui.ctx());
        }
    }

    pub(crate) fn list_column(&mut self, ui: &mut Ui) {
        let area = self.page.area();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
        ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, area.label(), semibold(15.0), TEXT);
        ui.painter().hline(rect.x_range(), rect.bottom(), Stroke::new(1.0_f32, DIVIDER));
        let mut open = None;
        // Bottom first (profile, then Game Mode above it), so the entries fill the space between and never hide.
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            if self.you_panel(ui) {
                open = Some(Entry::Settings(SettingsTab::Personal));
            }
            ui.add_space(S2);
            self.game_mode_card(ui);
            ui.add_space(S2);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add_space(S3);
                        for (heading, list) in area.entries() {
                            if !heading.is_empty() {
                                ui.add_space(S3);
                                ui.horizontal(|ui| {
                                    ui.add_space(12.0);
                                    ui.label(RichText::new(heading.to_uppercase()).font(semibold(CAPTION - 1.0)).color(TEXT_3));
                                });
                                ui.add_space(S1);
                            }
                            for (label, e) in list.iter() {
                                if entry_item(ui, label, self.entry_selected(*e), self.badge(*e).as_deref()).clicked() {
                                    open = Some(*e);
                                }
                            }
                        }
                    });
            });
        });
        if let Some(e) = open {
            self.open_entry(e, ui.ctx());
        }
    }

    /// Your Windows account and whether Kestrel runs as administrator. Clicking it opens Settings.
    fn you_panel(&mut self, ui: &mut Ui) -> bool {
        let selected = self.page == Page::Settings;
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, "Settings"));
        let painter = ui.painter();
        if selected || resp.hovered() {
            painter.rect_filled(rect, CornerRadius::same(R_GROUP), if selected { LAYER_HOVER } else { LAYER });
        }
        let name = user_name();
        let avatar = rect.left_center() + vec2(24.0, 0.0);
        painter.circle_filled(avatar, 16.0, ACCENT);
        let initial: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        painter.text(avatar, Align2::CENTER_CENTER, initial, semibold(BODY), TEXT);
        // Status dot on the avatar, as a chat app shows presence: green when Kestrel has administrator rights.
        let dot = avatar + vec2(11.0, 11.0);
        painter.circle(dot, 5.0, if self.admin { SUCCESS } else { TEXT_3 }, Stroke::new(2.5_f32, SIDEBAR));
        let x = rect.left() + 48.0;
        let room = rect.width() - 48.0 - 36.0;
        let title = painter.layout(name.to_string(), semibold(BODY - 1.0), TEXT, room);
        painter.galley(egui::pos2(x, rect.center().y - 17.0), title, TEXT);
        let sub = if self.admin { "Administrator" } else { "Standard user" };
        painter.text(egui::pos2(x, rect.center().y + 9.0), Align2::LEFT_CENTER, sub, egui::FontId::proportional(CAPTION), TEXT_2);
        painter.text(rect.right_center() - vec2(18.0, 0.0), Align2::CENTER_CENTER, icon::SETTINGS, icon_font(16.0), TEXT_2);
        if resp.has_focus() {
            painter.rect_stroke(rect.shrink(1.0_f32), CornerRadius::same(R_GROUP), Stroke::new(2.0_f32, TEXT), egui::StrokeKind::Inside);
        }
        resp.on_hover_text("Settings: personalization, your setup, permissions, recovery").clicked()
    }

    /// The Game Mode switch, always at hand above your profile.
    fn game_mode_card(&mut self, ui: &mut Ui) {
        let gm = &self.gamemode;
        let busy = gm.job.running();
        let mut on = gm.on.is_some();
        let games = gm.config.games.len();
        let line = match &gm.on {
            Some(o) => o.game.as_ref().map_or("On until you turn it off".to_string(), |g| format!("On for {g}")),
            None if gm.config.auto => format!("Turns on with {games} game{}", if games == 1 { "" } else { "s" }),
            None => "Quiets your PC while you play".to_string(),
        };
        let mut changed = false;
        egui::Frame::default()
            .fill(LAYER)
            .stroke(Stroke::new(1.0_f32, STROKE))
            .corner_radius(CornerRadius::same(R_GROUP))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // The list column's bottom area stacks upwards: the caption first puts it below the title.
                caption(ui, line);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Game Mode").font(semibold(BODY)).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        changed = ui.add_enabled_ui(!busy, |ui| toggle(ui, &mut on)).inner.changed();
                    });
                });
            });
        if changed {
            self.set_game_mode(ui.ctx(), on);
        }
    }
}
