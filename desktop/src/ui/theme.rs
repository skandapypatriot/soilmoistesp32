//! Visual identity: soft, professional light theme for long-running desktop
//! telemetry. Calm alabaster/slate background, crisp white cards, muted
//! botanical sage accents, warm terracotta for dry-soil warnings.

use eframe::egui::{
    self, epaint::Shadow, vec2, Color32, Context, FontId, Frame, LayerId, Margin, Mesh, Painter,
    Pos2, Rect, Rounding, Stroke, TextStyle,
};

// ---- Palette (exact specs) ---------------------------------------------------

/// Window background top: soft cool alabaster.
pub const BG_TOP: Color32 = Color32::from_rgb(0xF6, 0xF8, 0xF7);
/// Window background bottom: soft slate tint.
pub const BG_BOTTOM: Color32 = Color32::from_rgb(0xEE, 0xF2, 0xF0);
/// Card surface: crisp off-white.
pub const CARD: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Subtle 1px card border.
pub const BORDER: Color32 = Color32::from_rgb(0xE2, 0xE8, 0xE5);
/// Primary accent: muted botanical sage.
pub const SAGE: Color32 = Color32::from_rgb(0x4F, 0x77, 0x65);
/// Secondary accent: soft moss.
pub const MOSS: Color32 = Color32::from_rgb(0x7A, 0x9E, 0x8E);
/// Warning / dry soil: warm terracotta.
pub const TERRA: Color32 = Color32::from_rgb(0xC9, 0x7A, 0x4B);
/// Soft amber for secondary warnings.
pub const AMBER: Color32 = Color32::from_rgb(0xE5, 0xA9, 0x5C);
/// Primary text.
pub const TEXT: Color32 = Color32::from_rgb(0x2B, 0x3A, 0x34);
/// Secondary text.
pub const MUTED: Color32 = Color32::from_rgb(0x66, 0x75, 0x6D);
/// Tertiary text / placeholders.
pub const DIM: Color32 = Color32::from_rgb(0x93, 0xA0, 0x99);
/// Neutral slate for offline states.
pub const SLATE: Color32 = Color32::from_rgb(0x8A, 0x99, 0x92);
/// Track / gauge background.
pub const TRACK: Color32 = Color32::from_rgb(0xE6, 0xEB, 0xE8);

// ---- Color helpers -------------------------------------------------------------

pub fn with_alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

pub fn darken(c: Color32, t: f32) -> Color32 {
    lerp_color(c, Color32::from_rgb(0x22, 0x2C, 0x28), t)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

pub fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2::new(x, y)
}

// ---- Global style ---------------------------------------------------------------

pub fn install_style(ctx: &Context) {
    let mut style = (*ctx.style()).clone();

    // System sans-serif for UI text; monospace reserved for numeric readouts
    // so percentages/timestamps/RSSI do not jitter when values change.
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(21.0));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(13.5));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.5));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(12.5));

    style.spacing.item_spacing = vec2(10.0, 10.0);
    style.spacing.button_padding = vec2(12.0, 7.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.slider_width = 200.0;
    style.spacing.combo_width = 120.0;

    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = BG_TOP;
    visuals.window_fill = CARD;
    visuals.faint_bg_color = BG_BOTTOM;
    visuals.extreme_bg_color = Color32::WHITE;
    visuals.override_text_color = Some(TEXT);

    visuals.hyperlink_color = SAGE;
    visuals.selection.bg_fill = with_alpha(SAGE, 60);
    visuals.selection.stroke = Stroke::new(1.0_f32, SAGE);

    // Widgets: soft white surfaces, sage focus, gentle borders.
    visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.rounding = Rounding::from(8.0);

    visuals.widgets.inactive.bg_fill = CARD;
    visuals.widgets.inactive.weak_bg_fill = CARD;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.rounding = Rounding::from(8.0);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0xF2, 0xF6, 0xF4);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xF2, 0xF6, 0xF4);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, MOSS);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.hovered.rounding = Rounding::from(8.0);

    visuals.widgets.active.bg_fill = with_alpha(SAGE, 36);
    visuals.widgets.active.weak_bg_fill = with_alpha(SAGE, 36);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, SAGE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.active.rounding = Rounding::from(8.0);

    visuals.widgets.open.bg_fill = CARD;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.open.rounding = Rounding::from(8.0);

    style.visuals = visuals;
    ctx.set_style(style);
}

// ---- Frames ---------------------------------------------------------------------

/// Crisp white card: 14px radius, subtle 1px border, soft shadow.
pub fn card_frame() -> Frame {
    Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::from(14.0))
        .inner_margin(Margin::same(18.0))
        .shadow(Shadow {
            offset: vec2(0.0, 4.0),
            blur: 14.0,
            spread: -2.0,
            color: Color32::from_rgba_unmultiplied(0x2B, 0x3A, 0x34, 26),
        })
}

/// Sidebar / panel frame (same surface, no shadow).
pub fn panel_frame() -> Frame {
    Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::from(14.0))
        .inner_margin(Margin::same(14.0))
}

// ---- Gradient painters -----------------------------------------------------------

pub fn paint_vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

pub fn paint_horizontal_gradient(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), left);
    mesh.colored_vertex(rect.right_top(), right);
    mesh.colored_vertex(rect.right_bottom(), right);
    mesh.colored_vertex(rect.left_bottom(), left);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Dashed horizontal line (used for the dry-threshold marker on charts).
pub fn paint_dashed_hline(painter: &Painter, y: f32, x0: f32, x1: f32, color: Color32, width: f32) {
    let dash = 6.0f32;
    let gap = 4.0f32;
    let mut x = x0;
    while x < x1 {
        let x_end = (x + dash).min(x1);
        painter.line_segment([pos2(x, y), pos2(x_end, y)], Stroke::new(width, color));
        x = x_end + gap;
    }
}

// ---- Animated background -----------------------------------------------------------

/// Very subtle soft background: vertical alabaster gradient plus two barely
/// visible sage/moss washes. Calm by design — this runs behind a
/// long-running telemetry window.
pub fn paint_background(ctx: &Context, time: f64) {
    let rect = ctx.screen_rect();
    let painter = ctx.layer_painter(LayerId::background());

    paint_vertical_gradient(&painter, rect, BG_TOP, BG_BOTTOM);

    let t = time as f32;
    let washes: [(Color32, f32, f32, f32, f32); 2] = [
        (MOSS, 0.12, 0.06, 0.020, 420.0),
        (SAGE, 0.90, 0.98, 0.016, 460.0),
    ];
    for (i, (color, bx, by, alpha, radius)) in washes.into_iter().enumerate() {
        let ph = i as f32 * 2.4;
        let drift = 0.01 * (t * 0.05 + ph).sin();
        let center = rect.left_top()
            + vec2(
                (bx + drift) * rect.width(),
                (by + drift * 0.6) * rect.height(),
            );
        for l in 0..5 {
            let k = 1.0 - l as f32 / 5.0;
            painter.circle_filled(
                center,
                radius * k,
                with_alpha(color, (alpha * (5.0 - l as f32)) as u8),
            );
        }
    }
}
