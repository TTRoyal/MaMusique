//! Style musical des titres écoutés. SB'Music n'en donne pas : il vient de MusicBrainz (étiquettes
//! mises par ses contributeurs, sur le titre puis sur l'artiste) et du genre d'Apple Music. Chaque
//! réponse est gardée telle quelle en base, donc un titre n'est cherché qu'une fois. Seuls le titre
//! et l'artiste partent d'ici, rien sur le compte.

use crate::{error::Error, Shared};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Adresses des annuaires.
#[derive(Clone)]
pub struct Sources {
    pub musicbrainz: String,
    pub apple: String,
    /// Attente avant chaque question : MusicBrainz en accepte une par seconde, Apple vingt par minute.
    pub pause: (Duration, Duration),
}

impl Default for Sources {
    fn default() -> Self {
        Sources { musicbrainz: "https://musicbrainz.org/ws/2".into(), apple: "https://itunes.apple.com".into(), pause: (Duration::from_millis(1500), Duration::from_millis(3200)) }
    }
}

/// Nom affiché, puis les étiquettes des annuaires qui le désignent.
const STYLES: &[(&str, &[&str])] = &[
    ("Hard techno", &["hard techno", "schranz", "industrial techno"]),
    ("Techno", &["techno", "minimal techno", "detroit techno", "melodic techno", "acid techno", "peak time techno"]),
    ("Hardcore", &["hardcore", "gabber", "happy hardcore", "frenchcore", "hardtek", "hard tek", "hardtekk", "makina", "uptempo hardcore", "hardcore techno"]),
    ("Hardstyle", &["hardstyle", "rawstyle", "euphoric hardstyle"]),
    ("Trance", &["trance", "progressive trance", "uplifting trance", "vocal trance", "psytrance", "hard trance", "tech trance"]),
    ("House", &["house", "deep house", "progressive house", "tech house", "tropical house", "slap house", "future house", "french house", "melodic house", "afro house", "funky house", "bass house"]),
    ("Electro house", &["electro house", "big room", "big room house", "dutch house", "complextro"]),
    ("Dance pop", &["dance-pop", "dance pop", "eurodance", "electropop"]),
    ("Synth-pop", &["synth-pop", "synthpop", "new wave", "synthwave"]),
    ("Hi-NRG", &["hi-nrg", "italo-disco", "euro-disco"]),
    ("Drum and bass", &["drum and bass", "drum & bass", "drum n bass", "liquid funk", "jungle", "jungle/drum'n'bass"]),
    ("Dubstep", &["dubstep", "brostep", "riddim"]),
    ("Future bass", &["future bass", "trap edm"]),
    ("Downtempo", &["downtempo", "trip hop", "trip-hop", "chillout", "chill out", "lo-fi"]),
    ("Ambient", &["ambient", "drone"]),
    ("Rap", &["hip hop", "hip-hop", "hip-hop/rap", "rap", "rap/hip hop", "french hip hop", "rap français", "trap", "drill", "cloud rap", "boom bap", "conscious hip hop", "pop rap", "french rap"]),
    ("R&B", &["r&b", "rnb", "r&b/soul", "contemporary r&b", "alternative r&b"]),
    ("Soul", &["soul", "neo soul", "motown"]),
    ("Funk", &["funk", "funk rock"]),
    ("Disco", &["disco", "nu disco", "nu-disco"]),
    ("Jazz", &["jazz", "smooth jazz", "bebop", "swing"]),
    ("Blues", &["blues", "blues rock"]),
    ("Reggae", &["reggae", "dub", "ska", "roots reggae"]),
    ("Dancehall", &["dancehall", "shatta", "zouk"]),
    ("Afro", &["afrobeats", "afrobeat", "afropop", "afro-pop", "african", "amapiano", "worldwide/african"]),
    ("Reggaeton", &["reggaeton", "latin urban", "urbano latino"]),
    ("Latino", &["latin", "latin pop", "pop latino", "salsa", "bachata"]),
    ("Variété française", &["chanson", "chanson française", "french pop", "variété française", "nouvelle chanson"]),
    ("K-pop", &["k-pop", "j-pop"]),
    ("Metal", &["metal", "heavy metal", "death metal", "black metal", "metalcore", "nu metal"]),
    ("Punk", &["punk", "punk rock", "pop punk", "post-punk"]),
    ("Post-rock", &["post-rock", "shoegaze", "dream pop"]),
    ("Indie", &["indie", "indie rock", "indie pop", "indietronica"]),
    ("Rock", &["rock", "alternative rock", "hard rock", "classic rock", "pop rock", "soft rock"]),
    ("Folk", &["folk", "singer/songwriter", "singer-songwriter", "indie folk"]),
    ("Country", &["country", "americana"]),
    ("Classique", &["classical", "opera", "modern classical", "orchestral"]),
    ("Musique de film", &["soundtrack", "film score", "score"]),
];
/// Trop larges pour dire un goût : servent seulement quand rien de plus précis n'est connu.
const BROAD: &[(&str, &[&str])] = &[
    ("Dance", &["dance", "edm", "club", "electronic dance music"]),
    ("Électro", &["electronic", "electronica", "electro", "elektro"]),
    ("Pop", &["pop"]),
    ("Alternatif", &["alternative"]),
];

/// Un style précis et celui dont il fait partie : cités ensemble, ils disent la même chose.
const WITHIN: &[(&str, &str)] = &[("Hard techno", "Techno"), ("Indie", "Rock"), ("Post-rock", "Rock"), ("Punk", "Rock"), ("Metal", "Rock")];

/// Styles rangés avec un plus large sur la page de recherche des apps, qui n'en montre que douze.
const NEAR: &[(&str, &str)] = &[("Electro house", "House"), ("Indie", "Rock"), ("Post-rock", "Rock"), ("Punk", "Rock"), ("Metal", "Rock")];
pub fn wide(style: &'static str) -> &'static str {
    NEAR.iter().find(|n| n.0 == style).map_or(style, |n| n.1)
}

/// Un titre de ce style est aussi de ceux-ci : couper la techno coupe la hard techno.
fn with_wider(style: &'static str) -> impl Iterator<Item = &'static str> {
    [style].into_iter().chain(WITHIN.iter().filter(move |w| w.0 == style).map(|w| w.1))
}

/// Tous les styles, ceux de `first` devant.
pub fn all(first: Vec<&'static str>) -> Vec<&'static str> {
    let rest = STYLES.iter().chain(BROAD).map(|s| s.0).filter(|s| !first.contains(s)).collect::<Vec<_>>();
    first.into_iter().chain(rest).collect()
}

fn named(list: &[(&'static str, &[&str])], tag: &str) -> Option<&'static str> {
    let tag = tag.trim().to_lowercase();
    list.iter().find(|s| s.1.contains(&tag.as_str())).map(|s| s.0)
}

/// Les deux styles les plus cités au plus, avec leur part. Il en faut au moins `votes`.
fn picked(tags: &Value, list: &[(&'static str, &[&str])], votes: f64) -> Vec<(&'static str, f64)> {
    let mut n: HashMap<&'static str, f64> = HashMap::new();
    for (tag, count) in tags.as_object().into_iter().flatten() {
        if let (Some(s), Some(c)) = (named(list, tag), count.as_f64().filter(|c| *c > 0.0)) {
            *n.entry(s).or_default() += c;
        }
    }
    for (fine, wide) in WITHIN {
        if let (Some(&f), Some(&w)) = (n.get(fine), n.get(wide)) {
            if f * 2.0 >= w {
                n.remove(wide);
                n.insert(fine, f + w);
            }
        }
    }
    let mut n: Vec<_> = n.into_iter().collect();
    n.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
    let best = n.first().map_or(0.0, |s| s.1);
    if best < votes {
        return vec![];
    }
    n.truncate(2);
    n.retain(|s| s.1 * 2.0 >= best);
    let sum: f64 = n.iter().map(|s| s.1).sum();
    n.into_iter().map(|(s, c)| (s, c / sum)).collect()
}

/// Le titre sans ses « (feat. …) », « [Radio Edit] »… : une seule recherche pour toutes ses versions.
fn plain(title: &str) -> String {
    let (mut out, mut depth) = (String::new(), 0);
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if out.is_empty() { title.trim().to_lowercase() } else { out }
}

fn title_key(title: &str, artist: &str) -> String {
    format!("{}|{artist}", plain(title))
}

const TITLE: &str = "titre";
const ARTIST: &str = "artiste";
const APPLE: &str = "apple";

/// Ce que les annuaires ont répondu jusqu'ici.
#[derive(Default)]
pub struct Styles(HashMap<(String, String), Value>);

impl Styles {
    pub async fn read(db: &deadpool_postgres::Client) -> Result<Styles, tokio_postgres::Error> {
        // Une fiche vide est redemandée au bout d'un mois : les annuaires se remplissent.
        let rows = db.query("SELECT source, name, tags FROM styles WHERE tags <> '{}' OR at > now() - interval '30 days'", &[]).await?;
        Ok(Styles(rows.iter().map(|r| ((r.get(0), r.get(1)), r.get(2))).collect()))
    }

    fn get(&self, source: &str, name: &str) -> Option<&Value> {
        self.0.get(&(source.to_string(), name.to_string()))
    }

    /// Les styles d'un titre et leur part. `artists` : ses artistes en minuscules, le principal d'abord.
    pub fn of(&self, title: &str, artists: &[&str]) -> Vec<(&'static str, f64)> {
        let Some(first) = artists.first() else { return vec![] };
        let key = title_key(title, first);
        let pick = |source, name: &str, list, votes| self.get(source, name).map_or(vec![], |t| picked(t, list, votes));
        // Une seule voix sur un titre est trop souvent une erreur.
        let sure = [(TITLE, key.as_str(), 2.0), (APPLE, &key, 1.0)].into_iter().chain(artists.iter().map(|a| (ARTIST, *a, 1.0)));
        let broad = [(APPLE, key.as_str()), (TITLE, &key), (ARTIST, first)];
        let mut found = sure.map(|(s, n, v)| pick(s, n, STYLES, v)).chain(broad.into_iter().map(|(s, n)| pick(s, n, BROAD, 1.0)));
        let best = found.find(|p| !p.is_empty());
        drop(found);
        best.unwrap_or_default()
    }

    /// Les styles d'un titre, pour savoir s'il passe quand certains sont coupés ; `None` : pas encore cherché.
    pub fn names(&self, title: &str, artists: &[&str]) -> Option<Vec<&'static str>> {
        let mut found: Vec<&str> = self.of(title, artists).into_iter().flat_map(|s| with_wider(s.0)).collect();
        found.dedup();
        (!found.is_empty() || artists.first().is_none_or(|a| !self.unasked(a))).then_some(found)
    }

    /// Les étiquettes de cet artiste n'ont jamais été demandées.
    pub fn unasked(&self, artist: &str) -> bool {
        self.get(ARTIST, artist).is_none()
    }

    /// La prochaine question à poser pour ce titre, s'il en reste une utile.
    fn missing(&self, title: &str, artist: &str) -> Option<(&'static str, String)> {
        let key = title_key(title, artist);
        for (source, name, votes) in [(TITLE, key.as_str(), 2.0), (APPLE, &key, 1.0), (ARTIST, artist, 1.0)] {
            match self.get(source, name) {
                None => return Some((source, name.to_string())),
                Some(t) if !picked(t, STYLES, votes).is_empty() => return None,
                _ => {}
            }
        }
        None
    }

    #[cfg(test)]
    pub fn test(rows: &[(&str, &str, Value)]) -> Styles {
        Styles(rows.iter().map(|(s, n, t)| ((s.to_string(), n.to_string()), t.clone())).collect())
    }
}

/* ---------- Recherche ---------- */

/// Cherche en fond le style des titres nouveaux, au démarrage puis à chaque écoute reçue.
pub async fn run(app: Shared) {
    loop {
        // Annuaire injoignable : on réessaie plus tard, le bilan se passe de ces styles d'ici là.
        let wait = match pass(&app).await {
            Ok(()) => Duration::from_secs(6 * 3600),
            Err(e) => {
                tracing::warn!("styles : {e}");
                Duration::from_secs(600)
            }
        };
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = app.heard.notified() => {}
        }
    }
}

async fn pass(app: &Shared) -> Result<(), String> {
    let lost = |e: Error| e.1.to_string();
    let (mut known, titles) = {
        let db = app.pool.get().await.map_err(|e| lost(e.into()))?;
        let rows = db
            .query(
                "SELECT DISTINCT data->'track'->>'title', data->'track'->>'artist' FROM events
                 WHERE data->>'type' = 'listen' AND jsonb_typeof(data->'track'->'title') = 'string' AND jsonb_typeof(data->'track'->'artist') = 'string'",
                &[],
            )
            .await
            .map_err(|e| lost(e.into()))?;
        let titles: HashSet<(String, String)> = rows.iter().filter_map(|r| Some((plain(r.get(0)), crate::bilan::artists_of(r.get(1)).first()?.1.clone()))).collect();
        (Styles::read(&db).await.map_err(|e| lost(e.into()))?, titles)
    };
    let mut failed = 0;
    for (title, artist) in titles {
        while let Some((source, name)) = known.missing(&title, &artist) {
            let tags = match ask(app, source, &title, &artist).await {
                Ok(tags) => tags,
                Err(e) => {
                    failed += 1;
                    if failed >= 5 {
                        return Err(e);
                    }
                    break;
                }
            };
            let db = app.pool.get().await.map_err(|e| lost(e.into()))?;
            keep(&db, source, &name, &tags).await?;
            known.0.insert((source.into(), name), tags);
        }
    }
    if failed > 0 { Err(format!("{failed} recherches à refaire")) } else { Ok(()) }
}

async fn ask(app: &Shared, source: &str, title: &str, artist: &str) -> Result<Value, String> {
    Ok(match source {
        TITLE => {
            let v = musicbrainz(app, "recording", 25, format!("recording:{} AND artist:{}", quoted(title), quoted(artist))).await?;
            added(v["recordings"].as_array().into_iter().flatten().filter(|r| r["title"].as_str().is_some_and(|t| plain(t) == title)))
        }
        ARTIST => artist_tags(&musicbrainz(app, "artist", 3, format!("artist:{}", quoted(artist))).await?, artist).unwrap_or(json!({})),
        _ => {
            let query = [("entity", "song".into()), ("country", "FR".into()), ("lang", "en_us".into()), ("limit", "10".into()), ("term", format!("{artist} {title}"))];
            apple(&fetch(app, &format!("{}/search", app.styles.apple), &query, app.styles.pause.1, None).await?, title, artist)
        }
    })
}

/// Combien d'artistes par question, et combien de fiches en retour : chaque nom a plusieurs homonymes.
const TOGETHER: usize = 10;
const ANSWERS: usize = 100;

/// Étiquettes de plusieurs artistes, en minuscules, avec le moins de questions possible.
pub async fn find_artists(app: &Shared, names: &[String]) -> Result<(), String> {
    for some in names.chunks(TOGETHER) {
        let list: Vec<String> = some.iter().map(|n| quoted(n)).collect();
        let v = musicbrainz(app, "artist", ANSWERS, format!("artist:({})", list.join(" OR "))).await?;
        // Réponse coupée : un artiste absent n'est pas forcément inconnu, on le redemandera.
        let whole = v["count"].as_u64().is_some_and(|n| n <= ANSWERS as u64);
        let db = app.pool.get().await.map_err(|e| Error::from(e).1.to_string())?;
        for name in some {
            let Some(tags) = artist_tags(&v, name).or(whole.then(|| json!({}))) else { continue };
            keep(&db, ARTIST, name, &tags).await?;
        }
    }
    Ok(())
}

async fn keep(db: &deadpool_postgres::Client, source: &str, name: &str, tags: &Value) -> Result<(), String> {
    db.execute("INSERT INTO styles (source, name, tags) VALUES ($1, $2, $3) ON CONFLICT (source, name) DO UPDATE SET tags = $3, at = now()", &[&source, &name, tags])
        .await
        .map_err(|e| Error::from(e).1.to_string())?;
    Ok(())
}

fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

async fn musicbrainz(app: &Shared, what: &str, limit: usize, query: String) -> Result<Value, String> {
    let query = [("fmt", "json".into()), ("limit", limit.to_string()), ("query", query)];
    fetch(app, &format!("{}/{what}", app.styles.musicbrainz), &query, app.styles.pause.0, Some(&app.asking)).await
}

/// `turn` : verrou des annuaires qui n'acceptent qu'une question à la fois.
async fn fetch(app: &Shared, url: &str, query: &[(&str, String)], pause: Duration, turn: Option<&tokio::sync::Mutex<()>>) -> Result<Value, String> {
    let mut tries = 1;
    let res = loop {
        tokio::time::sleep(pause * (tries - 1)).await;
        let held = match turn {
            Some(t) => Some(t.lock().await),
            None => None,
        };
        tokio::time::sleep(pause).await;
        let res = app.http.get(url).query(query).header("user-agent", "music-listening-stats/1.0").send().await.map_err(|e| e.without_url().to_string())?;
        drop(held);
        // MusicBrainz répond souvent « occupé, réessaie dans une seconde » : on insiste, de moins en moins vite.
        match res.status() {
            s if s.is_success() => break res,
            reqwest::StatusCode::SERVICE_UNAVAILABLE | reqwest::StatusCode::TOO_MANY_REQUESTS if tries < 6 => tries += 1,
            s => return Err(format!("réponse {s}")),
        }
    };
    res.json().await.map_err(|e| e.without_url().to_string())
}

/// La première fiche au nom exact : MusicBrainz range les homonymes du plus au moins connu.
fn artist_tags(v: &Value, artist: &str) -> Option<Value> {
    let same = v["artists"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.to_lowercase() == artist))?;
    Some(added([same].into_iter()))
}

/// Étiquettes de plusieurs fiches, leurs voix ajoutées.
fn added<'a>(items: impl Iterator<Item = &'a Value>) -> Value {
    let mut n: HashMap<String, i64> = HashMap::new();
    for t in items.flat_map(|i| i["tags"].as_array().into_iter().flatten()) {
        if let (Some(name), Some(c)) = (t["name"].as_str().filter(|n| n.len() < 40 && !n.contains('\0')), t["count"].as_i64()) {
            *n.entry(name.to_lowercase()).or_default() += c;
        }
    }
    json!(n)
}

fn apple(v: &Value, title: &str, artist: &str) -> Value {
    let same = |r: &&Value| {
        r["trackName"].as_str().is_some_and(|t| plain(t) == title) && r["artistName"].as_str().is_some_and(|a| a.to_lowercase().contains(artist))
    };
    let genre = v["results"].as_array().into_iter().flatten().find(same).and_then(|r| r["primaryGenreName"].as_str());
    genre.map_or(json!({}), |g| json!({ g.to_lowercase(): 1 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn du_plus_precis_au_plus_large() {
        let s = Styles::test(&[
            (TITLE, "adagio for strings|tiësto", json!({ "trance": 5, "electronic": 4, "techno": 2, "progressive trance": 2, "house": 1 })),
            (TITLE, "innerbloom|rüfüs", json!({ "dancehall": 1, "party": 1 })),
            (APPLE, "innerbloom|rüfüs", json!({ "dance": 1 })),
            (APPLE, "tovatek|schlass", json!({ "hardcore": 1 })),
            (ARTIST, "schlass", json!({ "hip hop": 1 })),
            (APPLE, "animals|martin garrix", json!({ "dance": 1 })),
            (ARTIST, "martin garrix", json!({ "electro house": 4, "edm": 4, "big room house": 3, "dance-pop": 2, "festival progressive house": 2 })),
        ]);
        assert_eq!(s.of("Adagio For Strings (Radio Edit)", &["tiësto"]), [("Trance", 1.0)]);
        assert_eq!(s.of("Innerbloom", &["rüfüs"]), [("Dance", 1.0)]); // une voix isolée ne suffit pas
        assert_eq!(s.of("Tovatek (OMNI remix)", &["schlass"]), [("Hardcore", 1.0)]);
        assert_eq!(s.of("Animals", &["martin garrix"]), [("Electro house", 1.0)]);
        assert_eq!(s.of("Autre", &["inconnu", "schlass"]), [("Rap", 1.0)]);
        assert!(s.of("Autre", &["inconnu"]).is_empty());
        // Ne cherche plus loin que si le titre n'a encore rien de précis.
        assert_eq!(s.missing("adagio for strings", "tiësto"), None);
        assert_eq!(s.missing("innerbloom", "rüfüs"), Some((ARTIST, "rüfüs".into())));
        assert_eq!(s.missing("autre", "inconnu"), Some((TITLE, "autre|inconnu".into())));
    }

    #[test]
    fn styles_a_couper() {
        let s = Styles::test(&[(ARTIST, "fort", json!({ "hard techno": 3, "techno": 1 })), (ARTIST, "sans étiquette", json!({}))]);
        assert_eq!(s.names("Titre", &["fort"]), Some(vec!["Hard techno", "Techno"]));
        assert_eq!(s.names("Titre", &["sans étiquette"]), Some(vec![]));
        assert_eq!(s.names("Titre", &["jamais cherché"]), None);
        let list = all(vec!["Trance", "Pop"]);
        assert_eq!((&list[..3], list.len()), (&["Trance", "Pop", "Hard techno"][..], STYLES.len() + BROAD.len()));
    }

    #[test]
    fn deux_styles_a_egalite() {
        let p = picked(&json!({ "hi-nrg": 4, "synthpop": 2, "synth-pop": 2, "rock": 1 }), STYLES, 2.0);
        assert_eq!(p, [("Hi-NRG", 0.5), ("Synth-pop", 0.5)]);
        // « techno » et « hard techno » ne font qu'un.
        assert_eq!(picked(&json!({ "techno": 1, "hard techno": 1 }), STYLES, 1.0), [("Hard techno", 1.0)]);
    }

    #[test]
    fn titre_sans_ses_mentions() {
        assert_eq!(plain("Euphoric Night (feat. Lucie Hart) [Radio Edit]"), "euphoric night");
        assert_eq!(plain("(G)rave"), "rave");
        assert_eq!(plain("(Intro)"), "(intro)");
    }

    #[test]
    fn genre_d_apple_du_bon_titre() {
        let v = json!({ "results": [
            { "artistName": "Rascal Flatts", "trackName": "Life Is a Highway", "primaryGenreName": "Soundtrack" },
            { "artistName": "Onlynumbers & TOZA", "trackName": "One Last Moment (Extended)", "primaryGenreName": "Hardcore" },
        ] });
        assert_eq!(apple(&v, "one last moment", "onlynumbers"), json!({ "hardcore": 1 }));
        assert_eq!(apple(&v, "only you", "onlynumbers"), json!({}));
    }
}
