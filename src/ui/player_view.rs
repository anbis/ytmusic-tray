//! The player block of design D9 and the compact bar that stays on top while lists scroll.

use egui::{Color32, Rect, Sense, Ui, vec2};

use super::style::{self, Icon};
use super::thumbs::sized;
use super::{MARGIN, PanelApp};
use crate::audio::player::Snapshot;
use crate::core::Command;
use crate::ytm::Track;

/// Hit area of the like button next to the title.
const HEART: f32 = 32.0;

const ARTWORK_RADIUS: f32 = 10.0;

fn subtitle(track: &Track) -> String {
    match &track.album {
        Some(album) if !album.is_empty() => format!("{} — {album}", track.artists),
        _ => track.artists.clone(),
    }
}

/// Paints artwork into `rect`, cropped to a square, with a placeholder underneath while it loads.
pub(super) fn artwork(ui: &Ui, rect: Rect, url: Option<&str>, px: u32, radius: f32) {
    style::placeholder(ui.painter(), rect, radius);
    if let Some(url) = url {
        egui::Image::from_uri(sized(url, px))
            .uv(style::square_uv(url))
            .corner_radius(radius)
            .show_loading_spinner(false)
            .paint_at(ui, rect);
    }
}

impl PanelApp {
    pub(super) fn player_block(&mut self, ui: &mut Ui, snapshot: &Snapshot) {
        let width = ui.available_width();
        let idle = snapshot.current.is_none();

        let (rect, _) = ui.allocate_exact_size(vec2(width, width), Sense::hover());
        let shadow = egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(110) };
        ui.painter().add(shadow.as_shape(rect, ARTWORK_RADIUS));
        let url = snapshot.current.as_ref().and_then(|t| t.thumbnail.as_deref());
        artwork(ui, rect, url, 600, ARTWORK_RADIUS);
        if snapshot.loading {
            let spinner = Rect::from_center_size(rect.center(), vec2(28.0, 28.0));
            ui.put(spinner, egui::Spinner::new().size(28.0).color(style::TEXT));
        }

        ui.add_space(16.0);
        let (title, sub) = match &snapshot.current {
            Some(track) => (track.title.clone(), subtitle(track)),
            None => ("Нічого не грає".to_string(), "Виберіть пісню нижче".to_string()),
        };
        let (text_rect, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
        let title_color = if idle { style::SECONDARY } else { style::TEXT };
        let text_width = width - HEART - 8.0;
        let painter = ui.painter();
        painter.galley(text_rect.min, style::line(ui, &title, 17.0, title_color, text_width), title_color);
        painter.galley(text_rect.min + vec2(0.0, 22.0), style::line(ui, &sub, 13.0, style::SECONDARY, text_width), style::SECONDARY);
        if let Some(track) = &snapshot.current {
            self.heart(ui, track, Rect::from_center_size(text_rect.right_center() - vec2(HEART / 2.0, 0.0), vec2(HEART, HEART)));
        }

        ui.add_space(10.0);
        self.seek_bar(ui, snapshot, width);
        ui.add_space(8.0);
        self.transport(ui, snapshot, width, idle);
        ui.add_space(10.0);
        self.volume_row(ui, snapshot, width);
    }

    fn heart(&mut self, ui: &mut Ui, track: &Track, rect: Rect) {
        let liked = self.is_liked(track);
        let response = ui.interact(rect, ui.scope_id().with("heart"), Sense::click());
        if response.hovered() {
            ui.painter().circle_filled(rect.center(), HEART / 2.0, style::hover_fill());
        }
        let (icon, color) = if liked { (Icon::HeartFilled, style::ACCENT) } else { (Icon::Heart, style::SECONDARY) };
        style::paint_icon(ui.painter(), icon, Rect::from_center_size(rect.center(), vec2(18.0, 18.0)), color);
        if response.on_hover_text(if liked { "Прибрати з вподобаного" } else { "Вподобати" }).clicked() {
            self.toggle_like(track);
        }
    }

    fn seek_bar(&mut self, ui: &mut Ui, snapshot: &Snapshot, width: f32) {
        let duration = snapshot.duration.unwrap_or_default();
        let enabled = !duration.is_zero() && snapshot.current.is_some() && !snapshot.loading;
        let value = if duration.is_zero() { 0.0 } else { snapshot.position.as_secs_f32() / duration.as_secs_f32() };
        let (response, pointer) = style::thin_slider(ui, self.seeking.unwrap_or(value), width, enabled);
        if let Some(fraction) = pointer {
            self.seeking = Some(fraction);
        }
        if (response.drag_stopped() || response.clicked()) && self.seeking.is_some() {
            let fraction = self.seeking.take().unwrap_or(value);
            self.send(Command::Seek(duration.mul_f32(fraction)));
        }
        let shown = self.seeking.map_or(snapshot.position, |f| duration.mul_f32(f));
        let (times, _) = ui.allocate_exact_size(vec2(width, 14.0), Sense::hover());
        let font = egui::FontId::monospace(10.5);
        let painter = ui.painter();
        painter.text(times.left_center(), egui::Align2::LEFT_CENTER, style::mmss(shown), font.clone(), style::SECONDARY);
        let remaining = if duration.is_zero() { String::from("--:--") } else { format!("-{}", style::mmss(duration.saturating_sub(shown))) };
        painter.text(times.right_center(), egui::Align2::RIGHT_CENTER, remaining, font, style::SECONDARY);
    }

    fn transport(&mut self, ui: &mut Ui, snapshot: &Snapshot, width: f32, idle: bool) {
        let (side, main, gap) = (40.0, 52.0, 30.0);
        let total = side * 2.0 + main + gap * 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space((width - total) / 2.0);
            if style::icon_button(ui, Icon::Previous, side, !idle).clicked() {
                self.send(Command::Previous);
            }
            ui.add_space(gap);
            let icon = if snapshot.playing { Icon::Pause } else { Icon::Play };
            if style::icon_button(ui, icon, main, !idle).clicked() {
                self.send(Command::TogglePlayPause);
            }
            ui.add_space(gap);
            let has_next = !snapshot.upcoming.is_empty();
            if style::icon_button(ui, Icon::Next, side, has_next).clicked() {
                self.send(Command::Next);
            }
        });
    }

    fn volume_row(&mut self, ui: &mut Ui, snapshot: &Snapshot, width: f32) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let icon = 16.0;
            let (low, _) = ui.allocate_exact_size(vec2(icon, icon), Sense::hover());
            style::paint_icon(ui.painter(), Icon::VolumeLow, low.shrink(2.0), style::SECONDARY);
            let value = self.volume.unwrap_or(snapshot.volume);
            let (response, pointer) = style::thin_slider(ui, value, width - 2.0 * (icon + 8.0), true);
            if let Some(volume) = pointer {
                if self.volume != Some(volume) {
                    self.volume = Some(volume);
                    self.send(Command::SetVolume(volume));
                }
            }
            if response.drag_stopped() {
                self.volume = None;
            }
            let (high, _) = ui.allocate_exact_size(vec2(icon, icon), Sense::hover());
            style::paint_icon(ui.painter(), Icon::VolumeHigh, high.shrink(2.0), style::SECONDARY);
        });
    }

    /// Shown at the top once the player block has scrolled out of view.
    pub(super) fn mini_bar(&mut self, ui: &mut Ui, snapshot: &Snapshot) {
        let Some(track) = snapshot.current.clone() else { return };
        let full = ui.max_rect();
        let bar = Rect::from_min_size(full.min, vec2(full.width(), 60.0));
        egui::Area::new(egui::Id::unique("mini-bar"))
            .order(egui::Order::Foreground)
            .fixed_pos(bar.min)
            .show(ui.ctx(), |ui| {
                let background = if self.translucent { Color32::from_rgba_unmultiplied(36, 36, 40, 235) } else { style::SOLID_BG };
                ui.painter().rect_filled(bar, 0, background);
                ui.painter().hline(bar.x_range(), bar.bottom(), egui::Stroke::new(1.0, Color32::from_white_alpha(20)));
                let art = Rect::from_min_size(bar.min + vec2(MARGIN, 10.0), vec2(40.0, 40.0));
                artwork(ui, art, track.thumbnail.as_deref(), 120, 5.0);
                let text_left = art.right() + 10.0;
                let text_width = bar.right() - text_left - 100.0;
                let painter = ui.painter();
                painter.galley(egui::pos2(text_left, bar.top() + 13.0), style::line(ui, &track.title, 13.0, style::TEXT, text_width), style::TEXT);
                painter.galley(egui::pos2(text_left, bar.top() + 31.0), style::line(ui, &track.artists, 11.5, style::SECONDARY, text_width), style::SECONDARY);
                let mut buttons = ui.new_child(
                    egui::UiBuilder::new().max_rect(Rect::from_min_max(egui::pos2(bar.right() - MARGIN - 80.0, bar.top() + 12.0), egui::pos2(bar.right() - MARGIN, bar.bottom() - 12.0))).layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                buttons.spacing_mut().item_spacing.x = 4.0;
                let icon = if snapshot.playing { Icon::Pause } else { Icon::Play };
                if style::icon_button(&mut buttons, icon, 36.0, true).clicked() {
                    self.send(Command::TogglePlayPause);
                }
                if style::icon_button(&mut buttons, Icon::Next, 36.0, !snapshot.upcoming.is_empty()).clicked() {
                    self.send(Command::Next);
                }
            });
    }
}
