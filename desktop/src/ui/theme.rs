//! Visual identity for SoilSense: dark glass cards over an animated
//! aurora gradient background, accented with vivid teal/violet/pink pills.

use eframe::egui::{
    self, epaint::Shadow, vec2, Color32, Context, FontId, Frame, LayerId, Margin, Mesh, Painter,
    Pos2, Rect, Rounding, Stroke, TextStyle,
};

// ---- Palette ---------------------------------------------------------------

pub const TEXT: Color32 = Color32::from_rgb(236, 241, 255);
pub const MUTED: Color32 = Color32::from_rgb(148, 163, 198);
pub const DIM: Color32 = Color32::from_rgb(100, 116, 150);

pub const TEAL: Color32 = Color32::from_rgb(45, 212, 191);
pub const CYAN: Color32 = Color32::from_rgb(56, 189, 248);
pub const VIOLET: Color32 = Color32::from_rgb(167, 139, 250);
pub const PINK: Color32 = Color32::from_rgb(244, 114, 182);
pub const CORAL: Color32 = Color32::from_rgb(251, 113, 133);
pub const AMBER: Color32 = Color32::from_rgb(251, 191, 36);
pub const LIME: Color32 = Color32::from_rgb(163, 230, 53);
pub const RED: Color32 = Color32::from_rgb(248, 113, 113);
pub const SLATE: Color32 = Color32::from_rgb(120, 134, 168);

pub const BG_TOP: Color32 = Color32::from_rgb(8, 11, 26);
pub const BG_BOTTOM: Color32 = Color32::from_rgb(20, 14, 44);

// ---- Color helpers ---------------------------------------------------------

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

pub fn brighten(c: Color32, t: f32) -> Color32 {
    lerp_color(c, Color32::from_rgb(255, 255, 255), t)
}

pub fn darken(c: Color32, t: f32) -> Color32 {
    lerp_color(c, Color32::from_rgb(8, 10, 24), t)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

// ---- Global style ----------------------------------------------------------

pub fn install_style(ctx: &Context) {
    let mut style = (*ctx.style()).clone();

    style
        .text_styles
        .insert(TextStyle::Heading, FontId::proportional(22.0));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(14.5));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::proportional(14.0));
    style
        .text_styles
        .insert(TextStyle::Small, FontId::proportional(11.5));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(12.5));

    style.spacing.item_spacing = vec2(10.0, 10.0);
    style.spacing.button_padding = vec2(12.0, 7.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.slider_width = 220.0;

    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::TRANSPARENT;
    visuals.window_fill = Color32::from_rgb(18, 20, 40);
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = with_alpha(VIOLET, 90);
    visuals.selection.stroke = Stroke::new(1.0_f32, VIOLET);

    let glass = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    let glass_hover = Color32::from_rgba_unmultiplied(255, 255, 255, 28);
    let border = Color32::from_rgba_unmultiplied(255, 255, 255, 40);

    visuals.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.rounding = Rounding::from(10.0);

    visuals.widgets.inactive.bg_fill = glass;
    visuals.widgets.inactive.weak_bg_fill = glass;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.rounding = Rounding::from(10.0);

    visuals.widgets.hovered.bg_fill = glass_hover;
    visuals.widgets.hovered.weak_bg_fill = glass_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, with_alpha(TEAL, 160));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.hovered.rounding = Rounding::from(10.0);

    visuals.widgets.active.bg_fill = with_alpha(TEAL, 50);
    visuals.widgets.active.weak_bg_fill = with_alpha(TEAL, 50);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, TEAL);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.rounding = Rounding::from(10.0);

    visuals.widgets.open.bg_fill = glass;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, border);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.open.rounding = Rounding::from(10.0);

    style.visuals = visuals;
    ctx.set_style(style);
}

// ---- Frames ----------------------------------------------------------------

pub fn card_frame() -> Frame {
    Frame::none()
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 8))
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, 24),
        ))
        .rounding(Rounding::from(18.0))
        .inner_margin(Margin::same(18.0))
        .shadow(Shadow {
            offset: vec2(0.0, 10.0),
            blur: 28.0,
            spread: 0.0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 90),
        })
}

// ---- Gradient painters -----------------------------------------------------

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

/// Pill-shaped horizontal gradient: circle caps + gradient body in the middle.
pub fn paint_pill_gradient(painter: &Painter, rect: Rect, left: Color32, right: Color32) {
    let r = rect.height() * 0.5;
    let c1 = pos2(rect.left() + r, rect.center().y);
    let c2 = pos2(rect.right() - r, rect.center().y);
    painter.circle_filled(c1, r, left);
    painter.circle_filled(c2, r, right);
    if rect.width() > rect.height() {
        let mid = Rect::from_min_max(
            pos2(rect.left() + r, rect.top()),
            pos2(rect.right() - r, rect.bottom()),
        );
        paint_horizontal_gradient(painter, mid, left, right);
    }
}

pub fn paint_glow(painter: &Painter, rect: Rect, rounding: f32, color: Color32, strength: f32) {
    if strength <= 0.01 {
        return;
    }
    for i in 0..4 {
        let expand = 1.5 + i as f32 * 2.5;
        let alpha = (strength * (14.0 - i as f32 * 2.5)).max(0.0) as u8;
        painter.rect_filled(
            rect.expand(expand),
            rounding + expand,
            with_alpha(color, alpha),
        );
    }
}

/// Paint a rounded progress fill: pill caps with a gradient body.
pub fn paint_gradient_progress(painter: &Painter, rect: Rect, frac: f32, c1: Color32, c2: Color32) {
    let frac = frac.clamp(0.0, 1.0);
    let h = rect.height();
    let r = h * 0.5;
    // Track
    painter.rect_filled(rect, r, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
    painter.rect_stroke(
        rect,
        r,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
    );
    if frac <= 0.001 {
        return;
    }
    let fill_w = (rect.width() * frac).max(h);
    let fill = Rect::from_min_size(rect.min, vec2(fill_w, h));
    let color = lerp_color(c1, c2, frac);
    // Full rounded base in end color, then gradient body clipped inside.
    painter.rect_filled(fill, r, color);
    let clip = painter.with_clip_rect(fill);
    paint_pill_gradient(&clip, rect, c1, c2);
    // Glow at the tip
    let tip = pos2(fill.right() - r, rect.center().y);
    painter.circle_filled(tip, r * 1.6, with_alpha(color, 40));
    painter.circle_filled(
        tip,
        r * 0.6,
        Color32::from_rgba_unmultiplied(255, 255, 255, 180),
    );
}

fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2::new(x, y)
}

// ---- Animated background ---------------------------------------------------

pub fn paint_background(ctx: &Context, time: f64) {
    let rect = ctx.screen_rect();
    let painter = ctx.layer_painter(LayerId::background());

    paint_vertical_gradient(&painter, rect, BG_TOP, BG_BOTTOM);

    // Three drifting aurora blobs, painted as concentric translucent circles.
    let t = time as f32;
    let blobs: [(Color32, f32, f32, f32, f32, f32, f32); 3] = [
        // color, base x, base y, drift x, drift y, speed, radius
        (TEAL, 0.16, 0.18, 0.09, 0.07, 0.24, 430.0),
        (VIOLET, 0.82, 0.22, 0.08, 0.09, 0.31, 500.0),
        (PINK, 0.55, 0.95, 0.14, 0.06, 0.27, 420.0),
    ];

    for (i, (color, bx, by, dx, dy, speed, radius)) in blobs.into_iter().enumerate() {
        let ph = i as f32 * 2.1;
        let x = bx + dx * (t * speed + ph).sin();
        let y = by + dy * (t * speed * 0.8 + ph * 1.3).cos();
        let center = rect.left_top() + vec2(x * rect.width(), y * rect.height());
        let scale = 1.0 + 0.08 * (t * speed * 1.5 + ph).sin();
        let layers = 7;
        for l in 0..layers {
            let k = 1.0 - l as f32 / layers as f32;
            let rad = radius * scale * k;
            let alpha = (4.5 + l as f32 * 1.8) as u8;
            painter.circle_filled(center, rad, with_alpha(color, alpha));
        }
    }

    // Twinkling dust specks.
    for s in 0..26 {
        let fx = ((s as f32 * 37.137 + 11.0) % 100.0) / 100.0;
        let fy = ((s as f32 * 61.803 + 7.0) % 100.0) / 100.0;
        let p = rect.left_top() + vec2(fx * rect.width(), fy * rect.height());
        let twinkle = 0.5 + 0.5 * (t * (0.6 + (s % 5) as f32 * 0.18) + s as f32).sin();
        let a = (10.0 + twinkle * 46.0) as u8;
        let c = if s % 3 == 0 {
            with_alpha(CYAN, a)
        } else if s % 3 == 1 {
            with_alpha(VIOLET, a)
        } else {
            with_alpha(PINK, a)
        };
        painter.circle_filled(p, 1.1 + twinkle * 0.9, c);
    }

    // Subtle top vignette to keep the header readable.
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), 120.0));
    paint_vertical_gradient(
        &painter,
        top,
        Color32::from_rgba_unmultiplied(4, 6, 16, 120),
        Color32::from_rgba_unmultiplied(4, 6, 16, 0),
    );
}
