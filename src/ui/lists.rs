//! The segmented control and the lists under the player: Queue, Playlists, Likes, Podcasts, Search.

use egui::{Color32, Rect, Response, Sense, Ui, pos2, vec2};

use super::player_view::{artwork, record};
use super::style::{self, Icon};
use super::{Build, GENERATED_PREFIX, Load, More, PanelApp, Tab, TrackList};
use crate::audio::player::Snapshot;
use crate::core::{Command, ListKey};
use crate::ytm::{Playlist, Track};

const ROW: f32 = 60.0;
/// Each tab with its Ukrainian and English label and its icon.
const TABS: [(Tab, &str, &str, Icon); 5] = [
    (Tab::Queue, "Черга", "Queue", Icon::Queue),
    (Tab::Playlists, "Плейлисти", "Playlists", Icon::Note),
    (Tab::Likes, "Вподобане", "Liked", Icon::Heart),
    (Tab::Podcasts, "Подкасти", "Podcasts", Icon::Microphone),
    (Tab::Search, "Пошук", "Search", Icon::Search),
];

/// What the user did while the lists were drawn; applied afterwards, when `self` is free again.
enum Action {
    Play(ListKey, usize),
    Jump(usize),
    Open(Playlist),
    Back,
    Retry(ListKey),
    RetryLibrary,
    RetryHome,
    Generate,
    LoadMore(ListKey),
    RetryMore(ListKey),
    Search,
}

/// Debug builds only: `YTMUSIC_FORCE_STATE=loading|error|empty` shows that state in every list,
/// to check how each one looks (task 7.1).
#[derive(Clone, Copy, PartialEq)]
enum Forced {
    Loading,
    Error,
    Empty,
}

fn forced() -> Option<Forced> {
    if !cfg!(debug_assertions) {
        return None;
    }
    match std::env::var("YTMUSIC_FORCE_STATE").ok()?.as_str() {
        "loading" => Some(Forced::Loading),
        "error" => Some(Forced::Error),
        "empty" => Some(Forced::Empty),
        _ => None,
    }
}

fn message(ui: &mut Ui, text: &str) {
    ui.add_space(28.0);
    ui.vertical_centered(|ui| ui.label(egui::RichText::new(text).size(14.0).color(style::SECONDARY)));
}

fn loading(ui: &mut Ui) {
    ui.add_space(28.0);
    ui.vertical_centered(|ui| ui.spinner());
}

fn error_with_retry(ui: &mut Ui, error: &str) -> bool {
    ui.add_space(20.0);
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(error).size(13.5).color(style::SECONDARY));
        ui.add_space(6.0);
        ui.button(crate::i18n::t("Повторити", "Retry")).clicked()
    })
    .inner
}

/// A list row: square thumbnail, two lines of text, optional trailing text.
/// Whether a row is the current track, and if so whether it is playing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Now {
    No,
    Paused,
    Playing,
}

fn row(ui: &mut Ui, thumb: Option<&str>, title: &str, sub: &str, trailing: &str, enabled: bool, now: Now) -> Response {
    let highlighted = now != Now::No;
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, spoken_row(title, sub, trailing, enabled, highlighted)));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if !ui.is_rect_visible(rect) {
        return response;
    }
    style::focus_ring(ui, &response, rect.shrink(1.0), 6.0);
    if enabled && response.hovered() {
        ui.painter().rect_filled(rect, 6, style::hover_fill());
    }
    let art = Rect::from_min_size(pos2(rect.left() + 4.0, rect.center().y - 22.0), vec2(44.0, 44.0));
    if enabled && highlighted {
        record(ui, art, thumb, record_rotation(ui, now == Now::Playing));
    } else {
        artwork(ui, art, thumb, 120, 4.0);
    }
    if !enabled {
        ui.painter().rect_filled(art, 4, Color32::from_black_alpha(140));
    }
    let (title_color, sub_color) = match (enabled, highlighted) {
        (false, _) => (style::DIM, style::DIM),
        (true, true) => (style::ACCENT, style::SECONDARY),
        (true, false) => (style::TEXT, style::SECONDARY),
    };
    let left = art.right() + 12.0;
    let trailing = if enabled { trailing } else { crate::i18n::t("недоступно", "unavailable") };
    let trailing_line = (!trailing.is_empty()).then(|| ui.painter().layout_no_wrap(trailing.to_string(), egui::FontId::proportional(12.5), sub_color));
    let trailing_width = trailing_line.as_ref().map_or(0.0, |line| line.size().x + 12.0);
    let width = rect.right() - left - trailing_width - 6.0;
    let title_line = style::line(ui, title, 14.5, title_color, width);
    let sub_line = style::line(ui, sub, 12.5, sub_color, width);
    let cut = title_line.elided || sub_line.elided;
    let painter = ui.painter();
    painter.galley(pos2(left, rect.top() + 11.0), title_line, title_color);
    painter.galley(pos2(left, rect.top() + 32.0), sub_line, sub_color);
    if let Some(line) = trailing_line {
        let at = pos2(rect.right() - 6.0 - line.size().x, rect.center().y - line.size().y / 2.0);
        painter.galley(at, line, sub_color);
    }
    if cut { response.on_hover_text(format!("{title}\n{sub}")) } else { response }
}

/// The record of the current track turns at 33⅓ rpm while it plays, 20 frames a second and only
/// while it is drawn, and stops where it is when paused or with "Reduce motion".
fn record_rotation(ui: &Ui, playing: bool) -> f32 {
    const TURNS_PER_SECOND: f32 = 100.0 / 3.0 / 60.0;
    let id = egui::Id::unique("record-rotation");
    let mut rotation = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    if playing && !crate::shell::panel::prefers_reduced_motion() {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        rotation = (rotation + dt * TURNS_PER_SECOND * std::f32::consts::TAU) % std::f32::consts::TAU;
        ui.data_mut(|d| d.insert_temp(id, rotation));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }
    rotation
}

/// What VoiceOver reads for a list row.
fn spoken_row(title: &str, sub: &str, trailing: &str, enabled: bool, highlighted: bool) -> String {
    let mut parts: Vec<&str> = [title, sub, trailing].into_iter().filter(|part| !part.is_empty()).collect();
    if highlighted {
        parts.push(crate::i18n::t("зараз грає", "now playing"));
    }
    if !enabled {
        parts.push(crate::i18n::t("недоступно", "unavailable"));
    }
    parts.join(", ")
}

fn section_header(ui: &mut Ui, title: &str) {
    ui.add_space(12.0);
    ui.label(egui::RichText::new(title).size(15.0).strong().color(style::TEXT));
    ui.add_space(2.0);
}

fn playlist_rows<'a>(ui: &mut Ui, playlists: impl IntoIterator<Item = &'a Playlist>, actions: &mut Vec<Action>) {
    for playlist in playlists {
        if row(ui, playlist.thumbnail.as_deref(), &playlist.title, &playlist.subtitle, "", true, Now::No).clicked() {
            actions.push(Action::Open(playlist.clone()));
        }
    }
}

/// Loading, failed and forced states of a list; `Some` with the data when it is loaded.
fn loaded<'a, T>(ui: &mut Ui, state: Option<&'a Load<T>>, retry: fn() -> Action, actions: &mut Vec<Action>) -> Option<&'a T> {
    match (forced(), state) {
        (Some(Forced::Loading), _) | (None, None | Some(Load::Loading)) => loading(ui),
        (Some(Forced::Error), _) => {
            if error_with_retry(ui, crate::i18n::t("Примусова помилка (YTMUSIC_FORCE_STATE)", "Forced error (YTMUSIC_FORCE_STATE)")) {
                actions.push(retry());
            }
        }
        (Some(Forced::Empty), _) => {}
        (None, Some(Load::Failed(error))) => {
            if error_with_retry(ui, error) {
                actions.push(retry());
            }
        }
        (None, Some(Load::Loaded(value))) => return Some(value),
    }
    None
}

fn track_row(ui: &mut Ui, track: &Track, now: Now) -> Response {
    let duration = track.duration.map(style::mmss).unwrap_or_default();
    row(ui, track.thumbnail.as_deref(), &track.title, &track.artists, &duration, track.available, now)
}

fn is_current(snapshot: &Snapshot, track: &Track) -> bool {
    snapshot.current.as_ref().is_some_and(|c| c.video_id == track.video_id)
}

fn tracks(ui: &mut Ui, key: &ListKey, state: Option<&Load<TrackList>>, empty: &str, snapshot: &Snapshot, actions: &mut Vec<Action>) {
    match (forced(), state) {
        (Some(Forced::Loading), _) | (None, None | Some(Load::Loading)) => loading(ui),
        (Some(Forced::Error), _) => {
            if error_with_retry(ui, crate::i18n::t("Примусова помилка (YTMUSIC_FORCE_STATE)", "Forced error (YTMUSIC_FORCE_STATE)")) {
                actions.push(Action::Retry(key.clone()));
            }
        }
        (Some(Forced::Empty), _) => message(ui, empty),
        (None, Some(Load::Failed(error))) => {
            if error_with_retry(ui, error) {
                actions.push(Action::Retry(key.clone()));
            }
        }
        (None, Some(Load::Loaded(list))) if list.items.is_empty() => message(ui, empty),
        (None, Some(Load::Loaded(list))) => {
            for (index, track) in list.items.iter().enumerate() {
                let now = match (is_current(snapshot, track), snapshot.playing) {
                    (false, _) => Now::No,
                    (true, false) => Now::Paused,
                    (true, true) => Now::Playing,
                };
                if track_row(ui, track, now).clicked() {
                    actions.push(Action::Play(key.clone(), index));
                }
            }
            match &list.more {
                More::Loading => loading(ui),
                More::Failed(error) => {
                    if error_with_retry(ui, error) {
                        actions.push(Action::RetryMore(key.clone()));
                    }
                }
                More::Idle if list.continuation.is_some() => {
                    // Spec "Long playlist": the next page loads once the end comes into view.
                    let (end, _) = ui.allocate_exact_size(vec2(1.0, 1.0), Sense::hover());
                    if ui.is_rect_visible(end.expand(ROW * 4.0)) {
                        actions.push(Action::LoadMore(key.clone()));
                    }
                }
                More::Idle => {}
            }
        }
    }
}

impl PanelApp {
    /// Icons only, in equal cells; each tab's name is its tooltip and what VoiceOver reads.
    pub(super) fn tabs(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
        ui.painter().rect_filled(rect, 8, Color32::from_white_alpha(16));
        let cell_width = (width - 4.0) / TABS.len() as f32;
        for (i, (tab, uk, en, icon)) in TABS.iter().enumerate() {
            let label = crate::i18n::t(uk, en);
            let cell = Rect::from_min_size(pos2(rect.left() + 2.0 + i as f32 * cell_width, rect.top() + 2.0), vec2(cell_width, 36.0));
            let response = ui.interact(cell, ui.scope_id().with(("tab", i)), Sense::click()).on_hover_text(label);
            let selected = self.tab == *tab;
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, label));
            style::focus_ring(ui, &response, cell, 6.0);
            if selected {
                ui.painter().rect_filled(cell, 6, Color32::from_white_alpha(90));
            } else if response.hovered() {
                ui.painter().rect_filled(cell, 6, style::hover_fill());
            }
            let color = if selected { style::TEXT } else { style::SECONDARY };
            style::paint_icon(ui.painter(), *icon, Rect::from_center_size(cell.center(), vec2(18.0, 18.0)), color);
            if response.clicked() {
                if self.tab == *tab {
                    self.open_playlist = None;
                }
                self.tab = *tab;
            }
        }
    }

    pub(super) fn tab_content(&mut self, ui: &mut Ui, snapshot: &Snapshot) {
        let mut actions = Vec::new();
        match self.tab {
            Tab::Queue => {
                if snapshot.upcoming.is_empty() {
                    message(ui, crate::i18n::t("Черга порожня. Виберіть пісню в плейлистах, вподобаному або пошуку.", "The queue is empty. Pick a song in Playlists, Liked or Search."));
                }
                for (index, track) in &snapshot.upcoming {
                    if track_row(ui, track, Now::No).clicked() {
                        actions.push(Action::Jump(*index));
                    }
                }
            }
            Tab::Playlists | Tab::Podcasts => match self.open_playlist.clone().filter(|p| p.podcast == (self.tab == Tab::Podcasts)) {
                Some(playlist) => {
                    let key = match playlist.id.strip_prefix(GENERATED_PREFIX).and_then(|n| n.parse().ok()) {
                        Some(index) => ListKey::Generated(index),
                        None => ListKey::Playlist(playlist.id.clone()),
                    };
                    self.ensure_list(&key);
                    ui.horizontal(|ui| {
                        if style::icon_button(ui, Icon::Back, 34.0, true, crate::i18n::t("Назад до списку", "Back to the list")).clicked() {
                            actions.push(Action::Back);
                        }
                        ui.label(egui::RichText::new(&playlist.title).size(16.0).strong().color(style::TEXT));
                    });
                    ui.add_space(4.0);
                    let empty = if playlist.podcast { crate::i18n::t("Тут немає епізодів.", "No episodes here.") } else { crate::i18n::t("Плейлист порожній.", "This playlist is empty.") };
                    tracks(ui, &key, self.lists.get(&key), empty, snapshot, &mut actions);
                }
                None => self.library_list(ui, self.tab == Tab::Podcasts, &mut actions),
            },
            Tab::Likes => {
                self.ensure_list(&ListKey::Liked);
                tracks(ui, &ListKey::Liked, self.lists.get(&ListKey::Liked), crate::i18n::t("Вподобаних пісень поки немає.", "No liked songs yet."), snapshot, &mut actions);
            }
            Tab::Search => {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .id(egui::Id::unique("search-field"))
                        .hint_text(crate::i18n::t("Пошук пісень", "Search songs"))
                        .desired_width(f32::INFINITY)
                        .margin(egui::Margin::symmetric(10, 7)),
                );
                if std::mem::take(&mut self.focus_search) {
                    field.request_focus();
                }
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    actions.push(Action::Search);
                }
                ui.add_space(6.0);
                if let Some(key) = self.searched.clone() {
                    tracks(ui, &key, self.lists.get(&key), crate::i18n::t("Нічого не знайдено.", "Nothing found."), snapshot, &mut actions);
                }
            }
        }
        for action in actions {
            self.apply(action);
        }
    }

    /// The library's playlists followed by the recommended shelves, or with `podcasts` the
    /// library's podcast lists.
    fn library_list(&mut self, ui: &mut Ui, podcasts: bool, actions: &mut Vec<Action>) {
        if !podcasts {
            self.generated_section(ui, actions);
        }
        let library = loaded(ui, self.library.as_ref(), || Action::RetryLibrary, actions);
        let own: Vec<&Playlist> = library.into_iter().flatten().filter(|p| p.podcast == podcasts).collect();
        if podcasts {
            if library.is_some() && own.is_empty() || forced() == Some(Forced::Empty) {
                message(ui, crate::i18n::t("Подкастів поки немає.", "No podcasts yet."));
            }
            playlist_rows(ui, own, actions);
            return;
        }
        let shelves = loaded(ui, self.home.as_ref(), || Action::RetryHome, actions);
        let has_shelves = shelves.is_some_and(|s| !s.is_empty());
        if !own.is_empty() && has_shelves {
            section_header(ui, crate::i18n::t("Ваша бібліотека", "Your library"));
        }
        playlist_rows(ui, own.iter().copied(), actions);
        for shelf in shelves.into_iter().flatten() {
            section_header(ui, &shelf.title);
            playlist_rows(ui, &shelf.playlists, actions);
        }
        let nothing = library.is_some() && own.is_empty() && shelves.is_some() && !has_shelves;
        if nothing || forced() == Some(Forced::Empty) {
            message(ui, crate::i18n::t("Плейлистів поки немає.", "No playlists yet."));
        }
    }

    /// "Згенеровано для вас": the playlists of new songs kept on the Mac, with build and refresh.
    fn generated_section(&self, ui: &mut Ui, actions: &mut Vec<Action>) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(crate::i18n::t("Згенеровано для вас", "Made for you")).size(15.0).strong().color(style::TEXT));
            if !self.generated.is_empty() && self.building != Build::Running {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(crate::i18n::t("Оновити", "Refresh")).clicked() {
                        actions.push(Action::Generate);
                    }
                });
            }
        });
        match &self.building {
            Build::Running => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(egui::RichText::new(crate::i18n::t("Збираю плейлисти з нових пісень…", "Building playlists of new songs…")).size(13.5).color(style::SECONDARY));
                });
            }
            Build::Failed(error) => {
                if error_with_retry(ui, error) {
                    actions.push(Action::Generate);
                }
            }
            Build::Idle if self.generated.is_empty() => {
                ui.label(egui::RichText::new(crate::i18n::t("Три плейлисти пісень, яких ви ще не вподобали, схожих на ваші вподобані.", "Three playlists of songs you have not liked yet, close to the ones you have.")).size(13.0).color(style::SECONDARY));
                if ui.button(crate::i18n::t("Зібрати плейлисти", "Build playlists")).clicked() {
                    actions.push(Action::Generate);
                }
            }
            Build::Idle => {}
        }
        let playlists: Vec<Playlist> = self
            .generated
            .iter()
            .enumerate()
            .map(|(index, generated)| Playlist {
                id: format!("{GENERATED_PREFIX}{index}"),
                title: generated.title.clone(),
                subtitle: crate::i18n::trf!("Пісень: {}", "Songs: {}", generated.tracks.len()),
                thumbnail: generated.tracks.first().and_then(|t| t.thumbnail.clone()),
                podcast: false,
            })
            .collect();
        playlist_rows(ui, &playlists, actions);
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Play(key, start) => {
                if let Some(Load::Loaded(list)) = self.lists.get(&key) {
                    self.send(Command::PlayList { tracks: list.items.clone(), start });
                }
            }
            Action::Jump(index) => self.send(Command::JumpTo(index)),
            Action::Open(playlist) => self.open_playlist = Some(playlist),
            Action::Back => self.open_playlist = None,
            Action::Retry(key) => self.load_list(key),
            Action::RetryLibrary => self.load_library(),
            Action::RetryHome => self.load_home(),
            Action::Generate => self.generate(),
            Action::LoadMore(key) => self.load_more(&key),
            Action::RetryMore(key) => {
                if let Some(Load::Loaded(list)) = self.lists.get_mut(&key) {
                    list.more = More::Idle;
                }
                self.load_more(&key);
            }
            Action::Search => {
                let query = self.query.trim().to_string();
                if !query.is_empty() {
                    let key = ListKey::Search(query);
                    self.searched = Some(key.clone());
                    self.load_list(key);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::spoken_row;

    #[test]
    fn rows_read_out_title_artist_duration_and_state() {
        assert_eq!(spoken_row("Sonne", "Grandma's Smuzi", "4:39", true, true), "Sonne, Grandma's Smuzi, 4:39, зараз грає");
        assert_eq!(spoken_row("Мікс", "", "", false, false), "Мікс, недоступно");
    }
}
