//! The compact player of design D9, pinned above the tabs while only the list below scrolls.

use egui::{Rect, Sense, Ui, vec2};

use super::style::{self, Icon, SliderAccess};
use super::thumbs::sized;
use super::PanelApp;
use crate::audio::player::Snapshot;
use crate::core::Command;
use crate::ytm::Track;

/// Hit area of the like button next to the title.
const HEART: f32 = 34.0;

const ARTWORK: f32 = 52.0;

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

/// A record: dark disc with grooves, the cover as its round label turned by `rotation` radians,
/// and the spindle hole. Drawn as one textured fan, so the label is round and turns without
/// redrawing anything else.
pub(super) fn record(ui: &Ui, rect: Rect, url: Option<&str>, rotation: f32) {
    const VINYL: egui::Color32 = egui::Color32::from_rgb(16, 16, 18);
    const SEGMENTS: usize = 40;
    let painter = ui.painter();
    let (c, r) = (rect.center(), rect.width() / 2.0);
    painter.circle_filled(c, r, VINYL);
    for k in [0.93, 0.84, 0.75, 0.66] {
        painter.circle_stroke(c, r * k, egui::Stroke::new(0.7, egui::Color32::from_white_alpha(26)));
    }
    let label_r = r * 0.56;
    let texture = url.and_then(|url| {
        let image = egui::Image::from_uri(sized(url, 120));
        match image.load_for_size(ui.ctx(), vec2(label_r * 2.0, label_r * 2.0)) {
            Ok(egui::load::TexturePoll::Ready { texture }) => Some((texture.id, style::square_uv(url))),
            _ => None,
        }
    });
    match texture {
        Some((id, uv)) => {
            let mut mesh = egui::Mesh::with_texture(id);
            mesh.vertices.push(egui::epaint::Vertex { pos: c, uv: uv.center(), color: egui::Color32::WHITE });
            for i in 0..=SEGMENTS {
                let angle = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
                let pos = c + vec2(angle.cos(), angle.sin()) * label_r;
                mesh.vertices.push(egui::epaint::Vertex { pos, uv: style::label_uv(uv, angle, rotation), color: egui::Color32::WHITE });
                if i > 0 {
                    mesh.add_triangle(0, i as u32, i as u32 + 1);
                }
            }
            painter.add(mesh);
        }
        None => {
            painter.circle_filled(c, label_r, egui::Color32::from_white_alpha(40));
        }
    }
    painter.circle_filled(c, r * 0.08, VINYL);
}

impl PanelApp {
    pub(super) fn compact_player(&mut self, ui: &mut Ui, snapshot: &Snapshot) {
        let width = ui.available_width();
        let idle = snapshot.current.is_none();

        let (row, _) = ui.allocate_exact_size(vec2(width, ARTWORK), Sense::hover());
        let art = Rect::from_min_size(row.min, vec2(ARTWORK, ARTWORK));
        let url = snapshot.current.as_ref().and_then(|t| t.thumbnail.as_deref());
        artwork(ui, art, url, 120, 6.0);
        if snapshot.loading {
            ui.put(Rect::from_center_size(art.center(), vec2(20.0, 20.0)), egui::Spinner::new().size(20.0).color(style::TEXT));
        }

        let (side, main) = (34.0, 40.0);
        let controls = Rect::from_min_max(egui::pos2(row.right() - (side * 2.0 + main), row.top()), row.max);
        let heart = Rect::from_center_size(egui::pos2(controls.left() - 4.0 - HEART / 2.0, row.center().y), vec2(HEART, HEART));
        let (title, sub) = match &snapshot.current {
            Some(track) => (track.title.clone(), subtitle(track)),
            None => (crate::i18n::t("Нічого не грає", "Nothing playing").to_string(), crate::i18n::t("Виберіть пісню нижче", "Pick a song below").to_string()),
        };
        let text_left = art.right() + 10.0;
        let text_width = heart.left() - 4.0 - text_left;
        let title_color = if idle { style::SECONDARY } else { style::TEXT };
        let title_line = style::line(ui, &title, 15.0, title_color, text_width);
        let sub_line = style::line(ui, &sub, 13.0, style::SECONDARY, text_width);
        let cut = title_line.elided || sub_line.elided;
        let painter = ui.painter();
        painter.galley(egui::pos2(text_left, row.top() + 6.0), title_line, title_color);
        painter.galley(egui::pos2(text_left, row.top() + 28.0), sub_line, style::SECONDARY);
        let text_rect = Rect::from_min_max(egui::pos2(text_left, row.top()), egui::pos2(text_left + text_width, row.bottom()));
        let now_playing = ui.interact(text_rect, ui.scope_id().with("now-playing"), Sense::hover());
        let spoken = if idle { title.clone() } else { crate::i18n::trf!("Зараз грає: {title}, {sub}", "Now playing: {title}, {sub}") };
        now_playing.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &spoken));
        if cut {
            now_playing.on_hover_text(format!("{title}\n{sub}"));
        }
        if let Some(track) = &snapshot.current {
            self.heart(ui, track, heart);
        }
        let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(controls).layout(egui::Layout::left_to_right(egui::Align::Center)));
        self.transport(&mut buttons, snapshot, side, main, idle);

        ui.add_space(8.0);
        self.progress_row(ui, snapshot, width);
    }

    fn heart(&mut self, ui: &mut Ui, track: &Track, rect: Rect) {
        let liked = self.is_liked(track);
        let response = ui.interact(rect, ui.scope_id().with("heart"), Sense::click());
        let label = if liked { crate::i18n::t("Прибрати з вподобаного", "Remove from liked") } else { crate::i18n::t("Вподобати", "Like") };
        style::name_button(ui, &response, label);
        style::focus_ring(ui, &response, rect.shrink(2.0), HEART / 2.0);
        if response.hovered() {
            ui.painter().circle_filled(rect.center(), HEART / 2.0, style::hover_fill());
        }
        let (icon, color) = if liked { (Icon::HeartFilled, style::ACCENT) } else { (Icon::Heart, style::SECONDARY) };
        style::paint_icon(ui.painter(), icon, Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), color);
        if response.on_hover_text(label).clicked() {
            self.toggle_like(track);
        }
    }

    fn transport(&mut self, ui: &mut Ui, snapshot: &Snapshot, side: f32, main: f32, idle: bool) {
        ui.spacing_mut().item_spacing.x = 0.0;
        if style::icon_button(ui, Icon::Previous, side, !idle, crate::i18n::t("Попередня", "Previous")).clicked() {
            self.send(Command::Previous);
        }
        let (icon, label) = if snapshot.playing { (Icon::Pause, crate::i18n::t("Пауза", "Pause")) } else { (Icon::Play, crate::i18n::t("Грати", "Play")) };
        if style::icon_button(ui, icon, main, !idle, label).clicked() {
            self.send(Command::TogglePlayPause);
        }
        if style::icon_button(ui, Icon::Next, side, !snapshot.upcoming.is_empty(), crate::i18n::t("Наступна", "Next")).clicked() {
            self.send(Command::Next);
        }
    }

    /// Elapsed time, seek bar, remaining time and volume on one line.
    fn progress_row(&mut self, ui: &mut Ui, snapshot: &Snapshot, width: f32) {
        let (elapsed_w, remaining_w, icon, volume_w, gap) = (38.0, 46.0, 16.0, 56.0, 6.0);
        let duration = snapshot.duration.unwrap_or_default();
        let enabled = !duration.is_zero() && snapshot.current.is_some() && !snapshot.loading;
        let value = if duration.is_zero() { 0.0 } else { snapshot.position.as_secs_f32() / duration.as_secs_f32() };
        let shown = self.seeking.map_or(snapshot.position, |f| duration.mul_f32(f));
        let remaining = if duration.is_zero() { String::from("--:--") } else { format!("-{}", style::mmss(duration.saturating_sub(shown))) };
        let font = egui::FontId::monospace(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let (left, _) = ui.allocate_exact_size(vec2(elapsed_w, 20.0), Sense::hover());
            ui.painter().text(left.left_center(), egui::Align2::LEFT_CENTER, style::mmss(shown), font.clone(), style::SECONDARY);
            let seek_w = width - elapsed_w - remaining_w - icon - volume_w - 4.0 * gap;
            let step = if duration.is_zero() { 0.0 } else { 5.0 / duration.as_secs_f32() };
            let spoken = if duration.is_zero() { String::from("--:--") } else { crate::i18n::trf!("{} з {}", "{} of {}", style::mmss(shown), style::mmss(duration)) };
            let access = SliderAccess { label: crate::i18n::t("Позиція в треку", "Position in track"), spoken, step };
            let (response, pointer, keyed) = style::thin_slider(ui, self.seeking.unwrap_or(value), seek_w, enabled, access);
            if let Some(fraction) = pointer {
                self.seeking = Some(fraction);
            }
            if (response.drag_stopped() || response.clicked()) && self.seeking.is_some() {
                let fraction = self.seeking.take().unwrap_or(value);
                self.send(Command::Seek(duration.mul_f32(fraction)));
            }
            if let Some(fraction) = keyed {
                self.send(Command::Seek(duration.mul_f32(fraction)));
            }
            let (right, _) = ui.allocate_exact_size(vec2(remaining_w, 20.0), Sense::hover());
            ui.painter().text(right.right_center(), egui::Align2::RIGHT_CENTER, remaining, font, style::SECONDARY);
            let (speaker, _) = ui.allocate_exact_size(vec2(icon, 20.0), Sense::hover());
            style::paint_icon(ui.painter(), Icon::Volume, Rect::from_center_size(speaker.center(), vec2(icon, icon)), style::SECONDARY);
            let volume = self.volume.unwrap_or(snapshot.volume);
            let access = SliderAccess { label: crate::i18n::t("Гучність", "Volume"), spoken: format!("{}%", (volume * 100.0).round()), step: 0.05 };
            let (response, pointer, keyed) = style::thin_slider(ui, volume, volume_w, true, access);
            if let Some(volume) = keyed {
                self.send(Command::SetVolume(volume));
            }
            if let Some(volume) = pointer {
                if self.volume != Some(volume) {
                    self.volume = Some(volume);
                    self.send(Command::SetVolume(volume));
                }
            }
            if response.drag_stopped() {
                self.volume = None;
            }
        });
    }
}
