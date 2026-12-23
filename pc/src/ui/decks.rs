//! L'animation du mode DJ : deux platines qui suivent exactement ce que fait le son (scratch,
//! rembobinage, boucles…), le fader qui passe de l'une à l'autre et les temps de la mesure.

use super::theme::*;
use super::widgets::{galley, icon_char};
use crate::api::models::Track;
use crate::images::Images;
use crate::player::dj::Gesture;
use crate::player::mixer::MixView;
use egui::{Align2, Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Shape, Stroke, Ui, pos2, vec2};
use egui_phosphor::regular as ph;
use std::f32::consts::TAU;

/// 33 tours par minute.
const TURNS: f64 = 33.333 / 60.0;

fn smooth(e0: f64, e1: f64, x: f64) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t)) as f32
}

/// Apparaît et disparaît en douceur autour du mix.
fn presence(v: &MixView) -> f32 {
    smooth(0.0, 0.4, v.at) * (1.0 - smooth(v.end() - 0.6, v.end(), v.at))
}

/// Fader : 0 = titre sortant, 1 = titre suivant.
fn fader(v: &MixView) -> f32 {
    let p = &v.plan;
    match p.gesture {
        Gesture::Blend | Gesture::Fade => 0.5 * smooth(0.0, p.drop * 0.6, v.at) + 0.5 * smooth(p.drop, p.over, v.at),
        // Le fader claque à chaque coup de scratch.
        Gesture::Scratch if v.at < p.drop => 0.5 * crate::player::dj::scratch_level(p, v.at) as f32,
        _ => smooth(p.drop - 0.12, p.drop, v.at),
    }
}

/// La grande scène, à la place de la pochette.
pub fn scene(ui: &Ui, images: &Images, rect: Rect, radius: f32, v: &MixView, accent: Color32) {
    ui.ctx().request_repaint();
    let alpha = presence(v);
    let mut p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.set_opacity(alpha);
    let s = rect.width();
    let at = |x: f32, y: f32| pos2(rect.left() + s * x, rect.top() + s * y);
    p.rect_filled(rect, CornerRadius::same(radius as u8), BG);

    // Un éclair quand le titre suivant tombe.
    let since = v.at - v.plan.drop;
    let flash = if since >= 0.0 { (-since * 3.0).exp() as f32 } else { 0.0 };
    if flash > 0.02 {
        p.rect_filled(rect, CornerRadius::same(radius as u8), accent.gamma_multiply(0.35 * flash));
    }

    // Le geste, en haut.
    let small = (s * 0.034).max(10.0);
    let big = (s * 0.072).max(17.0);
    p.text(at(0.5, 0.085), Align2::CENTER_CENTER, "Mode DJ", bold(small), ON_HEADER_MUTED);
    p.text(at(0.5, 0.155), Align2::CENTER_CENTER, v.plan.gesture.label(), extrabold(big), TEXT);

    let f = fader(v);
    let pulse = (-(v.at / v.plan.beat).fract() * 4.0).exp() as f32;
    let (a, b) = v.plan.platters(v.at);
    let r = s * 0.205;
    for (x, track, turn, on) in [(0.265, &v.from, a, 1.0 - f), (0.735, &v.to, b, f)] {
        let c = at(x, 0.46);
        let on = on.clamp(0.0, 1.0);
        // Halo au rythme de la musique, sur la platine qu'on entend.
        p.circle_stroke(c, r * (1.05 + 0.05 * pulse * on), Stroke::new(s * 0.012 * (0.35 + on), accent.gamma_multiply(0.15 + 0.85 * on)));
        disc(ui, &p, images, track, c, r, turn, 0.45 + 0.55 * on);
        arm(&p, c, r, s, x > 0.5, on);
        let g = galley(ui, &track.title, bold(small * 1.15), TEXT, s * 0.42);
        p.galley(pos2(c.x - g.size().x / 2.0, c.y + r + s * 0.055), g, TEXT);
    }

    // Fader.
    let (x0, x1, y) = (rect.left() + s * 0.3, rect.left() + s * 0.7, rect.top() + s * 0.855);
    p.rect_filled(Rect::from_min_max(pos2(x0, y - s * 0.006), pos2(x1, y + s * 0.006)), CornerRadius::same(3), SURFACE2);
    let knob = Rect::from_center_size(pos2(x0 + (x1 - x0) * f, y), vec2(s * 0.036, s * 0.075));
    p.rect_filled(knob, CornerRadius::same((s * 0.01).max(2.0) as u8), TEXT);
    p.line_segment([pos2(knob.center().x, knob.top() + s * 0.014), pos2(knob.center().x, knob.bottom() - s * 0.014)], Stroke::new((s * 0.006).max(1.0), accent));

    // Les quatre temps de la mesure ; le titre suivant tombe toujours sur le premier.
    let beat = ((v.at - v.plan.drop) / v.plan.beat).floor().rem_euclid(4.0) as usize;
    for i in 0..4 {
        let c = at(0.5 + (i as f32 - 1.5) * 0.045, 0.945);
        let lit = i == beat;
        p.circle_filled(c, s * if lit { 0.011 + 0.004 * pulse } else { 0.009 }, if lit { accent } else { SURFACE2 });
    }
}

/// Petite platine de la barre du bas.
pub fn mini(ui: &Ui, images: &Images, rect: Rect, v: &MixView, accent: Color32) {
    ui.ctx().request_repaint();
    let mut p = ui.painter().clone();
    p.set_opacity(presence(v));
    p.rect_filled(rect, CornerRadius::same(12), BG);
    let (a, b) = v.plan.platters(v.at);
    let (track, turn) = if v.at < v.plan.drop { (&v.from, a) } else { (&v.to, b) };
    let pulse = (-(v.at / v.plan.beat).fract() * 4.0).exp() as f32;
    let r = rect.width() / 2.0;
    disc(ui, &p, images, track, rect.center(), r - 3.5, turn, 1.0);
    p.circle_stroke(rect.center(), r - 1.5, Stroke::new(1.5, accent.gamma_multiply(0.35 + 0.65 * pulse)));
}

/// Un vinyle, avec la pochette comme étiquette. `secs` : position du disque.
fn disc(ui: &Ui, p: &Painter, images: &Images, t: &Track, c: Pos2, r: f32, secs: f64, light: f32) {
    let turn = (secs * TURNS).rem_euclid(1.0) as f32 * TAU;
    p.circle_filled(c, r, Color32::from_rgb(0x05, 0x07, 0x0B));
    for k in [0.94, 0.86, 0.78, 0.70, 0.62] {
        p.circle_stroke(c, r * k, Stroke::new(1.0, Color32::from_white_alpha(14)));
    }
    // Deux reflets fixes à la lumière, un repère qui tourne : on voit bien le disque bouger.
    for base in [0.6f32, 0.6 + TAU / 2.0] {
        wedge(p, c, r * 0.55, r * 0.97, base, 0.28, Color32::from_white_alpha(16));
    }
    wedge(p, c, r * 0.60, r * 0.95, turn, 0.035, Color32::from_white_alpha(120));
    let label = r * 0.53;
    let key = t.album_id.as_deref().unwrap_or(&t.id);
    let tex = t.thumbnail.as_deref().filter(|u| !u.is_empty()).and_then(|u| images.get(ui.ctx(), u, 256));
    match tex {
        Some(tex) => {
            let shade = (255.0 * light) as u8;
            let tint = Color32::from_rgb(shade, shade, shade);
            let mut m = Mesh::with_texture(tex.id());
            let vertex = |pos: Pos2, uv: Pos2| egui::epaint::Vertex { pos, uv, color: tint };
            m.vertices.push(vertex(c, pos2(0.5, 0.5)));
            const N: u32 = 64;
            for i in 0..=N {
                let a = i as f32 / N as f32 * TAU;
                let (s, k) = a.sin_cos();
                let (s2, k2) = (a - turn).sin_cos();
                m.vertices.push(vertex(c + vec2(k, s) * label, pos2(0.5 + 0.5 * k2, 0.5 + 0.5 * s2)));
                if i > 0 {
                    m.add_triangle(0, i, i + 1);
                }
            }
            p.add(Shape::mesh(m));
        }
        None => {
            p.circle_filled(c, label, color_for(key).gamma_multiply(light));
            if label > 14.0 {
                icon_char(ui, c + vec2(turn.cos(), turn.sin()) * label * 0.5, ph::MUSIC_NOTES, label * 0.4, TEXT.gamma_multiply(light * p.opacity()), false);
            }
        }
    }
    p.circle_filled(c, (r * 0.035).max(1.5), BG);
}

/// Secteur de couronne.
fn wedge(p: &Painter, c: Pos2, r0: f32, r1: f32, mid: f32, half: f32, color: Color32) {
    let mut m = Mesh::default();
    for i in 0..=8u32 {
        let a = mid - half + 2.0 * half * i as f32 / 8.0;
        let d = vec2(a.cos(), a.sin());
        m.colored_vertex(c + d * r0, color);
        m.colored_vertex(c + d * r1, color);
        if i > 0 {
            let k = i * 2;
            m.add_triangle(k - 2, k - 1, k);
            m.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(Shape::mesh(m));
}

/// Bras de lecture : posé sur la platine qu'on entend, relevé sur l'autre.
fn arm(p: &Painter, c: Pos2, r: f32, s: f32, right: bool, on: f32) {
    let side = if right { 1.0 } else { -1.0 };
    let pivot = c + vec2(side * r * 0.98, -r * 0.98);
    let rest = vec2(side * 0.12, 1.0);
    let down = vec2(-side * 0.42, 0.9);
    let d = (rest + (down - rest) * on.sqrt()).normalized();
    let tip = pivot + d * r * 1.05;
    let color = Color32::from_rgb(0xC3, 0xD3, 0xEE);
    p.line_segment([pivot, tip], Stroke::new((s * 0.009).max(1.5), color));
    p.line_segment([tip - d * r * 0.16, tip], Stroke::new((s * 0.02).max(3.0), color));
    p.circle_filled(pivot, (s * 0.022).max(3.0), SURFACE2);
    p.circle_filled(pivot, (s * 0.010).max(1.5), color);
}
