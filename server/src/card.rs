//! La carte à partager du bilan, dessinée en PNG. Elle est faite ici pour être la même partout.

use resvg::{tiny_skia, usvg};
use crate::aurora;
use std::fmt::Write;
use std::sync::{Arc, LazyLock};

pub struct Card {
    pub title: String,
    pub when: String,
    pub text: String,
    pub rows: Vec<(String, String)>,
    /// Couches de l'aurore (couleur, secondes cumulées par heure), de la plus large à la plus étroite.
    pub layers: Vec<(&'static str, [f64; 24])>,
    /// Repères sous l'aurore d'une année (place de 0 à 1, nom) ; sans eux, les heures de la journée.
    pub ticks: Option<Vec<(f64, &'static str)>>,
    pub square: bool,
}

static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
    let mut db = usvg::fontdb::Database::new();
    db.load_font_data(include_bytes!("../assets/Manrope-Bold.ttf").to_vec());
    db.load_font_data(include_bytes!("../assets/Manrope-ExtraBold.ttf").to_vec());
    Arc::new(db)
});

fn escape(s: &str) -> String {
    let clean = s.chars().filter(|c| !c.is_control());
    clean.fold(String::new(), |mut o, c| {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
        o
    })
}

fn text(x: f64, y: f64, size: f64, weight: u32, color: &str, anchor: &str, s: &str) -> String {
    format!(r#"<text x="{x}" y="{y}" font-family="Manrope" font-weight="{weight}" font-size="{size}" fill="{color}" text-anchor="{anchor}">{}</text>"#, escape(s))
}

const LIGHT: &str = "#F2F6FF";
const SOFT: &str = "#C3D3EE";
const BG: &str = "#040716";

/// Coupe un texte trop long (largeur moyenne d'une lettre : 0,56 fois sa taille).
fn fit(s: &str, size: f64, width: f64) -> String {
    let max = (width / (size * 0.56)) as usize;
    if s.chars().count() <= max { s.into() } else { s.chars().take(max.saturating_sub(1)).collect::<String>().trim_end().to_string() + "…" }
}

/// Le titre sur deux lignes au plus, coupé entre deux mots.
fn lines(s: &str, max: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for w in s.split(' ') {
        let first = out.len() < 2;
        let last = out.last_mut().unwrap();
        if !last.is_empty() && last.chars().count() + 1 + w.chars().count() > max && first {
            out.push(w.into());
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(w);
        }
    }
    out
}

/// Case de l'aurore : (x, y, largeur, hauteur).
fn place(square: bool) -> (u32, u32, u32, u32) {
    if square { (0, 160, 1080, 500) } else { (0, 300, 1080, 880) }
}

fn svg(c: &Card) -> (String, u32, u32) {
    let (h, margin) = if c.square { (1080.0, 72.0) } else { (1920.0, 84.0) };
    let mut s = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="{h}">"##);
    let top = if c.square { 72.0 } else { 96.0 };
    // Logo : la note de l'app, dans son carré.
    let _ = write!(s, r##"<rect x="{margin}" y="{top}" width="64" height="64" rx="20" fill="#5AB8FF"/><path transform="translate({} {}) scale(1.75)" d="M12 3v10.55A4 4 0 1 0 14 17V7h4V3z" fill="#07111D"/>"##, margin + 11.0, top + 11.0);
    s += &text(margin + 82.0, top + 46.0, 38.0, 800, LIGHT, "start", "MaMusique");
    s += &text(1080.0 - margin, top + 46.0, 38.0, 700, SOFT, "end", &c.when);

    // Sur l'aurore, posée avant par `render` : les heures, comme dans l'app.
    let (_, y, _, tall) = place(c.square);
    match &c.ticks {
        Some(ticks) => ticks.iter().for_each(|(u, name)| s += &text((u * 1080.0).max(margin), f64::from(y + tall) - 28.0, 30.0, 700, SOFT, "start", name)),
        None => {
            for (i, hour) in ["Minuit", "6\u{a0}h", "12\u{a0}h", "18\u{a0}h"].into_iter().enumerate() {
                s += &text(margin + i as f64 * (1080.0 - 2.0 * margin) / 4.0, f64::from(y + tall) - 28.0, 30.0, 700, SOFT, "start", hour);
            }
        }
    }

    if c.square {
        let t = lines(&c.title, 24);
        let size = if t.len() > 1 { 50.0 } else { 62.0 };
        for (i, l) in t.iter().enumerate() {
            s += &text(margin, 760.0 - (t.len() as f64 - 1.0) * size * 0.5 + i as f64 * size * 1.08, size, 800, LIGHT, "start", &fit(l, size, 936.0));
        }
    } else {
        let t = lines(&c.title, 17);
        let size = if t.iter().any(|l| l.chars().count() > 18) { 76.0 } else { 104.0 };
        for (i, l) in t.iter().enumerate() {
            s += &text(margin, 1330.0 + i as f64 * size * 1.06, size, 800, LIGHT, "start", &fit(l, size, 912.0));
        }
        s += &text(margin, 1535.0, 44.0, 700, SOFT, "start", &c.text);
    }
    for (i, (name, time)) in c.rows.iter().enumerate() {
        let y = if c.square { 1008.0 - (c.rows.len() - 1 - i) as f64 * 68.0 } else { 1812.0 - (c.rows.len() - 1 - i) as f64 * 78.0 };
        s += &text(margin, y, 40.0, 700, LIGHT, "start", &fit(name, 40.0, 700.0));
        s += &text(1080.0 - margin, y, 40.0, 700, SOFT, "end", time);
    }
    (s + "</svg>", 1080, h as u32)
}

pub fn render(c: &Card) -> Option<Vec<u8>> {
    let (svg, w, h) = svg(c);
    let opt = usvg::Options { fontdb: FONTS.clone(), font_family: "Manrope".into(), ..Default::default() };
    let tree = usvg::Tree::from_str(&svg, &opt).map_err(|e| tracing::error!("carte : {e}")).ok()?;
    let mut map = tiny_skia::Pixmap::new(w, h)?;
    let night = aurora::rgb(BG);
    map.fill(tiny_skia::Color::from_rgba8(night[0], night[1], night[2], 255));
    let max = c.layers.first().map_or(1.0, |l| l.1.iter().copied().fold(1.0, f64::max));
    let layers: Vec<_> = c.layers.iter().map(|(color, v)| (aurora::rgb(color), v.map(|s| s / max))).collect();
    let (x, y, aw, ah) = place(c.square);
    let img = aurora::aurora(&layers, aw as usize, ah as usize, aurora::STILL, 0.0, 0.0, aurora::rgb(BG));
    let row = aw as usize * 4;
    for (j, line) in img.chunks_exact(row).enumerate() {
        let at = ((y as usize + j) * w as usize + x as usize) * 4;
        map.data_mut()[at..at + row].copy_from_slice(line);
    }
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut map.as_mut());
    map.encode_png().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carte() {
        for square in [false, true] {
            let mut v = [0.0; 24];
            (14..22).for_each(|h| v[h] = 10.0 + h as f64);
            let c = Card { title: "L’empreinte de <Camille>".into(), when: "2026".into(), text: "6 h 29 de musique, surtout le soir".into(), rows: vec![("A & B".into(), "1 h 35".into()); 3], layers: vec![("#1EBEEB", v), ("#4696FF", v.map(|s| s * 0.4))], ticks: square.then(|| vec![(0.083, "Janv."), (0.5, "Juil.")]), square };
            let png = render(&c).unwrap();
            assert_eq!(&png[1..4], b"PNG");
            if let Ok(dir) = std::env::var("CARD_DIR") {
                std::fs::write(format!("{dir}/carte-{square}.png"), png).unwrap();
            }
        }
    }
}
