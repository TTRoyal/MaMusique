//! Paroles. SB'Music n'en donne pas : elles viennent de LRCLIB (base libre, sans compte ni clé).
//! Mêmes règles que sur Android (api/Lyrics.kt).

use super::models::Track;
use super::split_artists;
use serde_json::Value;
use std::time::Duration;

const BASE: &str = "https://lrclib.net/api";
/// Au-delà de cet écart de durée (s), c'est une autre version : ses temps ne tomberaient pas juste.
const SYNC_GAP: f64 = 3.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Lyrics {
    /// Lignes datées (secondes) ; une ligne vide est un passage sans voix.
    Synced(Vec<(f64, String)>),
    Plain(Vec<String>),
    Instrumental,
    NotFound,
}

/// Cherche les paroles d'un titre. Une erreur = réseau ou service en panne, pas « introuvable ».
pub fn fetch(http: &reqwest::blocking::Client, t: &Track) -> Result<Lyrics, String> {
    let title = clean_title(&t.title);
    let artist = split_artists(&t.artist).into_iter().next().unwrap_or_else(|| t.artist.clone());
    let mut best = Lyrics::NotFound;
    let q = format!("{title} {artist}");
    let tries: [&[(&str, &str)]; 2] = [&[("track_name", &title), ("artist_name", &artist)], &[("q", &q)]];
    for params in tries {
        let res = http
            .get(format!("{BASE}/search"))
            .query(params)
            .timeout(Duration::from_secs(12))
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.json::<Value>());
        let found = match res {
            Ok(v) => pick(v.as_array().map_or(&[][..], |a| a), t),
            // Le premier essai a déjà donné quelque chose : on le garde.
            Err(_) if best != Lyrics::NotFound => break,
            Err(_) => return Err("Impossible de charger les paroles.".into()),
        };
        if rank(&found) > rank(&best) {
            best = found;
        }
        if matches!(best, Lyrics::Synced(_)) {
            break;
        }
    }
    Ok(best)
}

fn rank(l: &Lyrics) -> u8 {
    match l {
        Lyrics::NotFound => 0,
        Lyrics::Instrumental => 1,
        Lyrics::Plain(_) => 2,
        Lyrics::Synced(_) => 3,
    }
}

/// Meilleure réponse pour ce titre : même titre, même artiste, durée la plus proche.
pub fn pick(list: &[Value], t: &Track) -> Lyrics {
    let s = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let title = norm(&clean_title(&t.title));
    let artists: Vec<String> = split_artists(&t.artist).iter().map(|a| norm(a)).filter(|a| !a.is_empty()).collect();
    let mut ok: Vec<(f64, &Value)> = list
        .iter()
        .filter(|v| norm(&clean_title(&s(v, "trackName"))) == title)
        .filter(|v| {
            let theirs: Vec<String> = split_artists(&s(v, "artistName")).iter().map(|a| norm(a)).collect();
            theirs.iter().any(|a| artists.contains(a))
        })
        .map(|v| {
            let gap = match (t.duration, v.get("duration").and_then(|d| d.as_f64())) {
                (Some(a), Some(b)) => (a - b).abs(),
                _ => 0.0,
            };
            (gap, v)
        })
        .collect();
    ok.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, v) in ok.iter().filter(|(gap, _)| *gap <= SYNC_GAP) {
        let lines = parse_lrc(&s(v, "syncedLyrics"));
        if !lines.is_empty() {
            return Lyrics::Synced(lines);
        }
    }
    for (_, v) in &ok {
        let mut text = s(v, "plainLyrics");
        if text.trim().is_empty() {
            text = parse_lrc(&s(v, "syncedLyrics")).into_iter().map(|(_, l)| l).collect::<Vec<_>>().join("\n");
        }
        if !text.trim().is_empty() {
            return Lyrics::Plain(text.trim().lines().map(|l| l.trim().to_string()).collect());
        }
    }
    if ok.iter().any(|(_, v)| v.get("instrumental").and_then(|x| x.as_bool()) == Some(true)) {
        return Lyrics::Instrumental;
    }
    Lyrics::NotFound
}

/// « [01:23.45] texte » → (83.45, texte). Plusieurs temps possibles sur une ligne.
pub fn parse_lrc(s: &str) -> Vec<(f64, String)> {
    let mut out = vec![];
    for line in s.lines() {
        let mut rest = line.trim();
        let mut at = vec![];
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let time = tag.split_once(':').and_then(|(m, s)| Some(m.trim().parse::<u32>().ok()? as f64 * 60.0 + s.trim().parse::<f64>().ok()?));
            let Some(time) = time else { break };
            at.push(time);
            rest = after.trim_start();
        }
        out.extend(at.into_iter().map(|a| (a, rest.trim().to_string())));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Ligne chantée à cet instant (`None` avant la première).
pub fn line_at(lines: &[(f64, String)], pos: f64) -> Option<usize> {
    lines.partition_point(|(t, _)| *t <= pos).checked_sub(1)
}

/// Retire ce qui ne change pas les paroles : « (feat. X) », « [Official Video] », « - Remastered 2011 ».
/// « Remix », « Live » ou « Acoustic » restent : ce sont d'autres versions.
pub fn clean_title(s: &str) -> String {
    const NOISE: [&str; 11] = ["feat", "ft", "featuring", "official", "officiel", "video", "audio", "lyrics", "remaster", "remastered", "clip"];
    let noisy = |p: &str| p.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(|w| NOISE.contains(&w));
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['(', '[']) {
        let close = if rest[i..].starts_with('(') { ')' } else { ']' };
        let Some(j) = rest[i..].find(close).map(|j| i + j + 1) else { break };
        out.push_str(&rest[..i]);
        if !noisy(&rest[i..j]) {
            out.push_str(&rest[i..j]);
        }
        rest = &rest[j..];
    }
    out.push_str(rest);
    if let Some(i) = out.rfind(" - ").filter(|i| noisy(&out[*i..])) {
        out.truncate(i);
    }
    let low = out.to_ascii_lowercase();
    if let Some(i) = [" feat. ", " feat ", " ft. ", " ft "].iter().filter_map(|p| low.find(p)).min() {
        out.truncate(i);
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() { s.trim().to_string() } else { out }
}

/// Pour comparer : minuscules, sans accents courants ni ponctuation.
pub fn norm(s: &str) -> String {
    let plain: String = s
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'î' | 'ï' | 'í' | 'ì' => Some('i'),
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => Some('o'),
            'ù' | 'û' | 'ü' | 'ú' => Some('u'),
            'ç' => Some('c'),
            'ñ' => Some('n'),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect();
    // Titre fait seulement de signes (« ??? ») : on compare tel quel.
    if plain.is_empty() { s.trim().to_lowercase() } else { plain }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn track(title: &str, artist: &str, d: f64) -> Track {
        Track { title: title.into(), artist: artist.into(), duration: Some(d), ..Default::default() }
    }

    #[test]
    fn titles() {
        assert_eq!(clean_title("Get Lucky (feat. Pharrell Williams)"), "Get Lucky");
        assert_eq!(clean_title("Song [Official Video]"), "Song");
        assert_eq!(clean_title("Heroes - 2017 Remaster"), "Heroes");
        assert_eq!(clean_title("Titre ft. Untel"), "Titre");
        assert_eq!(clean_title("Titre (Remix)"), "Titre (Remix)");
        assert_eq!(clean_title("(I Can't Get No) Satisfaction"), "(I Can't Get No) Satisfaction");
        assert_eq!(clean_title("Été (feat. Zoé"), "Été (feat. Zoé");
    }

    #[test]
    fn lrc() {
        let l = parse_lrc("[ar:Untel]\n[00:10.50] Un\n[00:20.00][01:00.00]Refrain\n[00:15.00]\n");
        assert_eq!(l, vec![(10.5, "Un".into()), (15.0, "".into()), (20.0, "Refrain".into()), (60.0, "Refrain".into())]);
        assert_eq!(line_at(&l, 3.0), None);
        assert_eq!(line_at(&l, 10.5), Some(0));
        assert_eq!(line_at(&l, 999.0), Some(3));
    }

    #[test]
    fn choice() {
        let r = |a: &str, d: f64, sync: Option<&str>, plain: Option<&str>| json!({ "trackName": "Été", "artistName": a, "duration": d, "instrumental": false, "syncedLyrics": sync, "plainLyrics": plain });
        let t = track("Ete (feat. B)", "A & B", 200.0);
        // Un autre artiste ne convient jamais.
        assert_eq!(pick(&[r("Z", 200.0, Some("[00:01.00]x"), None)], &t), Lyrics::NotFound);
        // La version à la bonne durée passe devant.
        let l = [r("A", 240.0, Some("[00:01.00]long"), Some("long")), r("A feat. B", 201.0, Some("[00:01.00]bon"), Some("bon"))];
        assert_eq!(pick(&l, &t), Lyrics::Synced(vec![(1.0, "bon".into())]));
        // Durée trop différente : le texte, sans les temps.
        assert_eq!(pick(&l[..1], &t), Lyrics::Plain(vec!["long".into()]));
        assert_eq!(pick(&[json!({ "trackName": "Été", "artistName": "A", "duration": 200.0, "instrumental": true })], &t), Lyrics::Instrumental);
    }
}
