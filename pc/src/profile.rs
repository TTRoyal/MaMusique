//! Profil propre à MaMusique : pseudo, photo et couleur, à la place de ceux de SB'Music. Rien ne
//! change sur le compte SB'Music. Partagé entre les appareils (shared.rs), comme
//! web/public/js/profile.js et Profile.kt sur Android.

use crate::store::settings;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use egui::Color32;

pub const NAME_MAX: usize = 30;
/// La photo voyage en base64 dans un événement du journal (8 Ko au plus).
const SIDE: u32 = 160;
const MAX_BYTES: usize = 5400;
const DATA: &str = "data:image/jpeg;base64,";

fn chosen(key: &str) -> Option<String> {
    settings().get_str(key).filter(|s| !s.is_empty())
}

/// Le pseudo choisi ; sinon, c'est celui de SB'Music.
pub fn name() -> Option<String> {
    chosen("profile_name")
}

/// Adresse de la photo pour `Images`.
pub fn photo() -> Option<String> {
    chosen("profile_photo").map(|p| format!("{DATA}{p}"))
}

pub fn color() -> Option<Color32> {
    chosen("profile_color").as_deref().and_then(crate::playlists::parse_hex)
}

/// Le JPEG d'une adresse rendue par `photo`.
pub fn decode(url: &str) -> Option<Vec<u8>> {
    STANDARD.decode(url.strip_prefix(DATA)?).ok()
}

/// Image recadrée en carré et allégée, prête pour le réglage `profile_photo`.
pub fn prepare(bytes: &[u8]) -> Result<String, String> {
    crate::playlists::square_jpeg(bytes, SIDE, MAX_BYTES).map(|jpeg| STANDARD.encode(jpeg))
}

/// Espaces en trop et caractères de contrôle retirés.
pub fn clean_name(s: &str) -> String {
    let one = s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    one.chars().take(NAME_MAX).collect::<String>().trim().to_string()
}

pub fn is_photo(s: &str) -> bool {
    s.is_empty() || (s.len() <= 7200 && s.starts_with("/9j/") && STANDARD.decode(s).is_ok())
}

pub fn is_color(s: &str) -> bool {
    s.is_empty() || (s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_fits_in_an_event() {
        // Du bruit : ce qui se compresse le moins bien.
        let mut n = 1u32;
        let img = image::RgbImage::from_fn(640, 480, |_, _| {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            image::Rgb([(n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let photo = prepare(png.get_ref()).unwrap();
        assert!(is_photo(&photo));
        assert_eq!(image::load_from_memory(&decode(&format!("{DATA}{photo}")).unwrap()).unwrap().width(), SIDE);
    }
}
