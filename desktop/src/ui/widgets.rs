//! Custom painted widgets: animated gradient pills, gauge, sparkline,
//! stat tiles, device rows, and toast cards.

use crate::engine::{Toast, ToastKind};
use crate::ui::theme::*;

use eframe::egui::{
    self, vec2, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Response, Sense, Stroke,
    TextStyle, Ui,
};
use std::time::Instant;

fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2::new(x, y)
}

fn cursor(resp: Response, enabled: bool) -> Response {
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

// ---- Buttons ---------------------------------------------------------------

/// Primary pill button with vivid horizontal gradient, glow and hover lift.
pub fn pill_button(ui: &mut Ui, label: &str, c1: Color32, c2: Color32, enabled: bool) -> Response {
    let font = TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let desired = vec2(galley.size().x + 34.0, galley.size().y + 18.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        let hover = ui.ctx().animate_bool_with_time(
            resp.id.with("pill_hover"),
            resp.hovered() && enabled,
            0.14,
        );
        let press = if enabled && resp.is_pointer_button_down_on() {
            0.95
        } else {
            1.0
        };
        let rect = Rect::from_center_size(rect.center(), rect.size() * press);
        let (col1, col2) = if enabled {
            (brighten(c1, 0.16 * hover), brighten(c2, 0.16 * hover))
        } else {
            (Color32::from_rgb(52, 62, 86), Color32::from_rgb(40, 48, 70))
        };
        let painter = ui.painter();
        if enabled {
            paint_glow(
                painter,
                rect,
                rect.height() * 0.5,
                col1,
                0.35 + 0.55 * hover,
            );
        }
        if enabled || hover > 0.01 {
            paint_pill_gradient(painter, rect, col1, col2);
        }
        // Glossy top highlight
        let inset = rect.height() * 0.5;
        let gloss = Rect::from_min_max(
            pos2(rect.left() + inset, rect.top() + 2.0),
            pos2(rect.right() - inset, rect.top() + rect.height() * 0.46),
        );
        if gloss.width() > 4.0 {
            painter.rect_filled(
                gloss,
                gloss.height() * 0.5,
                Color32::from_rgba_unmultiplied(255, 255, 255, (12.0 + 12.0 * hover) as u8),
            );
        }
        let text_color = if enabled {
            Color32::WHITE
        } else {
            Color32::from_rgb(138, 150, 178)
        };
        let g = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font, text_color);
        ui.painter()
            .galley(rect.center() - g.size() / 2.0, g, text_color);
    }
    cursor(resp, enabled)
}

/// Secondary ghost pill button.
pub fn ghost_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let font = TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let desired = vec2(galley.size().x + 26.0, galley.size().y + 14.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);

    if ui.is_rect_visible(rect) {
        let hover = ui.ctx().animate_bool_with_time(
            resp.id.with("ghost_hover"),
            resp.hovered() && enabled,
            0.14,
        );
        let painter = ui.painter();
        let r = rect.height() * 0.5;
        painter.rect_filled(
            rect,
            r,
            Color32::from_rgba_unmultiplied(255, 255, 255, (10.0 + 18.0 * hover) as u8),
        );
        let stroke_col = if !enabled {
            Color32::from_rgba_unmultiplied(255, 255, 255, 14)
        } else if hover > 0.01 {
            lerp_color(
                Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                TEAL,
                hover,
            )
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 34)
        };
        painter.rect_stroke(rect, r, Stroke::new(1.0_f32, stroke_col));
        let text_color = if enabled {
            lerp_color(MUTED, Color32::WHITE, hover)
        } else {
            DIM
        };
        let g = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font, text_color);
        ui.painter()
            .galley(rect.center() - g.size() / 2.0, g, text_color);
    }
    cursor(resp, enabled)
}

/// Tab pill: selected tabs get a teal→violet gradient; others a glass chip.
pub fn tab_button(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let font = TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let desired = vec2(galley.size().x + 38.0, galley.size().y + 18.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let hover =
            ui.ctx()
                .animate_bool_with_time(resp.id.with("tab_hover"), resp.hovered(), 0.14);
        let selected_anim =
            ui.ctx()
                .animate_bool_with_time(resp.id.with("tab_sel"), selected, 0.18);
        let r = rect.height() * 0.5;
        let painter = ui.painter();
        // Selected gradient (lerped in from transparent-ish glow so switching feels smooth)
        if selected_anim > 0.01 {
            paint_glow(painter, rect, r, VIOLET, 0.55 * selected_anim);
            paint_pill_gradient(
                painter,
                rect,
                brighten(TEAL, 0.12 * hover),
                brighten(VIOLET, 0.12 * hover),
            );
        }
        if selected_anim < 0.99 {
            painter.rect_filled(
                rect,
                r,
                Color32::from_rgba_unmultiplied(255, 255, 255, (4.0 + 12.0 * hover) as u8),
            );
            painter.rect_stroke(
                rect,
                r,
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(
                        255,
                        255,
                        255,
                        ((18.0 + 32.0 * hover) * (1.0 - selected_anim)) as u8,
                    ),
                ),
            );
        }
        let text_color = if selected {
            Color32::WHITE
        } else {
            lerp_color(MUTED, Color32::WHITE, hover)
        };
        let g = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font, text_color);
        ui.painter()
            .galley(rect.center() - g.size() / 2.0, g, text_color);
    }
    cursor(resp, true)
}

// ---- Labels / pills --------------------------------------------------------

pub fn section_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        let (bar, _) = ui.allocate_exact_size(
            vec2(5.0, if subtitle.is_empty() { 22.0 } else { 36.0 }),
            Sense::hover(),
        );
        paint_vertical_gradient(ui.painter(), bar, TEAL, VIOLET);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(egui::RichText::new(title).size(17.0).strong().color(TEXT));
            if !subtitle.is_empty() {
                ui.label(egui::RichText::new(subtitle).size(11.5).color(MUTED));
            }
        });
    });
}

pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let desired = vec2(galley.size().x + 16.0, galley.size().y + 8.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
    let painter = ui.painter();
    let r = rect.height() * 0.5;
    painter.rect_filled(rect, r, with_alpha(color, 26));
    painter.rect_stroke(rect, r, Stroke::new(1.0_f32, with_alpha(color, 110)));
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
}

/// Connection status pill with a pulsing dot when active.
pub fn status_pill(ui: &mut Ui, label: &str, color: Color32, pulsing: bool) -> Response {
    let font = FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::WHITE);
    let desired = vec2(galley.size().x + 46.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::hover());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let r = rect.height() * 0.5;
        painter.rect_filled(rect, r, with_alpha(color, 26));
        painter.rect_stroke(rect, r, Stroke::new(1.0_f32, with_alpha(color, 130)));
        let t = ui.input(|i| i.time) as f32;
        let center = pos2(rect.left() + 18.0, rect.center().y);
        if pulsing {
            let pulse = 0.5 + 0.5 * (t * 3.2).sin();
            painter.circle_filled(
                center,
                6.0 + pulse * 4.0,
                with_alpha(color, (70.0 - pulse * 50.0) as u8),
            );
        }
        painter.circle_filled(center, if pulsing { 4.5 } else { 4.0 }, color);
        painter.galley(
            pos2(rect.left() + 30.0, rect.center().y - galley.size().y * 0.5),
            galley,
            Color32::WHITE,
        );
    }
    resp
}

// ---- Dashboard widgets -----------------------------------------------------

/// Circular moisture gauge with glowing gradient arc and animated value.
#[allow(clippy::too_many_arguments)]
pub fn gauge(
    ui: &mut Ui,
    size: f32,
    value: f32,
    has_data: bool,
    c1: Color32,
    c2: Color32,
    sublabel: &str,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let painter = ui.painter();
    let center = rect.center();
    let radius = size * 0.5 - 20.0;
    let stroke_w = 13.0;
    let start = std::f32::consts::PI * 0.75;
    let sweep = std::f32::consts::PI * 1.5;
    let segs = 72usize;
    let t = ui.input(|i| i.time) as f32;

    // faint outer ring
    painter.circle_stroke(
        center,
        radius + stroke_w * 0.9,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 10)),
    );

    // Track arc
    let track_col = Color32::from_rgba_unmultiplied(255, 255, 255, 24);
    for i in 0..segs {
        let f0 = i as f32 / segs as f32;
        let f1 = (i + 1) as f32 / segs as f32;
        let a0 = start + sweep * f0;
        let a1 = start + sweep * f1;
        let p0 = center + vec2(a0.cos(), a0.sin()) * radius;
        let p1 = center + vec2(a1.cos(), a1.sin()) * radius;
        painter.line_segment([p0, p1], Stroke::new(stroke_w, track_col));
    }
    let cap0 = center + vec2(start.cos(), start.sin()) * radius;
    let cap1 = center + vec2((start + sweep).cos(), (start + sweep).sin()) * radius;
    painter.circle_filled(cap0, stroke_w * 0.5, track_col);
    painter.circle_filled(cap1, stroke_w * 0.5, track_col);

    // Active value arc
    let frac = if has_data {
        (value / 100.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let active_segs = (frac * segs as f32).round() as usize;
    for i in 0..active_segs {
        let f0 = i as f32 / segs as f32;
        let f1 = (i + 1) as f32 / segs as f32;
        let a0 = start + sweep * f0;
        let a1 = start + sweep * f1;
        let p0 = center + vec2(a0.cos(), a0.sin()) * radius;
        let p1 = center + vec2(a1.cos(), a1.sin()) * radius;
        let col = lerp_color(c1, c2, (f0 + f1) * 0.5);
        painter.line_segment([p0, p1], Stroke::new(stroke_w + 12.0, with_alpha(col, 16)));
        painter.line_segment([p0, p1], Stroke::new(stroke_w, col));
    }
    if active_segs > 0 {
        let a = start + sweep * frac;
        let tip = center + vec2(a.cos(), a.sin()) * radius;
        let tip_col = lerp_color(c1, c2, frac);
        let pulse = 0.5 + 0.5 * (t * 2.4).sin();
        painter.circle_filled(tip, stroke_w * 1.25, with_alpha(tip_col, 50));
        painter.circle_filled(tip, stroke_w * 0.5 + pulse * 1.4, Color32::WHITE);
        // soft inner disc glow
        for l in 0..4 {
            let rad = radius * (0.9 - l as f32 * 0.14);
            painter.circle_filled(center, rad, with_alpha(tip_col, 4));
        }
    }

    // Center value
    if has_data {
        let txt = format!("{:.0}%", value.round());
        let font = FontId::proportional(size * 0.25);
        let color = Color32::WHITE;
        let g = painter.layout_no_wrap(txt, font, color);
        let pos = center - vec2(g.size().x * 0.5, g.size().y * 0.5 + 8.0);
        painter.galley(
            pos + vec2(0.0, 2.0),
            g.clone(),
            Color32::from_rgba_unmultiplied(0, 0, 0, 120),
        );
        painter.galley(pos, g, color);
    } else {
        let font = FontId::proportional(size * 0.2);
        let g = painter.layout_no_wrap("--".to_owned(), font, MUTED);
        let pos = center - vec2(g.size().x * 0.5, g.size().y * 0.5 + 6.0);
        painter.galley(pos, g, MUTED);
    }
    let sub_font = FontId::proportional(11.5);
    let sub_g = painter.layout_no_wrap(sublabel.to_owned(), sub_font, MUTED);
    painter.galley(
        center + vec2(-sub_g.size().x * 0.5, size * 0.11),
        sub_g,
        MUTED,
    );
    resp
}

/// Gradient area sparkline for recent moisture history.
pub fn sparkline(
    ui: &mut Ui,
    values: &[u8],
    height: f32,
    c1: Color32,
    c2: Color32,
    has_data: bool,
) {
    let width = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    let r = rect.shrink2(vec2(2.0, 10.0));

    for i in 0..4 {
        let y = r.top() + r.height() * i as f32 / 3.0;
        painter.line_segment(
            [pos2(r.left(), y), pos2(r.right(), y)],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 9)),
        );
    }
    if values.len() < 2 {
        let msg = if has_data {
            "Collecting history..."
        } else {
            "No measurements yet"
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(12.0),
            DIM,
        );
        return;
    }

    let n = values.len();
    let points: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x = r.left() + r.width() * (i as f32 / (n.max(2) - 1) as f32);
            let y = r.bottom() - r.height() * ((*v as f32) / 100.0).clamp(0.0, 1.0);
            pos2(x, y)
        })
        .collect();

    // Area fill
    let mut mesh = egui::Mesh::default();
    for (i, w) in points.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let frac = i as f32 / (n.max(2) - 1) as f32;
        let col = lerp_color(c1, c2, frac);
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(a, with_alpha(col, 44));
        mesh.colored_vertex(b, with_alpha(lerp_color(c1, c2, frac + 0.05), 44));
        mesh.colored_vertex(pos2(b.x, r.bottom()), with_alpha(col, 0));
        mesh.colored_vertex(pos2(a.x, r.bottom()), with_alpha(col, 0));
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(egui::Shape::mesh(mesh));

    // Line
    for (i, w) in points.windows(2).enumerate() {
        let frac = i as f32 / (n.max(2) - 1) as f32;
        let col = lerp_color(c1, c2, frac);
        painter.line_segment([w[0], w[1]], Stroke::new(6.0_f32, with_alpha(col, 24)));
        painter.line_segment([w[0], w[1]], Stroke::new(2.2_f32, col));
    }

    // Leading dot
    if let Some(last) = points.last() {
        let t = ui.input(|i| i.time) as f32;
        let pulse = 0.5 + 0.5 * (t * 2.6).sin();
        painter.circle_filled(*last, 7.0 + pulse * 4.0, with_alpha(c2, 40));
        painter.circle_filled(*last, 4.0, Color32::WHITE);
    }
}

/// Small stat tile used on the dashboard / device summary.
pub fn stat_tile(ui: &mut Ui, width: f32, label: &str, value: &str, sub: &str, accent: Color32) {
    let height = if sub.is_empty() { 66.0 } else { 78.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let r = 14.0;
    painter.rect_filled(rect, r, Color32::from_rgba_unmultiplied(255, 255, 255, 7));
    painter.rect_stroke(
        rect,
        r,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 20)),
    );
    // corner glow
    painter.circle_filled(
        pos2(rect.right() - 16.0, rect.top() + 16.0),
        34.0,
        with_alpha(accent, 18),
    );
    // accent bar
    painter.rect_filled(
        Rect::from_min_size(pos2(rect.left() + 12.0, rect.top() + 14.0), vec2(3.0, 24.0)),
        2.0,
        accent,
    );
    painter.text(
        pos2(rect.left() + 24.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        label,
        FontId::proportional(11.0),
        MUTED,
    );
    painter.text(
        pos2(rect.left() + 24.0, rect.top() + 26.0),
        Align2::LEFT_TOP,
        value,
        FontId::proportional(19.0),
        Color32::WHITE,
    );
    if !sub.is_empty() {
        painter.text(
            pos2(rect.left() + 24.0, rect.top() + 52.0),
            Align2::LEFT_TOP,
            sub,
            FontId::proportional(10.5),
            DIM,
        );
    }
}

/// Selectable row for a discovered BLE device, with RSSI signal bars.
pub fn device_row(
    ui: &mut Ui,
    width: f32,
    name: &str,
    addr: &str,
    rssi: Option<i16>,
    selected: bool,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 52.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hover =
            ui.ctx()
                .animate_bool_with_time(resp.id.with("dev_hover"), resp.hovered(), 0.12);
        let painter = ui.painter();
        let r = 12.0;
        let bg = if selected {
            with_alpha(VIOLET, 46)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, (5.0 + 12.0 * hover) as u8)
        };
        painter.rect_filled(rect, r, bg);
        let stroke_c = if selected {
            with_alpha(VIOLET, 190)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, (18.0 + 30.0 * hover) as u8)
        };
        painter.rect_stroke(rect, r, Stroke::new(1.0_f32, stroke_c));

        // Truncate long names so they do not collide with the signal bars.
        let shown_name: String = name.chars().take(22).collect();
        painter.text(
            pos2(rect.left() + 14.0, rect.top() + 8.0),
            Align2::LEFT_TOP,
            shown_name,
            FontId::proportional(14.0),
            Color32::WHITE,
        );
        painter.text(
            pos2(rect.left() + 14.0, rect.top() + 27.0),
            Align2::LEFT_TOP,
            addr,
            FontId::monospace(10.5),
            MUTED,
        );

        // Signal bars
        let bars = rssi
            .map(|v| (((v + 95) as f32 / 55.0).clamp(0.0, 1.0) * 4.0).round() as i32)
            .unwrap_or(0);
        let bx = rect.right() - 38.0;
        let by = rect.center().y + 11.0;
        for i in 0..4 {
            let h = 4.0 + i as f32 * 3.0;
            let bar = Rect::from_min_size(pos2(bx + i as f32 * 5.5, by - h), vec2(3.5, h));
            let col = if i < bars {
                TEAL
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 30)
            };
            painter.rect_filled(bar, 1.0, col);
        }
        if selected {
            painter.circle_filled(pos2(rect.right() - 12.0, rect.top() + 12.0), 3.0, VIOLET);
        }
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

// ---- Toasts ----------------------------------------------------------------

fn toast_color(kind: ToastKind) -> Color32 {
    match kind {
        ToastKind::Info => CYAN,
        ToastKind::Success => TEAL,
        ToastKind::Warning => AMBER,
        ToastKind::Error => RED,
    }
}

pub const TOAST_LIFETIME_SECS: f32 = 6.0;

/// Draw the stack of animated in-app toasts (newest at the bottom).
pub fn toast_stack(ui: &mut Ui, toasts: &[Toast], now: Instant) {
    ui.set_max_width(340.0);
    for toast in toasts {
        let age = now.saturating_duration_since(toast.created).as_secs_f32();
        if age <= TOAST_LIFETIME_SECS {
            toast_card(ui, toast, age);
            ui.add_space(8.0);
        }
    }
}

fn toast_card(ui: &mut Ui, toast: &Toast, age: f32) {
    let fade_in = (age / 0.22).clamp(0.0, 1.0);
    let fade_out = ((TOAST_LIFETIME_SECS - age) / 0.55).clamp(0.0, 1.0);
    let alpha = ease_out_cubic(fade_in).min(fade_out);
    if alpha <= 0.001 {
        return;
    }
    let slide = (1.0 - ease_out_cubic(fade_in)) * 42.0;
    let alpha_u = (alpha * 255.0) as u8;
    let kind_color = toast_color(toast.kind);

    let body_font = FontId::proportional(13.0);
    let body_col = with_alpha(Color32::from_rgb(208, 217, 242), alpha_u);
    let wrap = 268.0;
    let body_galley = ui
        .painter()
        .layout(toast.body.clone(), body_font, body_col, wrap);
    let width = 322.0;
    let height = 36.0 + body_galley.size().y + 14.0;

    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let rect = rect.translate(vec2(slide, 0.0));
    let painter = ui.painter();

    // Soft tinted glow/halo around the card
    painter.rect_filled(
        rect.expand(3.0),
        17.0,
        with_alpha(kind_color, (alpha * 24.0) as u8),
    );
    // Glass card
    painter.rect_filled(
        rect,
        14.0,
        Color32::from_rgba_unmultiplied(18, 21, 42, (alpha * 245.0) as u8),
    );
    painter.rect_stroke(
        rect,
        14.0,
        Stroke::new(1.0_f32, with_alpha(kind_color, (alpha * 130.0) as u8)),
    );
    // Left accent bar
    let bar = Rect::from_min_size(
        pos2(rect.left() + 10.0, rect.top() + 12.0),
        vec2(4.0, rect.height() - 24.0),
    );
    painter.rect_filled(bar, 2.0, with_alpha(kind_color, alpha_u));

    // Title
    painter.text(
        pos2(rect.left() + 26.0, rect.top() + 10.0),
        Align2::LEFT_TOP,
        &toast.title,
        FontId::proportional(15.0),
        with_alpha(Color32::WHITE, alpha_u),
    );
    // Body
    painter.galley(
        pos2(rect.left() + 26.0, rect.top() + 32.0),
        body_galley,
        body_col,
    );
}
