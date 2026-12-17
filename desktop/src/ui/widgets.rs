//! Custom painted widgets for the soft light theme: buttons, chips, toggle,
//! semicircular moisture gauge, trend chart with threshold line, stat tiles,
//! node cards, and the toast stack.

use crate::engine::{Toast, ToastKind};
use crate::telemetry::reading::Reading;
use crate::ui::theme::*;

use eframe::egui::{
    self, vec2, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Response, Sense, Stroke,
    TextStyle, Ui,
};
use std::time::Instant;

// ---- Buttons -------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonStyle {
    /// Sage fill, white text.
    Primary,
    /// White fill, subtle border.
    Soft,
    /// Terracotta fill (destructive / disconnect).
    Danger,
}

pub fn button(ui: &mut Ui, label: &str, style: ButtonStyle, enabled: bool) -> Response {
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
            resp.id.with("btn_hover"),
            resp.hovered() && enabled,
            0.12,
        );
        let pressed = enabled && resp.is_pointer_button_down_on();
        let fill = if !enabled {
            Color32::from_rgb(0xF0, 0xF3, 0xF1)
        } else {
            match style {
                ButtonStyle::Primary => lerp_color(SAGE, darken(SAGE, 0.25), hover),
                ButtonStyle::Soft => lerp_color(CARD, Color32::from_rgb(0xEC, 0xF1, 0xEE), hover),
                ButtonStyle::Danger => lerp_color(TERRA, darken(TERRA, 0.2), hover),
            }
        };
        let stroke = if !enabled {
            Stroke::new(1.0_f32, BORDER)
        } else {
            match style {
                ButtonStyle::Primary => {
                    Stroke::new(1.0_f32, lerp_color(SAGE, darken(SAGE, 0.25), hover))
                }
                ButtonStyle::Soft => Stroke::new(1.0_f32, lerp_color(BORDER, MOSS, hover)),
                ButtonStyle::Danger => {
                    Stroke::new(1.0_f32, lerp_color(TERRA, darken(TERRA, 0.2), hover))
                }
            }
        };
        let text_color = if !enabled {
            DIM
        } else {
            match style {
                ButtonStyle::Soft => lerp_color(TEXT, SAGE, hover * 0.6),
                ButtonStyle::Primary | ButtonStyle::Danger => Color32::WHITE,
            }
        };

        let draw_rect = if pressed {
            Rect::from_center_size(rect.center(), rect.size() * 0.97)
        } else {
            rect
        };
        let painter = ui.painter();
        painter.rect_filled(draw_rect, 8.0, fill);
        painter.rect_stroke(draw_rect, 8.0, stroke);
        let g = ui
            .painter()
            .layout_no_wrap(label.to_owned(), font, text_color);
        painter.galley(draw_rect.center() - g.size() / 2.0, g, text_color);
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

// ---- Chips / labels ---------------------------------------------------------------

/// Small status chip (Connected, Reconnecting, Dry Alert, ...).
pub fn chip(ui: &mut Ui, label: &str, color: Color32) -> Response {
    let font = FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let (rect, resp) = ui.allocate_exact_size(
        vec2(galley.size().x + 18.0, galley.size().y + 8.0),
        Sense::hover(),
    );
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, rect.height() * 0.5, with_alpha(color, 24));
        painter.rect_stroke(
            rect,
            rect.height() * 0.5,
            Stroke::new(1.0_f32, with_alpha(color, 110)),
        );
        painter.galley(
            rect.center() - galley.size() / 2.0,
            galley,
            darken(color, 0.25),
        );
    }
    resp
}

pub fn section_title(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        let (bar, _) = ui.allocate_exact_size(
            vec2(4.0, if subtitle.is_empty() { 20.0 } else { 34.0 }),
            Sense::hover(),
        );
        paint_vertical_gradient(ui.painter(), bar, SAGE, MOSS);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(egui::RichText::new(title).size(16.0).strong().color(TEXT));
            if !subtitle.is_empty() {
                ui.label(egui::RichText::new(subtitle).size(11.5).color(MUTED));
            }
        });
    });
}

/// iOS-style toggle switch.
pub fn toggle(ui: &mut Ui, enabled: &mut bool, label: &str) -> Response {
    let font = FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), TEXT);
    let switch_w = 38.0f32;
    let total_w = switch_w + 10.0 + galley.size().x;
    let (rect, resp) = ui.allocate_exact_size(vec2(total_w, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let on = ui
            .ctx()
            .animate_bool_with_time(resp.id.with("toggle"), *enabled, 0.12);
        let track = Rect::from_min_size(
            pos2(rect.left(), rect.center().y - 10.0),
            vec2(switch_w, 20.0),
        );
        let track_color = lerp_color(TRACK, with_alpha(SAGE, 255), on);
        ui.painter().rect_filled(track, 10.0, track_color);
        let knob_x = track.left() + 3.0 + on * (switch_w - 20.0);
        ui.painter()
            .circle_filled(pos2(knob_x + 7.0, track.center().y), 7.0, Color32::WHITE);
        ui.painter().text(
            pos2(rect.left() + switch_w + 10.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            if *enabled { TEXT } else { MUTED },
        );
    }
    if resp.clicked() {
        *enabled = !*enabled;
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

// ---- Gauge -------------------------------------------------------------------------

/// Semicircular soil-moisture gauge (0-100%) with a terracotta dry-threshold
/// tick. `dry` tints the value arc terracotta.
#[allow(clippy::too_many_arguments)]
pub fn gauge(
    ui: &mut Ui,
    width: f32,
    value: f32,
    threshold: u8,
    has_data: bool,
    dry: bool,
    status_label: &str,
    status_color: Color32,
) -> Response {
    let height = width * 0.62;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return resp;
    }
    let painter = ui.painter();
    let radius = width * 0.5 - 22.0;
    let stroke_w = 15.0f32;
    let center = pos2(rect.center().x, rect.bottom() - stroke_w - 14.0);
    let segs = 64usize;
    let frac = if has_data {
        (value / 100.0).clamp(0.0, 1.0)
    } else {
        0.0
    };

    // Track arc (180°: left → top → right).
    for i in 0..segs {
        let a0 = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / segs as f32);
        let a1 = std::f32::consts::PI + std::f32::consts::PI * ((i + 1) as f32 / segs as f32);
        let p0 = center + vec2(a0.cos(), a0.sin()) * radius;
        let p1 = center + vec2(a1.cos(), a1.sin()) * radius;
        painter.line_segment([p0, p1], Stroke::new(stroke_w, TRACK));
    }
    // Rounded track caps.
    let cap0 = center + vec2(-radius, 0.0);
    let cap1 = center + vec2(radius, 0.0);
    painter.circle_filled(cap0, stroke_w * 0.5, TRACK);
    painter.circle_filled(cap1, stroke_w * 0.5, TRACK);

    // Value arc with soft moss→sage gradient (terracotta when dry).
    let active_segs = (frac * segs as f32).round() as usize;
    for i in 0..active_segs {
        let f0 = i as f32 / segs as f32;
        let f1 = (i + 1) as f32 / segs as f32;
        let a0 = std::f32::consts::PI + std::f32::consts::PI * f0;
        let a1 = std::f32::consts::PI + std::f32::consts::PI * f1;
        let p0 = center + vec2(a0.cos(), a0.sin()) * radius;
        let p1 = center + vec2(a1.cos(), a1.sin()) * radius;
        let col = if dry {
            lerp_color(AMBER, TERRA, (f0 + f1) * 0.5)
        } else {
            lerp_color(MOSS, SAGE, (f0 + f1) * 0.5)
        };
        painter.line_segment([p0, p1], Stroke::new(stroke_w, col));
    }
    if active_segs > 0 {
        let a = std::f32::consts::PI + std::f32::consts::PI * frac;
        let tip = center + vec2(a.cos(), a.sin()) * radius;
        let tip_col = if dry { TERRA } else { SAGE };
        painter.circle_filled(tip, stroke_w * 0.5 + 2.0, tip_col);
        painter.circle_filled(tip, stroke_w * 0.28, Color32::WHITE);
    }

    // Dry-threshold tick (radial mark across the band).
    let ta = std::f32::consts::PI + std::f32::consts::PI * (threshold as f32 / 100.0);
    let t_in = center + vec2(ta.cos(), ta.sin()) * (radius - stroke_w * 0.5 - 3.0);
    let t_out = center + vec2(ta.cos(), ta.sin()) * (radius + stroke_w * 0.5 + 3.0);
    painter.line_segment([t_in, t_out], Stroke::new(2.5_f32, TERRA));

    // Center value (tabular/monospace so digits do not jitter).
    let value_font = FontId::monospace(width * 0.17);
    let value_text = if has_data {
        format!("{:.0}%", value.round())
    } else {
        "--".to_string()
    };
    let value_col = if !has_data {
        DIM
    } else if dry {
        TERRA
    } else {
        TEXT
    };
    let vg = painter.layout_no_wrap(value_text, value_font, value_col);
    painter.galley(
        pos2(center.x - vg.size().x * 0.5, center.y - vg.size().y - 6.0),
        vg,
        value_col,
    );

    painter.text(
        pos2(center.x, center.y + 16.0),
        Align2::CENTER_CENTER,
        "SOIL MOISTURE",
        FontId::proportional(10.5),
        MUTED,
    );

    // Status label + 0/100 end labels.
    painter.text(
        pos2(rect.left() + 8.0, center.y + 12.0),
        Align2::LEFT_TOP,
        "0%",
        FontId::proportional(10.5),
        DIM,
    );
    painter.text(
        pos2(rect.right() - 8.0, center.y + 12.0),
        Align2::RIGHT_TOP,
        "100%",
        FontId::proportional(10.5),
        DIM,
    );
    let sg = painter.layout_no_wrap(
        format!("Status: {status_label}"),
        FontId::proportional(12.5),
        status_color,
    );
    painter.galley(
        pos2(center.x - sg.size().x * 0.5, center.y + 30.0),
        sg,
        status_color,
    );
    resp
}

// ---- Trend chart ---------------------------------------------------------------------

/// Smooth time-series chart with dashed dry-threshold line and time axis.
pub fn trend_chart(
    ui: &mut Ui,
    readings: &[Reading],
    range_label: &str,
    threshold: u8,
    height: f32,
) {
    let width = ui.available_width().max(240.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let plot = Rect::from_min_max(
        pos2(rect.left() + 34.0, rect.top() + 6.0),
        pos2(rect.right() - 10.0, rect.bottom() - 22.0),
    );

    // Plot background + grid.
    painter.rect_filled(plot, 6.0, Color32::from_rgb(0xFB, 0xFC, 0xFB));
    for pct in [0u8, 25, 50, 75, 100] {
        let y = plot.bottom() - plot.height() * (pct as f32 / 100.0);
        painter.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0_f32, Color32::from_rgb(0xEC, 0xF0, 0xED)),
        );
        painter.text(
            pos2(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{pct}"),
            FontId::proportional(10.0),
            DIM,
        );
    }

    // Dry threshold dashed line.
    let ty = plot.bottom() - plot.height() * (threshold as f32 / 100.0);
    paint_dashed_hline(
        painter,
        ty,
        plot.left(),
        plot.right(),
        with_alpha(TERRA, 200),
        1.5,
    );
    painter.text(
        pos2(plot.left() + 6.0, ty - 8.0),
        Align2::LEFT_BOTTOM,
        format!("Dry threshold: {threshold}%"),
        FontId::proportional(10.5),
        TERRA,
    );

    if readings.len() < 2 {
        painter.text(
            plot.center(),
            Align2::CENTER_CENTER,
            if readings.is_empty() {
                format!("No readings in the last {range_label}. Connect a node to collect data.")
            } else {
                "Collecting more readings...".to_string()
            },
            FontId::proportional(12.0),
            DIM,
        );
        return;
    }

    // Time window from the oldest to newest reading.
    let t0 = readings
        .first()
        .and_then(|r| r.epoch_ms())
        .unwrap_or_else(now_ms);
    let t1 = readings.last().and_then(|r| r.epoch_ms()).unwrap_or(t0);
    let span = (t1 - t0).max(1);

    let point = |r: &Reading| -> Pos2 {
        let t = r.epoch_ms().unwrap_or(t1);
        let x = plot.left() + plot.width() * ((t - t0) as f32 / span as f32).clamp(0.0, 1.0);
        let y = plot.bottom() - plot.height() * (r.moisture_percent as f32 / 100.0).clamp(0.0, 1.0);
        pos2(x, y)
    };
    let points: Vec<Pos2> = readings.iter().map(point).collect();

    // Soft area fill under the line.
    let mut mesh = egui::Mesh::default();
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let base = mesh.vertices.len() as u32;
        mesh.colored_vertex(a, with_alpha(SAGE, 46));
        mesh.colored_vertex(b, with_alpha(SAGE, 46));
        mesh.colored_vertex(pos2(b.x, plot.bottom()), with_alpha(SAGE, 4));
        mesh.colored_vertex(pos2(a.x, plot.bottom()), with_alpha(SAGE, 4));
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    painter.add(egui::Shape::mesh(mesh));

    // Line + points (terracotta when below threshold).
    for w in points.windows(2) {
        painter.line_segment([w[0], w[1]], Stroke::new(2.2_f32, SAGE));
    }
    for (i, r) in readings.iter().enumerate() {
        if i % 4 != 0 && i + 1 != readings.len() {
            continue; // avoid dot spam on dense history
        }
        let col = if r.moisture_percent < threshold {
            TERRA
        } else {
            SAGE
        };
        painter.circle_filled(points[i], 3.2, Color32::WHITE);
        painter.circle_stroke(points[i], 3.2, Stroke::new(1.6_f32, col));
    }

    // X axis time labels (5 ticks, HH:mm).
    for i in 0..5 {
        let f = i as f32 / 4.0;
        let t = t0 + (span as f32 * f) as i64;
        let x = plot.left() + plot.width() * f;
        let label = if i == 4 {
            "now".to_string()
        } else {
            format_hhmm(t)
        };
        painter.text(
            pos2(x, plot.bottom() + 6.0),
            Align2::LEFT_TOP,
            label,
            FontId::monospace(10.0),
            DIM,
        );
    }
}

fn now_ms() -> i64 {
    chrono::Local::now().timestamp_millis()
}

fn format_hhmm(epoch_ms: i64) -> String {
    chrono::DateTime::<chrono::Local>::from(
        chrono::DateTime::from_timestamp_millis(epoch_ms)
            .unwrap_or_else(|| chrono::DateTime::from_timestamp(0, 0).expect("epoch 0")),
    )
    .format("%H:%M")
    .to_string()
}

// ---- Stat tiles ------------------------------------------------------------------------

pub fn stat_tile(ui: &mut Ui, width: f32, label: &str, value: &str, sub: &str, accent: Color32) {
    let height = if sub.is_empty() { 62.0 } else { 74.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, 12.0, CARD);
    painter.rect_stroke(rect, 12.0, Stroke::new(1.0_f32, BORDER));
    painter.rect_filled(
        Rect::from_min_size(pos2(rect.left() + 12.0, rect.top() + 13.0), vec2(3.0, 22.0)),
        2.0,
        accent,
    );
    painter.text(
        pos2(rect.left() + 24.0, rect.top() + 9.0),
        Align2::LEFT_TOP,
        label,
        FontId::proportional(10.5),
        MUTED,
    );
    painter.text(
        pos2(rect.left() + 24.0, rect.top() + 24.0),
        Align2::LEFT_TOP,
        value,
        FontId::monospace(16.0),
        TEXT,
    );
    if !sub.is_empty() {
        painter.text(
            pos2(rect.left() + 24.0, rect.top() + 50.0),
            Align2::LEFT_TOP,
            sub,
            FontId::proportional(10.0),
            DIM,
        );
    }
}

// ---- Node card --------------------------------------------------------------------------------

/// Data for one sidebar node card.
pub struct NodeCardData<'a> {
    pub name: &'a str,
    pub id: &'a str,
    pub rssi: Option<i16>,
    pub moisture: Option<u8>,
    pub state_label: &'a str,
    pub state_color: Color32,
    pub dry: bool,
}

pub fn node_card(ui: &mut Ui, width: f32, data: &NodeCardData<'_>, selected: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 64.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hover =
            ui.ctx()
                .animate_bool_with_time(resp.id.with("node_hover"), resp.hovered(), 0.12);
        let painter = ui.painter();
        let bg = if selected {
            with_alpha(SAGE, 22)
        } else {
            lerp_color(CARD, Color32::from_rgb(0xF4, 0xF7, 0xF5), hover)
        };
        painter.rect_filled(rect, 12.0, bg);
        let stroke = if selected {
            Stroke::new(1.4_f32, SAGE)
        } else {
            Stroke::new(1.0_f32, lerp_color(BORDER, MOSS, hover * 0.7))
        };
        painter.rect_stroke(rect, 12.0, stroke);

        // Name + address.
        let shown_name: String = data.name.chars().take(24).collect();
        painter.text(
            pos2(rect.left() + 12.0, rect.top() + 8.0),
            Align2::LEFT_TOP,
            shown_name,
            FontId::proportional(13.0),
            TEXT,
        );
        painter.text(
            pos2(rect.left() + 12.0, rect.top() + 26.0),
            Align2::LEFT_TOP,
            data.id,
            FontId::monospace(9.5),
            DIM,
        );

        // RSSI signal bars (right side, bottom-aligned).
        let bars = data
            .rssi
            .map(|v| (((v + 95) as f32 / 55.0).clamp(0.0, 1.0) * 4.0).round() as i32)
            .unwrap_or(0);
        let bx = rect.right() - 40.0;
        let by = rect.bottom() - 12.0;
        for i in 0..4 {
            let h = 4.0 + i as f32 * 3.0;
            let bar = Rect::from_min_size(pos2(bx + i as f32 * 5.5, by - h), vec2(3.5, h));
            let col = if i < bars {
                MOSS
            } else {
                Color32::from_rgb(0xDD, 0xE3, 0xDF)
            };
            painter.rect_filled(bar, 1.0, col);
        }
        if let Some(r) = data.rssi {
            painter.text(
                pos2(bx - 6.0, by - 6.0),
                Align2::RIGHT_CENTER,
                format!("{r} dBm"),
                FontId::monospace(9.5),
                DIM,
            );
        }

        // Moisture % (monospace, colored when dry).
        if let Some(m) = data.moisture {
            let col = if data.dry { TERRA } else { SAGE };
            painter.text(
                pos2(rect.right() - 12.0, rect.top() + 8.0),
                Align2::RIGHT_TOP,
                format!("{m}%"),
                FontId::monospace(14.0),
                col,
            );
        }

        // State chip (bottom-left).
        let chip_font = FontId::proportional(9.5);
        let cg = painter.layout_no_wrap(data.state_label.to_owned(), chip_font, data.state_color);
        let chip_rect = Rect::from_min_size(
            pos2(rect.left() + 12.0, rect.bottom() - cg.size().y - 14.0),
            cg.size() + vec2(12.0, 6.0),
        );
        painter.rect_filled(
            chip_rect,
            chip_rect.height() * 0.5,
            with_alpha(data.state_color, 22),
        );
        painter.rect_stroke(
            chip_rect,
            chip_rect.height() * 0.5,
            Stroke::new(1.0_f32, with_alpha(data.state_color, 100)),
        );
        painter.galley(
            chip_rect.center() - cg.size() / 2.0,
            cg,
            darken(data.state_color, 0.2),
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

// ---- Toasts -----------------------------------------------------------------------------------

pub const TOAST_LIFETIME_SECS: f32 = 7.0;

fn toast_color(kind: ToastKind) -> Color32 {
    match kind {
        ToastKind::Info => MOSS,
        ToastKind::Success => SAGE,
        ToastKind::Warning => TERRA,
        ToastKind::Error => TERRA,
    }
}

/// Stack of soft in-app banner toasts (newest at the bottom).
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
    let fade_in = (age / 0.25).clamp(0.0, 1.0);
    let fade_out = ((TOAST_LIFETIME_SECS - age) / 0.6).clamp(0.0, 1.0);
    let alpha = ease_out_cubic(fade_in).min(fade_out);
    if alpha <= 0.001 {
        return;
    }
    let slide = (1.0 - ease_out_cubic(fade_in)) * 36.0;
    let alpha_u = (alpha * 255.0) as u8;
    let accent = toast_color(toast.kind);

    let body_font = FontId::proportional(12.5);
    let body_col = with_alpha(MUTED, alpha_u);
    let wrap = 264.0;
    let body_galley = ui
        .painter()
        .layout(toast.body.clone(), body_font, body_col, wrap);
    let width = 320.0;
    let height = 40.0 + body_galley.size().y + 12.0;

    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let rect = rect.translate(vec2(slide, 0.0));
    let painter = ui.painter();

    // Soft warning tint + white card + accent border (template style).
    painter.rect_filled(
        rect.expand(2.0),
        14.0,
        with_alpha(accent, (alpha * 30.0) as u8),
    );
    painter.rect_filled(
        rect,
        12.0,
        Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, alpha_u),
    );
    painter.rect_stroke(
        rect,
        12.0,
        Stroke::new(1.2_f32, with_alpha(accent, (alpha * 170.0) as u8)),
    );
    // Left accent bar.
    let bar = Rect::from_min_size(
        pos2(rect.left() + 10.0, rect.top() + 11.0),
        vec2(4.0, rect.height() - 22.0),
    );
    painter.rect_filled(bar, 2.0, with_alpha(accent, alpha_u));

    painter.text(
        pos2(rect.left() + 24.0, rect.top() + 9.0),
        Align2::LEFT_TOP,
        &toast.title,
        FontId::proportional(13.5),
        with_alpha(TEXT, alpha_u),
    );
    painter.galley(
        pos2(rect.left() + 24.0, rect.top() + 30.0),
        body_galley,
        body_col,
    );
}
