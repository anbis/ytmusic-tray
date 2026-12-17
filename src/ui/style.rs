//! Colors, vector icons and small custom widgets for the panel. Generic macOS look; no Apple artwork.

use std::sync::Arc;
use std::time::Duration;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Color32, FontId, Galley, Painter, Rect, Response, Sense, Shape, Stroke, Ui, pos2, vec2};

pub const TEXT: Color32 = Color32::from_rgb(245, 245, 247);
pub const SECONDARY: Color32 = Color32::from_rgb(152, 152, 159);
pub const DIM: Color32 = Color32::from_rgb(88, 88, 94);
pub const ACCENT: Color32 = Color32::from_rgb(255, 55, 95);
pub const SOLID_BG: Color32 = Color32::from_rgb(30, 30, 32);

/// Uses the Mac's own system font (read from the system at runtime, not bundled) ahead of egui's
/// default font. Without it egui keeps its default and the panel still works.
pub fn install_system_font(ctx: &egui::Context) {
    let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNS.ttf") else { return };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("system".into(), Arc::new(egui::FontData::from_owned(bytes)));
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.insert(0, "system".into());
    }
    ctx.set_fonts(fonts);
}

pub fn translucent_bg() -> Color32 {
    Color32::from_rgba_unmultiplied(30, 30, 32, 150)
}

pub fn hover_fill() -> Color32 {
    Color32::from_white_alpha(16)
}

#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Pause,
    Previous,
    Next,
    VolumeLow,
    VolumeHigh,
    Back,
    Heart,
    HeartFilled,
}

/// Outline of a heart around `center`, `size` wide, from the classic parametric curve.
fn heart_points(center: egui::Pos2, size: f32) -> Vec<egui::Pos2> {
    let scale = size / 34.0;
    (0..48)
        .map(|i| {
            let t = i as f32 / 48.0 * std::f32::consts::TAU;
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            pos2(center.x + x * scale, center.y - (y + 2.5) * scale)
        })
        .collect()
}

fn triangle(painter: &Painter, a: egui::Pos2, b: egui::Pos2, c: egui::Pos2, color: Color32) {
    painter.add(Shape::convex_polygon(vec![a, b, c], color, Stroke::NONE));
}

pub fn paint_icon(painter: &Painter, icon: Icon, r: Rect, color: Color32) {
    let (w, h) = (r.width(), r.height());
    match icon {
        Icon::Play => triangle(painter, pos2(r.left() + w * 0.12, r.top()), pos2(r.left() + w * 0.12, r.bottom()), pos2(r.right(), r.center().y), color),
        Icon::Pause => {
            let bar = vec2(w * 0.3, h);
            painter.rect_filled(Rect::from_min_size(pos2(r.left() + w * 0.08, r.top()), bar), 2.0, color);
            painter.rect_filled(Rect::from_min_size(pos2(r.right() - w * 0.08 - bar.x, r.top()), bar), 2.0, color);
        }
        Icon::Next | Icon::Previous => {
            let mid = r.center();
            let (top, bottom) = (r.top() + h * 0.15, r.bottom() - h * 0.15);
            if matches!(icon, Icon::Next) {
                triangle(painter, pos2(r.left(), top), pos2(r.left(), bottom), pos2(mid.x, mid.y), color);
                triangle(painter, pos2(mid.x, top), pos2(mid.x, bottom), pos2(r.right(), mid.y), color);
            } else {
                triangle(painter, pos2(r.right(), top), pos2(r.right(), bottom), pos2(mid.x, mid.y), color);
                triangle(painter, pos2(mid.x, top), pos2(mid.x, bottom), pos2(r.left(), mid.y), color);
            }
        }
        Icon::VolumeLow | Icon::VolumeHigh => {
            let body = Rect::from_min_size(pos2(r.left(), r.center().y - h * 0.18), vec2(w * 0.22, h * 0.36));
            painter.rect_filled(body, 1.0, color);
            painter.add(Shape::convex_polygon(
                vec![
                    pos2(body.right(), body.top()),
                    pos2(r.left() + w * 0.55, r.top() + h * 0.1),
                    pos2(r.left() + w * 0.55, r.bottom() - h * 0.1),
                    pos2(body.right(), body.bottom()),
                ],
                color,
                Stroke::NONE,
            ));
            if matches!(icon, Icon::VolumeHigh) {
                let stroke = Stroke::new(1.5, color);
                for (x, half) in [(0.72, 0.18), (0.92, 0.32)] {
                    let x = r.left() + w * x;
                    painter.line_segment([pos2(x, r.center().y - h * half), pos2(x, r.center().y + h * half)], stroke);
                }
            }
        }
        Icon::Heart | Icon::HeartFilled => {
            let points = heart_points(r.center(), w);
            if matches!(icon, Icon::HeartFilled) {
                // The heart is not convex, but every point sees its center: fill it as a fan.
                let mut mesh = egui::Mesh::default();
                mesh.colored_vertex(r.center(), color);
                for p in &points {
                    mesh.colored_vertex(*p, color);
                }
                let n = points.len() as u32;
                for i in 0..n {
                    mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
                }
                painter.add(Shape::mesh(mesh));
            }
            // Segments with round joins: a closed path mitres the sharp cleft and tip into spikes.
            let width = 1.6;
            for (i, a) in points.iter().enumerate() {
                painter.line_segment([*a, points[(i + 1) % points.len()]], Stroke::new(width, color));
                painter.circle_filled(*a, width / 2.0, color);
            }
        }
        Icon::Back => {
            let stroke = Stroke::new(2.0, color);
            let tip = pos2(r.left() + w * 0.3, r.center().y);
            painter.line_segment([pos2(r.left() + w * 0.65, r.top() + h * 0.15), tip], stroke);
            painter.line_segment([tip, pos2(r.left() + w * 0.65, r.bottom() - h * 0.15)], stroke);
        }
    }
}

/// A borderless round icon button with a hover circle.
pub fn icon_button(ui: &mut Ui, icon: Icon, size: f32, enabled: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), sense);
    if ui.is_rect_visible(rect) {
        if enabled && response.hovered() {
            ui.painter().circle_filled(rect.center(), size * 0.5, hover_fill());
        }
        let color = match (enabled, response.is_pointer_button_down_on()) {
            (false, _) => DIM,
            (true, true) => SECONDARY,
            (true, false) => TEXT,
        };
        paint_icon(ui.painter(), icon, rect.shrink(size * 0.28), color);
    }
    response
}

/// A thin slider in the Apple style: a 4 px line that thickens and shows a knob under the pointer.
/// Returns the response and the value the pointer is setting, if any.
pub fn thin_slider(ui: &mut Ui, value: f32, width: f32, enabled: bool) -> (Response, Option<f32>) {
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, 16.0), sense);
    let active = enabled && (response.hovered() || response.dragged());
    let pointer_value = response
        .interact_pointer_pos()
        .filter(|_| response.dragged() || response.clicked())
        .map(|p| ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
    let shown = pointer_value.unwrap_or(value).clamp(0.0, 1.0);
    if ui.is_rect_visible(rect) {
        let thickness = if active { 6.0 } else { 4.0 };
        let line = Rect::from_center_size(rect.center(), vec2(rect.width(), thickness));
        let painter = ui.painter();
        painter.rect_filled(line, thickness / 2.0, Color32::from_white_alpha(45));
        let filled = Rect::from_min_max(line.min, pos2(line.left() + line.width() * shown, line.bottom()));
        let fill = if !enabled { DIM } else if active { TEXT } else { SECONDARY };
        painter.rect_filled(filled, thickness / 2.0, fill);
        if active {
            painter.circle_filled(pos2(filled.right(), line.center().y), 6.0, TEXT);
        }
    }
    (response, pointer_value)
}

/// One line of text cut with an ellipsis at `width`.
pub fn line(ui: &Ui, text: &str, size: f32, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_string(), FontId::proportional(size), color);
    job.wrap = TextWrapping::truncate_at_width(width.max(1.0));
    ui.painter().layout_job(job)
}

pub fn mmss(duration: Duration) -> String {
    let secs = duration.as_secs();
    if secs >= 3600 {
        return format!("{}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60);
    }
    format!("{}:{:02}", secs / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_show_hours_only_when_needed() {
        assert_eq!(mmss(Duration::from_secs(185)), "3:05");
        assert_eq!(mmss(Duration::from_secs(5339)), "1:28:59");
    }
}

/// The center square of a video still: `hqdefault`/`sddefault` are 4:3 with bars around a 16:9
/// picture, other stills are plain 16:9. Square album art uses the whole image.
pub fn square_uv(url: &str) -> Rect {
    if !url.contains("i.ytimg.com") {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let side = 9.0 / 16.0;
    let x = (1.0 - side) / 2.0;
    if url.contains("hqdefault") || url.contains("sddefault") || url.contains("mqdefault.jpg?") {
        Rect::from_min_max(pos2(0.28125, 0.125), pos2(0.71875, 0.875))
    } else {
        Rect::from_min_max(pos2(x, 0.0), pos2(1.0 - x, 1.0))
    }
}

/// A neutral square with a drawn note, for when there is no artwork.
pub fn placeholder(painter: &Painter, rect: Rect, radius: f32) {
    painter.rect_filled(rect, radius, Color32::from_white_alpha(14));
    let c = rect.center();
    let s = rect.width() * 0.12;
    let color = Color32::from_white_alpha(60);
    painter.circle_filled(pos2(c.x - s * 0.9, c.y + s * 1.1), s * 0.55, color);
    painter.circle_filled(pos2(c.x + s * 0.9, c.y + s * 0.8), s * 0.55, color);
    let stroke = Stroke::new((s * 0.22).max(1.5), color);
    painter.line_segment([pos2(c.x - s * 0.4, c.y + s * 1.1), pos2(c.x - s * 0.4, c.y - s * 1.2)], stroke);
    painter.line_segment([pos2(c.x + s * 1.4, c.y + s * 0.8), pos2(c.x + s * 1.4, c.y - s * 1.5)], stroke);
    painter.line_segment([pos2(c.x - s * 0.4, c.y - s * 1.2), pos2(c.x + s * 1.4, c.y - s * 1.5)], Stroke::new(s * 0.45, color));
}
