//! Recherche complète (titres, artistes, albums) pour la page Recherche.
//!
//! SB'Music ne renvoie en pratique que des titres : on en déduit les albums et les artistes, et
//! le catalogue public Deezer (sans compte) complète les artistes et leurs photos.
//! Mêmes règles que `api/SearchExtras.kt` sur Android.

use super::models::*;
use super::{Api, ApiError, R, clean_artist_name, dedup_by, enc, split_artists};
use super::normalize as n;
use crate::genres::{self, Genre, GenrePage};
use crate::home_rows::{self, FoundRelease, Release, Song};
use crate::ready;
use serde_json::Value;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Façons de demander des titres, la forme documentée d'abord. SB'Music répond `{}` à certaines.
const FORMS: [&str; 3] = ["&type=track,artist,album", "&type=track", ""];

const MAX_ARTISTS: usize = 10;
const MAX_ALBUMS: usize = 20;
/// Limites de « Voir toutes les chansons ».
const SEARCH_PAGES: usize = 4;
const ALBUMS_READ: usize = 15;
/// En dessous, un artiste Deezer absent des titres trouvés est ignoré (homonymes, reprises).
const MIN_FANS: u64 = 1000;

#[derive(Clone, Debug)]
pub struct PublicArtist {
    pub name: String,
    pub image: Option<String>,
    pub fans: u64,
}

/// Texte comparable : minuscules, sans accents, ponctuation remplacée par une espace.
pub fn fold(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            '\u{300}'..='\u{36f}' | '\'' | '’' | '.' => {}
            c if c.is_alphanumeric() => out.push(c),
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Le nom contient-il tous les mots cherchés (début de mot, ou texte tel quel) ?
pub fn matches(name: &str, q: &str) -> bool {
    let (name, q) = (fold(name), fold(q));
    if q.is_empty() {
        return false;
    }
    name.contains(&q) || q.split(' ').all(|w| name.split(' ').any(|x| x.starts_with(w)))
}

/// 0 = nom exact, 1 = commence par la recherche, 2 = la contient, 3 = sans rapport direct.
fn rank(name: &str, q: &str) -> u8 {
    let (f, fq) = (fold(name), fold(q));
    if f == fq {
        0
    } else if f.starts_with(&fq) {
        1
    } else if matches(name, q) {
        2
    } else {
        3
    }
}

/// Noms d'artistes d'un titre. Un nom connu qui contient un séparateur reste entier
/// (« Tyler, The Creator »).
fn names_in(artist: &str, known: &[PublicArtist]) -> Vec<String> {
    let whole = clean_artist_name(artist);
    if known.iter().any(|k| fold(&k.name) == fold(&whole)) { vec![whole] } else { split_artists(artist) }
}

/// Artistes : ceux de l'API, puis ceux des titres trouvés, puis le catalogue public.
pub fn artists_for(q: &str, api: &[Artist], tracks: &[Track], public: &[PublicArtist]) -> Vec<Artist> {
    let mut out: Vec<Artist> = api
        .iter()
        .cloned()
        .map(|mut a| {
            if a.id.is_empty() {
                a.id = format!("name:{}", clean_artist_name(&a.name));
            }
            a
        })
        .collect();
    let mut add = |name: String| {
        let key = fold(&name);
        if !key.is_empty() && key != "various artists" && !out.iter().any(|a| fold(&a.name) == key) {
            out.push(Artist { id: format!("name:{name}"), name, image: None });
        }
    };
    let in_tracks: Vec<String> = tracks.iter().flat_map(|t| names_in(&t.artist, public)).collect();
    // Les artistes dont le nom correspond passent avant ceux qui ont seulement un titre trouvé.
    for name in in_tracks.iter().filter(|x| rank(x, q) < 3) {
        add(name.clone());
    }
    for p in public.iter().filter(|p| p.fans >= MIN_FANS && rank(&p.name, q) < 3) {
        add(clean_artist_name(&p.name));
    }
    for name in &in_tracks {
        add(name.clone());
    }
    for a in out.iter_mut().filter(|a| a.image.is_none()) {
        a.image = public.iter().find(|p| fold(&p.name) == fold(&a.name)).and_then(|p| p.image.clone());
    }
    dedup_by(&mut out, |a| a.id.clone());
    out.sort_by_key(|a| rank(&a.name, q)); // tri stable
    out.truncate(MAX_ARTISTS);
    out
}

/// Albums : ceux de l'API, sinon ceux des titres trouvés. Sans id d'album, l'id du titre
/// suffit : `Api::album` retrouve l'album à partir du titre.
pub fn albums_for(q: &str, api: &[Album], tracks: &[Track]) -> Vec<Album> {
    let mut out: Vec<Album> = api.iter().filter(|a| !a.id.is_empty()).cloned().collect();
    if out.is_empty() {
        for t in tracks {
            let Some(title) = t.album.as_deref().filter(|s| !s.trim().is_empty()) else { continue };
            let id = t.album_id.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| t.id.clone());
            let artist = split_artists(&t.artist).into_iter().next().unwrap_or_else(|| t.artist.clone());
            out.push(Album { id, title: title.to_string(), artist: Some(artist), image: t.thumbnail.clone(), ..Default::default() });
        }
        dedup_by(&mut out, |a| (fold(&a.title), fold(a.artist.as_deref().unwrap_or(""))));
        out.sort_by_key(|a| rank(&a.title, q));
    }
    dedup_by(&mut out, |a| a.id.clone());
    out.truncate(MAX_ALBUMS);
    out
}

/// Les titres où joue l'artiste `name` (seul ou avec d'autres).
fn songs_of(name: &str, tracks: &[Track]) -> Vec<Track> {
    tracks.iter().filter(|t| !t.id.is_empty() && plays(&t.artist, name)).cloned().collect()
}

/// L'artiste `name` joue-t-il dans un titre signé `artists` ?
pub fn plays(artists: &str, name: &str) -> bool {
    let me = fold(name);
    fold(artists) == me || split_artists(artists).iter().any(|a| fold(a) == me)
}

/// Artiste à mettre en « Meilleur résultat » : nom exact, ou début du nom de l'artiste du
/// premier titre. Il doit avoir un titre dans les résultats, sinon un homonyme obscur
/// passerait devant le morceau cherché.
pub fn best_artist<'a>(q: &str, r: &'a SearchResults) -> Option<&'a Artist> {
    if r.tracks.is_empty() {
        return r.artists.first();
    }
    let sings = |t: &Track, a: &Artist| {
        fold(&t.artist) == fold(&a.name) || split_artists(&t.artist).iter().any(|x| fold(x) == fold(&a.name))
    };
    r.artists.iter().find(|a| rank(&a.name, q) == 0 && r.tracks.iter().any(|t| sings(t, a))).or_else(|| {
        let long_enough = fold(q).chars().count() >= 3;
        r.artists.iter().find(|a| long_enough && rank(&a.name, q) == 1 && sings(&r.tracks[0], a))
    })
}

impl Api {
    /// Recherche de la page Recherche. `search` reste la réponse brute de SB'Music (les pages
    /// artistes construites par leur nom s'en servent).
    pub fn search_all(&self, q: &str) -> R<SearchResults> {
        let (r, public) = std::thread::scope(|s| {
            let public = s.spawn(|| self.public_artists(q));
            (self.search(q, 50), public.join().unwrap_or_default())
        });
        let mut r = r?;
        r.albums = albums_for(q, &r.albums, &r.tracks);
        r.artists = artists_for(q, &r.artists, &r.tracks, &public);
        // Photos manquantes : une recherche publique par nom, en parallèle.
        std::thread::scope(|s| {
            for a in r.artists.iter_mut().filter(|a| a.image.is_none()) {
                s.spawn(move || a.image = self.artist_photo_by_name(&a.name));
            }
        });
        Ok(r)
    }

    /// Artistes du catalogue public Deezer (tolère les fautes de frappe). Vide en cas d'échec.
    fn public_artists(&self, q: &str) -> Vec<PublicArtist> {
        let url = format!("https://api.deezer.com/search/artist?q={}&limit=10", enc(q));
        let get = || -> Option<Value> { self.http.get(url).timeout(Duration::from_secs(4)).send().ok()?.json().ok() };
        get().map(|v| parse_public(&v)).unwrap_or_default()
    }

    /// Toutes les chansons d'un artiste : celles de sa page d'abord (même ordre), puis la suite de
    /// la recherche sur son nom, puis les titres de ses albums. Appelé seulement quand on déplie
    /// la liste : jusqu'à une vingtaine de requêtes (l'API en accepte 40 par 30 s).
    pub fn all_artist_tracks(&self, page: &ArtistPage) -> Vec<Track> {
        let name = &page.artist.name;
        let mut found = page.top_tracks.clone();
        let mut seen = std::collections::HashSet::new();
        for i in 0..SEARCH_PAGES {
            let path = format!("/search?q={}&type=track&limit=50&offset={}", enc(name), i * 50);
            let Ok(v) = self.get(&path) else { break };
            let tracks = n::search_results(&v).tracks;
            // `offset` n'est pas documenté : s'il est ignoré, la même page revient et on s'arrête.
            let fresh = tracks.iter().filter(|t| seen.insert(t.id.clone())).count();
            found.extend(tracks);
            if fresh == 0 {
                break;
            }
        }
        let mut albums = page.albums.clone();
        if !page.artist.id.starts_with("name:") {
            if let Ok(all) = self.all_pages(&format!("/artists/{}/albums", enc(&page.artist.id)), &["albums"], None) {
                albums.extend(all.iter().map(n::album));
            }
        }
        albums.extend(albums_for("", &[], &songs_of(name, &found)));
        albums.retain(|a| !a.id.is_empty());
        dedup_by(&mut albums, |a| a.id.clone());
        dedup_by(&mut albums, |a| fold(&a.title));
        albums.truncate(ALBUMS_READ);
        for group in albums.chunks(4) {
            let pages: Vec<_> = std::thread::scope(|s| {
                let jobs: Vec<_> = group
                    .iter()
                    .map(|a| {
                        // Album connu par un de ses titres : une seule recherche, au lieu des
                        // quatre requêtes de la page album.
                        let song = found.iter().find(|t| t.id == a.id).cloned();
                        s.spawn(move || match song {
                            Some(t) => self.album_tracks_by_name(&t),
                            None => self.album(&a.id).map(|p| p.tracks).unwrap_or_default(),
                        })
                    })
                    .collect();
                jobs.into_iter().filter_map(|j| j.join().ok()).collect()
            });
            for tracks in pages {
                found.extend(tracks.into_iter().map(|mut t| {
                    // Titres d'album livrés sans artiste : ce sont ceux de l'artiste de la page.
                    if t.artist.trim().is_empty() {
                        t.artist = name.clone();
                    }
                    t
                }));
            }
        }
        let mut out = page.top_tracks.clone();
        out.extend(songs_of(name, &self.hydrate(found)));
        dedup_by(&mut out, |t| t.id.clone());
        dedup_by(&mut out, |t| fold(&t.title));
        by_popularity(out, &self.popular_titles(name))
    }

    /// Titres d'un artiste du plus au moins écouté, d'après le classement public Deezer
    /// (SB'Music ne donne pas de popularité). Vide si l'artiste n'y est pas.
    pub(super) fn popular_titles(&self, name: &str) -> Vec<String> {
        let get = |url: String| -> Option<Value> { self.http.get(url).timeout(Duration::from_secs(3)).send().ok()?.json().ok() };
        let id = get(format!("https://api.deezer.com/search/artist?q={}&limit=10", enc(name))).and_then(|v| public_id(&v, name));
        let top = id.and_then(|id| get(format!("https://api.deezer.com/artist/{id}/top?limit=100")));
        top.map(|v| ranked_titles(&v)).unwrap_or_default()
    }

    /// Titres trouvés pour ces mots, avec la forme qui marche. Tant qu'elle n'est pas connue, une seule
    /// recherche à la fois essaie toutes les formes et les autres l'attendent, pour ménager le quota.
    /// `every` : essayer toutes les formes même si elle est connue.
    fn tracks_named(&self, name: &str, every: bool, urgent: bool) -> R<Vec<Track>> {
        let known = || usize::try_from(self.form.load(Ordering::Relaxed)).ok();
        let _alone = known().is_none().then(|| self.learning.lock().unwrap_or_else(|e| e.into_inner()));
        let every = every || known().is_none();
        let first = known().unwrap_or(0);
        let others = (0..FORMS.len()).filter(|i| every && *i != first);
        for i in std::iter::once(first).chain(others) {
            let v = match self.call_inner(&format!("/search?q={}&limit=50{}", enc(name), FORMS[i]), "GET", None, true, urgent) {
                Ok(v) => v,
                // Seule l'erreur de la première forme compte : les autres peuvent être refusées.
                Err(e) if i == first => return Err(e),
                Err(_) => continue,
            };
            let tracks = n::search_results(&v).tracks;
            if !tracks.is_empty() {
                self.form.store(i as isize, Ordering::Relaxed);
                self.received.fetch_add(tracks.len(), Ordering::Relaxed);
                return Ok(tracks);
            }
        }
        Ok(vec![])
    }

    /// Page d'un style : ses artistes du jour et leurs titres (une recherche SB'Music par artiste).
    pub fn genre(&self, g: &Genre, day: i64) -> R<GenrePage> {
        // Deezer signale ses erreurs (trop de demandes…) par une réponse 200 sans « data » : on redemande une fois.
        let get = |url: String| -> Option<Value> {
            let ask = || self.http.get(&url).timeout(Duration::from_secs(6)).send().ok()?.json::<Value>().ok().filter(|v| v["data"].is_array());
            ask().or_else(|| {
                std::thread::sleep(Duration::from_millis(1500));
                ask()
            })
        };
        let get = &get;
        let found = get(format!("https://api.deezer.com/search/playlist?q={}&limit=25", enc(g.query))).unwrap_or_default();
        let ids = genres::lists_for(&found, g.query);
        let lists: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = ids.iter().map(|id| s.spawn(move || get(format!("https://api.deezer.com/playlist/{id}/tracks?limit=100")))).collect();
            jobs.into_iter().filter_map(|j| j.join().ok().flatten()).map(|v| genres::songs_in(&v)).collect()
        });
        let known: Vec<String> = lists.iter().flatten().map(|s| s.0.clone()).collect();
        let mut names = genres::artists_of(&lists, day);
        if names.is_empty() {
            names = g.usual.iter().map(|a| a.to_string()).collect();
        }
        let names = genres::artists_now(names, self.quota.free());
        let received = AtomicUsize::new(0);
        let read = |raw: &str| -> R<(Artist, Vec<Track>)> {
            let name = clean_artist_name(raw);
            let (v, image) = std::thread::scope(|s| {
                let photo = s.spawn(|| self.artist_photo_by_name(&name));
                (self.tracks_named(&name, false, false), photo.join().ok().flatten())
            });
            let v = v?;
            received.fetch_add(v.len(), Ordering::Relaxed);
            let songs = by_popularity(songs_of(&name, &v), &known);
            Ok((Artist { id: format!("name:{name}"), name, image }, songs))
        };
        let read = &read;
        let found: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = names.iter().map(|name| s.spawn(move || read(name))).collect();
            jobs.into_iter().filter_map(|j| j.join().ok()).collect()
        });
        let (mut artists, mut songs, mut error) = (vec![], vec![], None);
        for r in found {
            match r {
                Ok((a, l)) if !l.is_empty() => {
                    artists.push(a);
                    songs.push(l);
                }
                Ok(_) => {}
                Err(e) => error = Some(e),
            }
        }
        if artists.is_empty() {
            // Aucun titre par artiste : on se contente de ce que SB'Music trouve avec le nom du style.
            let tracks = self.tracks_named(g.query, true, false).unwrap_or_else(|e| {
                error = Some(e);
                vec![]
            });
            received.fetch_add(tracks.len(), Ordering::Relaxed);
            let groups = genres::groups_of(tracks);
            let photos: Vec<_> = std::thread::scope(|s| {
                let jobs: Vec<_> = groups.iter().map(|(name, _)| s.spawn(move || self.artist_photo_by_name(name))).collect();
                jobs.into_iter().map(|j| j.join().ok().flatten()).collect()
            });
            for ((name, l), image) in groups.into_iter().zip(photos) {
                artists.push(Artist { id: format!("name:{name}"), name, image });
                songs.push(l);
            }
        }
        if artists.is_empty() {
            let detail = format!("{} playlists, {} artistes, {} titres reçus, version {}", lists.len(), names.len(), received.into_inner(), crate::config::build_number());
            let message = format!("SB’Music n’a trouvé aucun titre pour ce style. Réessaie plus tard. ({detail})");
            return Err(error.unwrap_or(ApiError { status: 0, message }));
        }
        Ok(GenrePage { artists, tracks: genres::mix_of(songs) })
    }

    fn deezer(&self, path: &str) -> Option<Value> {
        self.http.get(format!("https://api.deezer.com{path}")).timeout(Duration::from_secs(6)).send().ok()?.json().ok()
    }

    /// Dernières sorties de ces artistes, d'après Deezer.
    pub fn releases(&self, names: &[String], day: i64) -> Vec<Release> {
        let lists: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = names
                .iter()
                .map(|raw| {
                    s.spawn(move || {
                        let name = clean_artist_name(raw);
                        let id = public_id(&self.deezer(&format!("/search/artist?q={}&limit=10", enc(&name)))?, &name)?;
                        Some((name, self.deezer(&format!("/artist/{id}/albums?limit=100"))?))
                    })
                })
                .collect();
            jobs.into_iter().filter_map(|j| j.join().ok().flatten()).collect()
        });
        home_rows::releases_of(&lists, day)
    }

    /// Page d'une sortie vue sur l'accueil, connue par son artiste et son titre.
    pub(super) fn release_album(&self, artist: &str, title: &str) -> R<AlbumPage> {
        let look = |q: &str| self.search(q, 50).map(|r| home_rows::find_release(artist, title, &r));
        // Le titre seul peut sortir quand le titre et l'artiste ensemble ne donnent rien.
        let found = match look(&format!("{title} {artist}"))? {
            None => look(title)?,
            found => found,
        };
        let id = match found {
            Some(FoundRelease::Album(a)) => a.id,
            Some(FoundRelease::Track(t)) => t.album_id.filter(|a| !a.is_empty()).unwrap_or(t.id),
            None => return Err(ApiError { status: 0, message: format!("SB’Music n’a pas encore « {title} » de {artist}.") }),
        };
        self.album(&id)
    }

    /// Titres d'une playlist Deezer. Il signale ses erreurs par une réponse sans « data » : on redemande une fois.
    fn list_songs(&self, id: u64, max: usize) -> Vec<Song> {
        let ask = || self.deezer(&format!("/playlist/{id}/tracks?limit=100")).map(|v| home_rows::songs_of(&v, max)).filter(|l| !l.is_empty());
        ask()
            .or_else(|| {
                std::thread::sleep(Duration::from_millis(1500));
                ask()
            })
            .unwrap_or_default()
    }

    pub fn top_songs(&self) -> Vec<Song> {
        self.list_songs(home_rows::TOP_LIST, home_rows::TOP_ALL)
    }

    /// Les titres du jour d'une playlist toute prête.
    pub fn ready_songs(&self, id: &str, day: i64) -> Result<Vec<Song>, String> {
        let (r, order) = ready::ready(id).ok_or("Cette playlist n’existe plus.")?;
        let mut songs = self.list_songs(r.deezer, 100);
        if songs.is_empty() {
            // Playlist supprimée par Deezer : une autre du même nom.
            let found = self.deezer(&format!("/search/playlist?q={}&limit=25", enc(r.name))).unwrap_or_default();
            if let Some(other) = genres::lists_for(&found, r.name).first() {
                songs = self.list_songs(*other, 100);
            }
        }
        if songs.is_empty() {
            return Err("Cette playlist ne répond pas. Réessaie plus tard.".into());
        }
        Ok(ready::ordered(id, order, songs, day))
    }

    /// Ce titre du top sur SB'Music. `urgent` : celui qu'on vient de toucher passe devant les pages.
    pub fn find_song(&self, s: &Song, urgent: bool) -> R<Option<Track>> {
        for q in home_rows::song_queries(s) {
            let found = home_rows::find_song(s, &self.tracks_named(&q, urgent, urgent)?);
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    /// Titres du même album que `t`, trouvés par la recherche (au moins `t`).
    pub(super) fn album_tracks_by_name(&self, t: &Track) -> Vec<Track> {
        let Some(album) = t.album.as_deref().filter(|s| !s.trim().is_empty()) else { return vec![t.clone()] };
        let artist = split_artists(&t.artist).into_iter().next().unwrap_or_default();
        let found = self.search(&format!("{album} {artist}"), 50).map(|r| r.tracks).unwrap_or_default();
        let same = |x: &Track| {
            x.album.as_deref().is_some_and(|a| fold(a) == fold(album)) && split_artists(&x.artist).iter().any(|a| fold(a) == fold(&artist))
        };
        let mut out: Vec<Track> = found.into_iter().filter(same).collect();
        if !out.iter().any(|x| x.id == t.id) {
            out.insert(0, t.clone());
        }
        dedup_by(&mut out, |x| x.id.clone());
        out
    }
}

/// Id Deezer de l'artiste qui porte exactement ce nom (le plus suivi s'il y a des homonymes).
fn public_id(v: &Value, name: &str) -> Option<u64> {
    n::items(v, &["data"])
        .iter()
        .filter(|a| a.get("name").and_then(|x| x.as_str()).is_some_and(|x| fold(x) == fold(name)))
        .max_by_key(|a| a.get("nb_fan").and_then(|x| x.as_u64()).unwrap_or(0))?
        .get("id")?
        .as_u64()
}

/// Titres du classement, triés par `rank` (score de popularité de Deezer).
fn ranked_titles(v: &Value) -> Vec<String> {
    let mut l: Vec<(u64, String)> = n::items(v, &["data"])
        .iter()
        .filter_map(|t| Some((t.get("rank").and_then(|x| x.as_u64()).unwrap_or(0), t.get("title")?.as_str()?.to_string())))
        .collect();
    l.sort_by_key(|x| std::cmp::Reverse(x.0));
    l.into_iter().map(|x| x.1).collect()
}

/// Titre sans la mention des invités, écrite différemment selon les catalogues.
pub fn song_key(title: &str) -> String {
    let lower = title.to_lowercase();
    let cut = ["(feat", "[feat", "(ft", "[ft", "(avec ", "(with ", " feat. ", " feat ", " ft. ", " ft "].iter().filter_map(|m| lower.find(m).map(|i| (i, *m))).min_by_key(|x| x.0);
    let Some((start, mark)) = cut else { return fold(title) };
    // Ce qui suit la parenthèse compte (« Titre (feat. X) [Remix] »).
    let close = if mark.starts_with('(') { Some(')') } else if mark.starts_with('[') { Some(']') } else { None };
    let rest = close.and_then(|c| lower[start..].find(c).map(|i| &lower[start + i + 1..])).unwrap_or("");
    fold(&format!("{} {rest}", &lower[..start]))
}

/// Les titres classés d'abord, du plus au moins populaire ; les autres gardent leur ordre à la suite.
pub fn by_popularity(mut tracks: Vec<Track>, popular: &[String]) -> Vec<Track> {
    let keys: Vec<String> = popular.iter().map(|t| song_key(t)).collect();
    tracks.sort_by_cached_key(|t| {
        let k = song_key(&t.title);
        keys.iter().position(|x| *x == k).unwrap_or(usize::MAX)
    });
    tracks
}

fn parse_public(v: &Value) -> Vec<PublicArtist> {
    n::items(v, &["data"])
        .iter()
        .filter_map(|a| {
            Some(PublicArtist {
                name: a.get("name")?.as_str()?.to_string(),
                image: a.get("picture_xl").and_then(|x| x.as_str()).filter(|u| !u.is_empty() && !u.contains("/artist//")).map(str::to_string),
                fans: a.get("nb_fan").and_then(|x| x.as_u64()).unwrap_or(0),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str, artist: &str, album: &str) -> Track {
        Track { id: id.into(), title: title.into(), artist: artist.into(), album: Some(album.into()), ..Default::default() }
    }
    fn public(name: &str, fans: u64) -> PublicArtist {
        PublicArtist { name: name.into(), image: Some(format!("img:{name}")), fans }
    }
    fn names(l: &[Artist]) -> Vec<&str> {
        l.iter().map(|a| a.name.as_str()).collect()
    }

    #[test]
    fn matching_ignores_accents_and_word_order() {
        assert!(matches("Soirée d'été", "soiree"));
        assert!(matches("Soirée d'été", "dete soi"));
        assert!(matches("Beyoncé", "BEYONCE"));
        assert!(!matches("Rap FR", "rock"));
        assert!(!matches("Rap FR", "  "));
    }

    #[test]
    fn artists_come_from_tracks_and_catalogue() {
        let t = [track("1", "Get Lucky", "Daft Punk & Pharrell Williams", "RAM"), track("2", "Daft", "Autre", "X")];
        let p = [public("Daft Punk", 4_000_000), public("Daft Punk Tribute", 12), public("Daft Hands", 5_000)];
        let a = artists_for("daft", &[], &t, &p);
        assert_eq!(names(&a), ["Daft Punk", "Daft Hands", "Pharrell Williams", "Autre"]);
        assert_eq!(a[0].id, "name:Daft Punk");
        assert_eq!(a[0].image.as_deref(), Some("img:Daft Punk"));
    }

    #[test]
    fn known_name_with_separator_stays_whole() {
        let t = [track("1", "EARFQUAKE", "Tyler, The Creator", "IGOR")];
        assert_eq!(names(&artists_for("tyler", &[], &t, &[public("Tyler, The Creator", 9_000_000)])), ["Tyler, The Creator"]);
    }

    #[test]
    fn albums_come_from_tracks() {
        let t = [track("1", "One More Time", "Daft Punk", "Discovery"), track("2", "Aerodynamic", "Daft Punk", "Discovery"), track("3", "Da Funk", "Daft Punk", "Homework")];
        let a = albums_for("homework", &[], &t);
        assert_eq!(a.iter().map(|a| (a.id.as_str(), a.title.as_str())).collect::<Vec<_>>(), [("3", "Homework"), ("1", "Discovery")]);
        let api = [Album { id: "al".into(), title: "Vrai".into(), ..Default::default() }];
        assert_eq!(albums_for("homework", &api, &t).len(), 1);
    }

    #[test]
    fn best_artist_needs_a_track() {
        let with = |q: &str, artist: &str| {
            let tracks = vec![track("1", "Hello", artist, "25")];
            let artists = artists_for(q, &[], &tracks, &[public("Hello", 2_000), public("Adele", 9_000_000)]);
            let r = SearchResults { tracks, artists, albums: vec![] };
            best_artist(q, &r).map(|a| a.name.clone())
        };
        assert_eq!(with("hello", "Adele"), None);
        assert_eq!(with("adele", "Adele").as_deref(), Some("Adele"));
        assert_eq!(with("ade", "Adele").as_deref(), Some("Adele"));
    }

    #[test]
    fn songs_of_an_artist() {
        let t = [track("1", "A", "Vald & Vladimir Cauchemar", ""), track("2", "B", "Vald", ""), track("3", "C", "VLADIMIR CAUCHEMAR", "")];
        assert_eq!(songs_of("Vladimir Cauchemar", &t).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["1", "3"]);
    }

    #[test]
    fn popularity_order() {
        let v = serde_json::json!({ "data": [
            { "title": "Aulos", "rank": 500 }, { "title": "Élévation (feat. 6ix9ine)", "rank": 900 }, { "title": "Blah [Remix]", "rank": 100 }
        ] });
        let l = ["Inconnu", "Blah (feat. X) [Remix]", "Aulos", "Elevation", "Autre"];
        let tracks = l.iter().enumerate().map(|(i, t)| track(&i.to_string(), t, "V", "")).collect();
        let out = by_popularity(tracks, &ranked_titles(&v));
        assert_eq!(out.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Elevation", "Aulos", "Blah (feat. X) [Remix]", "Inconnu", "Autre"]);
        let a = serde_json::json!({ "data": [{ "id": 1, "name": "Vald", "nb_fan": 3 }, { "id": 2, "name": "VALD", "nb_fan": 9 }, { "id": 3, "name": "Valdo", "nb_fan": 99 }] });
        assert_eq!((public_id(&a, "vald"), public_id(&a, "x")), (Some(2), None));
    }

    #[test]
    fn deezer_reply() {
        let v = serde_json::json!({ "data": [
            { "name": "Ninho", "picture_xl": "https://x/artist/abc/1000.jpg", "nb_fan": 10 },
            { "name": "Vide", "picture_xl": "https://x/artist//1000.jpg" }
        ] });
        let p = parse_public(&v);
        assert_eq!((p[0].fans, p[0].image.is_some(), p[1].image.is_some()), (10, true, false));
    }
}
