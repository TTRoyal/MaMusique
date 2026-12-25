//! La doc SB'Music ne décrit le format de réponse que pour /search. Ces fonctions
//! acceptent plusieurs formes courantes (tableau direct, `{ items }`, `{ tracks }`,
//! champs `title`/`name`, etc.). Si un écran reste vide, c'est ici qu'il faut ajuster.

use super::models::*;
use serde_json::Value;

pub const UNTITLED: &str = "Sans titre";
/// Titre d'un album dont SB'Music ne donne pas le nom.
pub const UNNAMED_ALBUM: &str = "Album";

/// Un texte vide compte comme absent : SB'Music envoie parfois `"title": ""`.
fn get<'a>(o: &'a Value, k: &str) -> Option<&'a Value> {
    o.get(k).filter(|v| !v.is_null() && !v.as_str().is_some_and(|s| s.trim().is_empty()))
}

fn first<'a>(o: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| get(o, k))
}

fn str_of(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn num(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

/// Nom lisible : chaîne, objet {name|title} ou liste (jointe par virgules).
fn name_of(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Array(a) => {
            let s = a.iter().filter_map(|x| name_of(Some(x))).filter(|s| !s.trim().is_empty()).collect::<Vec<_>>().join(", ");
            (!s.is_empty()).then_some(s)
        }
        o @ Value::Object(_) => str_of(first(o, &["name", "title"])),
        _ => None,
    }
}

fn largest(list: &[Value]) -> Option<&Value> {
    let dim = |e: &Value| num(get(e, "width")).unwrap_or(0.0) * num(get(e, "height")).unwrap_or(0.0);
    if list.iter().any(|e| dim(e) > 0.0) {
        list.iter().max_by(|a, b| dim(a).total_cmp(&dim(b)))
    } else {
        list.last()
    }
}

fn image_of(o: &Value) -> Option<String> {
    let img = first(
        o,
        &[
            "image_xl", "cover_xl", "image_large", "cover_large", "thumbnail_large", "cover_big", "artwork_large", "image_big",
            "thumbnail", "image", "cover", "artwork", "picture", "avatar",
        ],
    )
    .or_else(|| get(o, "images").or_else(|| get(o, "thumbnails")).and_then(|v| v.as_array()).and_then(|a| largest(a)))?;
    match img {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Object(_) => str_of(get(img, "url")),
        Value::Array(a) => largest(a).and_then(|x| match x {
            Value::String(s) => Some(s.clone()),
            _ => str_of(get(x, "url")),
        }),
        _ => None,
    }
}

fn id_of(o: &Value) -> String {
    str_of(first(o, &["id", "_id"])).unwrap_or_default()
}

/// Extrait un tableau d'une réponse (tableau direct ou enveloppé).
pub fn items(res: &Value, keys: &[&str]) -> Vec<Value> {
    match res {
        Value::Array(a) => a.clone(),
        Value::Object(_) => {
            for k in keys.iter().chain(["items", "data", "results"].iter()) {
                match get(res, k) {
                    Some(Value::Array(a)) => return a.clone(),
                    Some(v @ Value::Object(_)) => {
                        if let Some(Value::Array(a)) = get(v, "items") {
                            return a.clone();
                        }
                    }
                    _ => {}
                }
            }
            vec![]
        }
        _ => vec![],
    }
}

pub fn unwrap<'a>(res: &'a Value, key: &str) -> &'a Value {
    get(res, key).unwrap_or(res)
}

pub fn search_results(res: &Value) -> SearchResults {
    let mut root = res;
    for k in ["data", "results", "result", "search"] {
        if let Some(inner @ Value::Object(_)) = get(root, k) {
            root = inner;
        }
    }
    let pick = |keys: &[&str]| -> Vec<Value> {
        keys.iter()
            .find_map(|k| get(root, k).map(|v| items(v, &[])).filter(|v| !v.is_empty()))
            .unwrap_or_default()
    };
    let mut tracks: Vec<Track> = pick(&["tracks", "track", "songs"]).iter().map(track).collect();
    let mut artists: Vec<Artist> = pick(&["artists", "artist"]).iter().map(artist).collect();
    let mut albums: Vec<Album> = pick(&["albums", "album"]).iter().map(album).collect();
    if tracks.is_empty() && artists.is_empty() && albums.is_empty() {
        for el in items(root, &["hits"]) {
            let t = str_of(first(&el, &["type", "kind", "object", "_type"])).unwrap_or_else(|| "track".into()).to_lowercase();
            match t.trim_end_matches('s') {
                "artist" => artists.push(artist(&el)),
                "album" => albums.push(album(&el)),
                "track" | "song" => tracks.push(track(&el)),
                _ => {}
            }
        }
    }
    tracks.retain(|t| !t.id.is_empty());
    SearchResults { tracks, artists, albums }
}

pub fn track(raw: &Value) -> Track {
    let o = match first(raw, &["track", "song", "item", "media"]) {
        Some(v @ Value::Object(_)) => v,
        _ => raw,
    };
    let track_id = str_of(first(raw, &["track_id", "trackId", "song_id", "songId"]))
        .or_else(|| get(raw, "track").and_then(|v| v.as_str()).map(str::to_string))
        .or_else(|| str_of(first(o, &["track_id", "trackId"])));
    let mut duration = num(first(o, &["duration", "duration_s"])).or_else(|| num(get(o, "duration_ms")).map(|d| d / 1000.0));
    if let Some(d) = duration {
        if d > 10_000.0 {
            duration = Some(d / 1000.0);
        }
    }
    let album_v = get(o, "album");
    let artist_id = str_of(get(o, "artistId"))
        .or_else(|| get(o, "artist").and_then(|a| str_of(get(a, "id"))))
        .or_else(|| get(o, "artists").and_then(|a| a.as_array()).and_then(|a| a.first()).and_then(|a| str_of(get(a, "id"))));
    Track {
        id: track_id.unwrap_or_else(|| id_of(o)),
        title: name_of(first(o, &["title", "name", "track_name", "trackName"])).unwrap_or_else(|| UNTITLED.into()),
        artist: name_of(first(o, &["artist", "artists", "artist_name", "artistName"])).unwrap_or_default(),
        artist_id,
        album: name_of(album_v),
        album_id: str_of(get(o, "albumId")).or_else(|| album_v.and_then(|a| str_of(get(a, "id")))),
        duration,
        thumbnail: image_of(o).or_else(|| album_v.filter(|a| a.is_object()).and_then(image_of)),
        url: None,
    }
}

pub fn artist(o: &Value) -> Artist {
    Artist { id: id_of(o), name: name_of(first(o, &["name", "title"])).unwrap_or_else(|| "Artiste".into()), image: image_of(o) }
}

pub fn album(o: &Value) -> Album {
    Album {
        id: id_of(o),
        title: name_of(first(o, &["title", "name"])).unwrap_or_else(|| UNNAMED_ALBUM.into()),
        artist: name_of(first(o, &["artist", "artists"])),
        image: image_of(o),
        year: first(o, &["year", "release_date", "releaseDate", "released_at", "date"]).and_then(|v| match v {
            Value::Number(n) => Some(n.to_string()),
            Value::String(s) => Some(s.chars().take(4).collect::<String>()),
            _ => None,
        }).filter(|y| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit())),
        kind: str_of(first(o, &["album_type", "albumType", "type"])).filter(|k| !k.is_empty()),
    }
}

/// Titre affiché d'un album : s'il n'a pas de nom, celui déjà connu à l'ouverture, sinon celui de son seul titre.
pub fn album_title(title: &str, known: Option<&str>, tracks: &[Track]) -> String {
    if title != UNNAMED_ALBUM {
        return title.into();
    }
    let single = if let [t] = tracks { Some(t.title.as_str()) } else { None };
    known.filter(|k| !k.trim().is_empty() && *k != UNNAMED_ALBUM).or(single).unwrap_or(title).into()
}

pub fn playlist(o: &Value) -> Playlist {
    let tracks = get(o, "tracks");
    let count = num(first(o, &["tracks_count", "trackCount"]))
        .or_else(|| tracks.and_then(|t| num(get(t, "total"))))
        .or_else(|| tracks.and_then(|t| t.as_array()).map(|a| a.len() as f64))
        .map(|c| c as u32)
        .filter(|c| *c > 0);
    Playlist { id: id_of(o), name: name_of(first(o, &["name", "title"])).unwrap_or_else(|| "Playlist".into()), image: image_of(o), count }
}

pub fn user(raw: &Value) -> User {
    let u = unwrap(raw, "user");
    User { id: id_of(u), name: name_of(first(u, &["name", "username", "display_name"])).unwrap_or_default(), image: image_of(u) }
}

/// Réponse de /me/tracks/contains : `[true,false]` ou `{ "id": true }`.
pub fn booleans(res: &Value, ids: &[String]) -> Vec<bool> {
    match res {
        Value::Array(a) => a.iter().map(|v| v.as_bool().unwrap_or(false)).collect(),
        Value::Object(_) => ids.iter().map(|id| get(res, id).and_then(|v| v.as_bool()).unwrap_or(false)).collect(),
        _ => ids.iter().map(|_| false).collect(),
    }
}

/// Version haute résolution d'une URL de pochette (motifs de taille des CDN connus).
pub fn hi_res(url: &str) -> String {
    const BIG: &str = "1200";
    let mut u = url.to_string();
    // Google : =w120-h120, =s120
    u = replace_digits(&u, "=w", Some("-h"), &format!("=w{BIG}-h{BIG}"));
    u = replace_digits(&u, "=s", None, &format!("=s{BIG}"));
    for small in ["/default.", "/mqdefault.", "/hqdefault.", "/sddefault."] {
        u = u.replace(small, "/maxresdefault.");
    }
    u = u.replace("ab67616d00004851", "ab67616d0000b273").replace("ab67616d00001e02", "ab67616d0000b273");
    u
}

/// Remplace `prefix<chiffres>[mid<chiffres>]` par `repl` (sans regex).
fn replace_digits(s: &str, prefix: &str, mid: Option<&str>, repl: &str) -> String {
    let Some(i) = s.find(prefix) else { return s.to_string() };
    let rest = &s[i + prefix.len()..];
    let n = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 {
        return s.to_string();
    }
    let mut end = i + prefix.len() + n;
    if let Some(m) = mid {
        let r2 = &s[end..];
        if !r2.starts_with(m) {
            return s.to_string();
        }
        let n2 = r2[m.len()..].chars().take_while(|c| c.is_ascii_digit()).count();
        if n2 == 0 {
            return s.to_string();
        }
        end += m.len() + n2;
    } else if !(s[end..].is_empty() || s[end..].starts_with('-')) {
        return s.to_string();
    }
    format!("{}{}{}", &s[..i], repl, &s[end..])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn empty_titles_count_as_missing() {
        assert_eq!(album(&json!({ "id": "a", "title": "", "name": "GAUCHE DROITE" })).title, "GAUCHE DROITE");
        assert_eq!(album(&json!({ "id": "a", "title": " " })).title, UNNAMED_ALBUM);
        assert_eq!(track(&json!({ "id": "t", "title": "GAUCHE DROITE", "album": "" })).album, None);
        assert_eq!(track(&json!({ "id": "t", "title": "GAUCHE DROITE", "album": { "id": "a", "title": "" } })).album, None);
    }

    #[test]
    fn unnamed_album_keeps_the_known_title() {
        let one = [Track { title: "GAUCHE DROITE".into(), ..Default::default() }];
        assert_eq!(album_title("Pandemonium", Some("Autre"), &one), "Pandemonium");
        assert_eq!(album_title(UNNAMED_ALBUM, Some("Connu"), &one), "Connu");
        assert_eq!(album_title(UNNAMED_ALBUM, Some(""), &one), "GAUCHE DROITE");
        assert_eq!(album_title(UNNAMED_ALBUM, None, &[]), UNNAMED_ALBUM);
    }
}
