//! Algorithme de recommandation, sans réseau. Même calcul que app/…/reco/Reco.kt :
//! toute modification ici doit être reportée là-bas.

use crate::api::models::{Artist, Track};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// Part de découvertes (titres jamais écoutés) dans le mix et la suite automatique. Le reste : valeurs sûres.
pub const DISCOVERY_SHARE: f64 = 0.30;
pub const MIX_SIZE: usize = 30;
pub const RADIO_SIZE: usize = 10;
pub const WEEKLY_SIZE: usize = 25;
/// En dessous, une playlist de la semaine n'est pas proposée.
const WEEKLY_MIN: usize = 10;
pub const MAX_PER_ARTIST: usize = 3;
/// Une écoute compte moitié moins au bout de ce nombre de jours.
const HALF_LIFE_DAYS: f64 = 30.0;
/// Une découverte proposée ne revient pas avant ce délai ; une valeur sûre est seulement repoussée.
pub const DISCOVERY_REST_DAYS: i64 = 7;
const FAMILIAR_REST_DAYS: i64 = 3;
/// Un titre aimé pas entendu depuis ce délai est un « titre oublié » à ressortir.
const FORGOTTEN_DAYS: f64 = 21.0;

/// Done : écouté jusqu'au bout ; Skip : bouton suivant ; Stop : autre titre ou autre liste choisie.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    Done,
    Skip,
    Stop,
}

#[derive(Clone, Debug)]
pub struct Listen {
    pub track: Track,
    /// Heure (ms).
    pub at: i64,
    pub played: f64,
    pub duration: f64,
    pub end: End,
}

impl Listen {
    fn ratio(&self) -> f64 {
        if self.duration > 0.0 {
            (self.played / self.duration).clamp(0.0, 1.0)
        } else if self.end == End::Done {
            1.0
        } else {
            0.0
        }
    }

    /// Passé dans les 30 premières secondes.
    pub fn early_skip(&self) -> bool {
        self.end == End::Skip && self.played < 30.0 && self.ratio() < 0.5
    }

    /// Ce que l'écoute dit de tes goûts : de -1 (passé vite) à 1 (écouté en entier).
    pub fn weight(&self) -> f64 {
        let r = self.ratio();
        if r >= 0.8 || (self.end == End::Done && r >= 0.5) {
            1.0
        } else if self.early_skip() {
            // Moins de 3 s : tu cherchais sans doute un autre titre, ça compte peu.
            if self.played < 3.0 { -0.3 } else { -1.0 }
        } else if r < 0.3 {
            0.0
        } else {
            0.6 * r
        }
    }
}

fn artists_of(t: &Track) -> Vec<String> {
    let v = crate::api::split_artists(&t.artist);
    if v.is_empty() { vec![t.artist.clone()] } else { v }
}

/// Artiste principal d'un titre, pour comparer.
pub fn main_artist(t: &Track) -> String {
    artists_of(t)[0].to_lowercase()
}

/// Hasard stable : même graine et même id, même valeur entre 0 et 1 sur les deux apps.
pub fn noise(seed: &str, id: &str) -> f64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325; // FNV-1a 64
    for b in format!("{seed}:{id}").bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    h = (h ^ (h >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn desc(a: f64, b: f64) -> Ordering {
    b.partial_cmp(&a).unwrap_or(Ordering::Equal)
}

#[derive(Default)]
pub struct Tastes<'a> {
    pub listens: &'a [Listen],
    pub disliked: HashSet<String>,
    pub disliked_tracks: &'a [Track],
    pub liked: &'a [Track],
    pub top: &'a [Track],
    pub top_artists: &'a [Artist],
    pub recent: &'a [Track],
    pub now: i64,
}

/// Tes goûts, calculés à partir des écoutes, des likes, des tops et des « Je n'aime pas ».
pub struct Profile {
    pub known: Vec<Track>,
    known_ids: HashSet<String>,
    disliked: HashSet<String>,
    raw_track: HashMap<String, f64>,
    raw_artist: HashMap<String, f64>,
    heard: HashMap<String, i64>,
    now: i64,
}

impl Profile {
    pub fn new(t: Tastes) -> Self {
        let mut p = Profile {
            known: vec![],
            known_ids: HashSet::new(),
            disliked: t.disliked,
            raw_track: HashMap::new(),
            raw_artist: HashMap::new(),
            heard: HashMap::new(),
            now: t.now,
        };
        for l in t.listens {
            let w = l.weight() * 0.5f64.powf(p.days(l.at).max(0.0) / HALF_LIFE_DAYS);
            p.track(&l.track, w);
            p.artists(&l.track, w);
            let h = p.heard.entry(l.track.id.clone()).or_insert(0);
            *h = l.at.max(*h);
        }
        let mut likes: HashMap<String, u32> = HashMap::new();
        for x in t.liked {
            p.track(x, 1.2);
            // Au-delà de 6 likes, un artiste ne prend pas plus de poids.
            let n = likes.entry(main_artist(x)).or_insert(0);
            *n += 1;
            if *n <= 6 {
                p.artists(x, 0.5);
            }
        }
        for x in t.top {
            p.track(x, 1.0);
            p.artists(x, 0.3);
        }
        for x in t.recent {
            p.track(x, 0.2);
            p.artists(x, 0.2);
        }
        for (i, a) in t.top_artists.iter().enumerate() {
            p.artist(&a.name, 1.5 - i as f64 / t.top_artists.len() as f64);
        }
        for x in t.disliked_tracks.iter().filter(|x| !x.artist.is_empty()) {
            p.artists(x, -1.5);
        }
        p
    }

    fn days(&self, at: i64) -> f64 {
        (self.now - at) as f64 / 86_400_000.0
    }

    fn track(&mut self, t: &Track, w: f64) {
        if t.id.is_empty() {
            return;
        }
        if self.known_ids.insert(t.id.clone()) {
            self.known.push(t.clone());
        }
        *self.raw_track.entry(t.id.clone()).or_insert(0.0) += w;
    }

    fn artist(&mut self, name: &str, w: f64) {
        *self.raw_artist.entry(name.to_lowercase()).or_insert(0.0) += w;
    }

    fn artists(&mut self, t: &Track, w: f64) {
        for a in artists_of(t) {
            self.artist(&a, w);
        }
    }

    pub fn is_known(&self, id: &str) -> bool {
        self.known_ids.contains(id)
    }

    pub fn track_score(&self, id: &str) -> f64 {
        (self.raw_track.get(id).copied().unwrap_or(0.0) / 2.0).tanh()
    }

    pub fn artist_score(&self, t: &Track) -> f64 {
        (self.raw_artist.get(&main_artist(t)).copied().unwrap_or(0.0) / 4.0).tanh()
    }

    /// Jamais proposé : « Je n'aime pas », titre passé trop souvent, artiste rejeté.
    pub fn rejected(&self, t: &Track) -> bool {
        t.id.is_empty() || self.disliked.contains(&t.id) || self.track_score(&t.id) < -0.3 || self.artist_score(t) < -0.5
    }

    /// Note d'un candidat. `prior` : confiance dans la source (proximité avec le point de départ).
    fn score(&self, t: &Track, prior: f64, seed: &str) -> f64 {
        let mut s = prior + 0.5 * self.artist_score(t) + 0.35 * noise(seed, &t.id);
        if self.is_known(&t.id) {
            let ts = self.track_score(&t.id);
            s += ts;
            let d = self.heard.get(&t.id).map(|at| self.days(*at));
            if ts > 0.3 && d.is_none_or(|d| d > FORGOTTEN_DAYS) {
                s += 0.25;
            }
            match d {
                Some(d) if d < 1.0 => s -= 0.6,
                Some(d) if d < 3.0 => s -= 0.3,
                _ => {}
            }
        }
        s
    }

    /// Aimé et pas entendu depuis longtemps.
    fn forgotten(&self, t: &Track) -> bool {
        self.track_score(&t.id) > 0.3 && self.heard.get(&t.id).is_none_or(|at| self.days(*at) > FORGOTTEN_DAYS)
    }

    /// Titres dont partir pour demander des recommandations : les mieux notés, avec un tirage selon `seed`.
    pub fn seeds(&self, n: usize, seed: &str, avoid: &HashSet<String>) -> Vec<Track> {
        let mut v: Vec<(f64, &Track)> = self
            .known
            .iter()
            .filter(|t| !self.rejected(t) && self.track_score(&t.id) > 0.0 && !avoid.contains(&main_artist(t)))
            .map(|t| (self.track_score(&t.id) + 0.8 * noise(seed, &t.id), t))
            .collect();
        v.sort_by(|a, b| desc(a.0, b.0).then_with(|| a.1.id.cmp(&b.1.id)));
        v.into_iter().take(n).map(|(_, t)| t.clone()).collect()
    }
}

pub struct Candidate {
    pub track: Track,
    pub prior: f64,
}

pub fn candidates(tracks: &[Track], prior: f64) -> impl Iterator<Item = Candidate> + '_ {
    tracks.iter().map(move |t| Candidate { track: t.clone(), prior })
}

#[derive(Default)]
pub struct Rules {
    pub size: usize,
    pub share: f64,
    /// Il y a combien de jours chaque titre a été proposé.
    pub proposed: HashMap<String, i64>,
    pub exclude: HashSet<String>,
    pub avoid_artists: HashSet<String>,
    /// Artiste du titre d'avant.
    pub previous: Option<String>,
}

struct Ranked {
    t: Track,
    artist: String,
    score: f64,
}

/// Choisit `size` titres : dosage découvertes / valeurs sûres, jamais deux fois de suite le même
/// artiste, au plus MAX_PER_ARTIST titres par artiste tant qu'il y a du choix.
pub fn compose(p: &Profile, cands: Vec<Candidate>, seed: &str, rules: &Rules) -> Vec<Track> {
    let mut best: HashMap<String, Candidate> = HashMap::new();
    for c in cands {
        if best.get(&c.track.id).is_none_or(|b| b.prior < c.prior) {
            best.insert(c.track.id.clone(), c);
        }
    }
    let ago = |id: &str| rules.proposed.get(id).copied().unwrap_or(99);
    let mut ranked: Vec<Ranked> = best
        .into_values()
        .map(|c| (main_artist(&c.track), c))
        .filter(|(a, c)| !p.rejected(&c.track) && !rules.exclude.contains(&c.track.id) && !rules.avoid_artists.contains(a))
        .map(|(artist, c)| {
            let rest = p.is_known(&c.track.id) && ago(&c.track.id) < FAMILIAR_REST_DAYS;
            Ranked { score: p.score(&c.track, c.prior, seed) - if rest { 1.5 } else { 0.0 }, artist, t: c.track }
        })
        .collect();
    ranked.sort_by(|a, b| desc(a.score, b.score).then_with(|| a.t.id.cmp(&b.t.id)));
    // Le même morceau existe souvent sous plusieurs ids (single, album…).
    let mut names = HashSet::new();
    ranked.retain(|r| names.insert(format!("{}|{}", r.t.title.to_lowercase(), r.artist)));
    let (familiar, unknown): (Vec<_>, Vec<_>) = ranked.into_iter().partition(|r| p.is_known(&r.t.id));
    let (stale, discovery): (Vec<_>, Vec<_>) = unknown.into_iter().partition(|r| ago(&r.t.id) < DISCOVERY_REST_DAYS);

    let mut out: Vec<Track> = vec![];
    let mut used: HashSet<&str> = HashSet::new();
    let mut count: HashMap<&str, usize> = HashMap::new();
    let mut last = rules.previous.clone();
    while out.len() < rules.size {
        let i = out.len() as f64;
        let wants_new = ((i + 1.0) * rules.share + 1e-9).floor() > (i * rules.share + 1e-9).floor();
        let order = if wants_new { [&discovery, &familiar, &stale] } else { [&familiar, &discovery, &stale] };
        let pick = |max: usize, adjacent: bool| {
            order.iter().flat_map(|l| l.iter()).find(|r| {
                !used.contains(r.t.id.as_str())
                    && (adjacent || Some(&r.artist) != last.as_ref())
                    && count.get(r.artist.as_str()).copied().unwrap_or(0) < max
            })
        };
        let Some(c) = pick(MAX_PER_ARTIST, false)
            .or_else(|| pick(usize::MAX, false))
            .or_else(|| if out.is_empty() { pick(usize::MAX, true) } else { None })
        else {
            break;
        };
        used.insert(&c.t.id);
        *count.entry(&c.artist).or_insert(0) += 1;
        last = Some(c.artist.clone());
        out.push(c.t.clone());
    }
    out
}

/// Ce qu'on a trouvé autour d'un artiste préféré.
pub struct Near {
    pub artist: Artist,
    /// Ses titres phares, ceux d'artistes proches, et des recommandations.
    pub own: Vec<Track>,
    pub close: Vec<Track>,
    pub recs: Vec<Track>,
}

/// Une playlist proposée pour la semaine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Weekly {
    pub id: String,
    pub name: String,
    pub about: String,
    /// Image, ou cover dessinée (`drawn:…`, voir playlists.rs).
    pub image: Option<String>,
    pub tracks: Vec<Track>,
}

/// Les playlists de la semaine. `before` : ids des découvertes de la semaine d'avant.
/// Celles qui seraient trop courtes sont laissées de côté.
pub fn weekly(p: &Profile, near: &[Near], recs: &[Track], recent: &[Track], before: HashSet<String>, seed: &str) -> Vec<Weekly> {
    let ids_of = |l: &[Track]| l.iter().map(|t| t.id.clone()).collect::<HashSet<String>>();
    let make = |id: &str, cands: Vec<Candidate>, share: f64, exclude: HashSet<String>| compose(p, cands, &format!("{seed}:{id}"), &Rules { size: WEEKLY_SIZE, share, exclude, ..Default::default() });
    let around = near.iter().flat_map(|n| candidates(&n.close, 0.35).chain(candidates(&n.recs, 0.35)));
    let fresh = make("decouvertes", candidates(recs, 0.5).chain(around).filter(|c| !p.is_known(&c.track.id)).collect(), 1.0, before);
    let taken = ids_of(&fresh);

    let drawn = |id: &str, name: &str, about: &str, image: &str, tracks| Weekly { id: id.into(), name: name.into(), about: about.into(), image: Some(image.into()), tracks };
    let mut out = vec![drawn("decouvertes", "Découvertes", "Des titres nouveaux pour toi", "drawn:bandes:eclair:#2E7D6B", fresh)];
    for (i, n) in near.iter().enumerate() {
        let id = format!("artiste-{}", i + 1);
        let me = n.artist.name.to_lowercase();
        let around: HashSet<String> = n.close.iter().map(main_artist).chain([me.clone()]).collect();
        let known: Vec<Track> = p.known.iter().filter(|t| around.contains(&main_artist(t))).cloned().collect();
        let cands = candidates(&n.own, 1.0).chain(candidates(&known, 0.8)).chain(candidates(&n.close, 0.6)).chain(candidates(&n.recs, 0.5)).collect();
        let tracks = make(&id, cands, DISCOVERY_SHARE, taken.clone());
        let mut seen = HashSet::from([me]);
        let others: Vec<String> = tracks.iter().filter(|t| seen.insert(main_artist(t))).map(|t| artists_of(t)[0].clone()).take(2).collect();
        let about = if others.is_empty() { format!("Autour de {}", n.artist.name) } else { format!("Avec {} et d’autres", others.join(", ")) };
        let image = n.artist.image.clone().or_else(|| tracks.iter().find_map(|t| t.thumbnail.clone()));
        out.push(Weekly { id, name: format!("Mix {}", n.artist.name), about, image, tracks });
    }

    let loved: Vec<&Track> = p.known.iter().filter(|t| p.track_score(&t.id) > 0.3).collect();
    let favorites = make("favoris", loved.iter().map(|t| Candidate { track: (*t).clone(), prior: 2.0 * p.track_score(&t.id) }).collect(), 0.0, HashSet::new());
    let mut heard = ids_of(&favorites);
    heard.extend(ids_of(recent));
    let forgotten = loved.iter().filter(|t| p.forgotten(t)).map(|t| Candidate { track: (*t).clone(), prior: 0.0 }).collect();
    let again = make("redecouvrir", forgotten, 0.0, heard);
    out.push(drawn("favoris", "Tes favoris du moment", "Ce que tu aimes et écoutes le plus", "drawn:vagues:coeur:#983A3A", favorites));
    out.push(drawn("redecouvrir", "À redécouvrir", "Des titres aimés, pas écoutés récemment", "drawn:disque:lune:#4A5A8A", again));
    out.retain(|w| w.tracks.len() >= WEEKLY_MIN);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;
    const NOW: i64 = 1_797_948_000_000;

    fn t(id: &str, artist: &str) -> Track {
        Track { id: id.into(), title: format!("Titre {id}"), artist: artist.into(), duration: Some(200.0), ..Default::default() }
    }
    fn heard(id: &str, artist: &str, days: i64, played: f64, end: End) -> Listen {
        Listen { track: t(id, artist), at: NOW - days * DAY, played, duration: 200.0, end }
    }
    fn library() -> Vec<Track> {
        (0..60).map(|i| t(&format!("k{i}"), &format!("Artiste {}", i % 12))).collect()
    }
    fn fresh() -> Vec<Track> {
        (0..60).map(|i| t(&format!("n{i}"), &format!("Nouveau {}", i % 15))).collect()
    }
    fn all(p: &Profile, new: &[Track]) -> Vec<Candidate> {
        candidates(new, 0.5).chain(candidates(&p.known, 0.0)).collect()
    }
    fn rules(size: usize) -> Rules {
        Rules { size, share: DISCOVERY_SHARE, ..Default::default() }
    }

    #[test]
    fn weights() {
        let w = |played, end| heard("a", "A", 0, played, end).weight();
        assert_eq!(w(200.0, End::Done), 1.0);
        assert_eq!(w(170.0, End::Skip), 1.0);
        assert_eq!(w(10.0, End::Skip), -1.0);
        assert_eq!(w(1.0, End::Skip), -0.3);
        assert_eq!(w(10.0, End::Stop), 0.0);
        assert!((w(100.0, End::Skip) - 0.3).abs() < 1e-9);
    }

    #[test]
    fn mix_is_dosed_and_varied() {
        let lib = library();
        let p = Profile::new(Tastes { liked: &lib, now: NOW, ..Default::default() });
        let mix = compose(&p, all(&p, &fresh()), "mix:1", &rules(MIX_SIZE));
        assert_eq!(mix.len(), 30);
        assert_eq!(mix.iter().filter(|t| t.id.starts_with('n')).count(), 9);
        assert!(mix.windows(2).all(|w| main_artist(&w[0]) != main_artist(&w[1])));
        for a in mix.iter().map(main_artist) {
            assert!(mix.iter().filter(|t| main_artist(t) == a).count() <= MAX_PER_ARTIST);
        }
        assert_ne!(mix, compose(&p, all(&p, &fresh()), "mix:2", &rules(MIX_SIZE)));
    }

    #[test]
    fn dislikes_and_skips_are_left_out() {
        let lib = library();
        let skipped = [heard("n0", "Nouveau 0", 1, 8.0, End::Skip)];
        let p = Profile::new(Tastes { listens: &skipped, disliked: ["k1".to_string()].into(), liked: &lib, now: NOW, ..Default::default() });
        let mix = compose(&p, all(&p, &fresh()), "x", &rules(200));
        assert!(mix.len() > 60);
        assert!(!mix.iter().any(|t| t.id == "k1" || t.id == "n0"));
    }

    #[test]
    fn proposed_discoveries_rest() {
        let lib = library();
        let p = Profile::new(Tastes { liked: &lib, now: NOW, ..Default::default() });
        let first = compose(&p, all(&p, &fresh()), "mix:1", &rules(MIX_SIZE));
        let r = Rules { proposed: first.iter().map(|t| (t.id.clone(), 1)).collect(), ..rules(MIX_SIZE) };
        let second = compose(&p, all(&p, &fresh()), "mix:2", &r);
        assert_eq!(second.len(), 30);
        assert!(!second.iter().any(|t| first.contains(t)));
    }

    /// Même jeu de données que la vérification côté Kotlin : le résultat doit être identique.
    #[test]
    fn stable_across_apps() {
        let lib = library();
        let listens: Vec<Listen> = (0..80)
            .map(|i| {
                let end = [End::Done, End::Skip, End::Stop][i % 3];
                heard(&format!("k{}", i % 25), &format!("Artiste {} & Nouveau {}", i % 25 % 12, i % 4), i as i64 % 40, (i * 37 % 200) as f64, end)
            })
            .collect();
        let top = &lib[10..20];
        let artists: Vec<Artist> = (0..5).map(|i| Artist { id: format!("a{i}"), name: format!("Artiste {i}"), image: None }).collect();
        let bad = [t("z", "Nouveau 3")];
        let p = Profile::new(Tastes { listens: &listens, disliked: ["k7".to_string()].into(), disliked_tracks: &bad, liked: &lib[5..45], top, top_artists: &artists, recent: &lib[40..60], now: NOW });
        let mix = compose(&p, all(&p, &fresh()), "mix:20809", &rules(MIX_SIZE));
        let ids = |v: &[Track]| v.iter().map(|t| t.id.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!(ids(&mix), EXPECTED);
    }
    const EXPECTED: &str = "k14 k18 k13 n2 k27 k43 n46 k40 k10 n32 k39 k19 k30 n1 k23 k12 n15 k9 k38 n47 k34 k5 k3 n31 k42 k36 n30 k44 k41 n45";

    /// Même jeu de données et même résultat attendu que dans web/test/reco.test.mjs.
    #[test]
    fn weekly_is_stable_across_apps() {
        let (lib, new) = (library(), fresh());
        let listens: Vec<Listen> = (0..50)
            .map(|i| {
                let (played, end) = if i % 5 != 0 { (190.0, End::Done) } else { (100.0, End::Stop) };
                heard(&format!("k{}", i % 25), &format!("Artiste {}", i % 25 % 12), i as i64 * 7 % 60, played, end)
            })
            .collect();
        let p = Profile::new(Tastes { listens: &listens, disliked: ["n3".to_string()].into(), liked: &lib, now: NOW, ..Default::default() });
        let near: Vec<Near> = (0..2)
            .map(|k| {
                let name = format!("Artiste {k}");
                let own = lib.iter().filter(|x| x.artist == name).cloned().chain([t(&format!("o{k}"), &name)]).collect();
                let image = (k == 1).then(|| "https://i/1".to_string());
                Near { artist: Artist { id: format!("a{k}"), name, image }, own, close: new[k * 15..k * 15 + 15].to_vec(), recs: lib[k * 20..k * 20 + 20].to_vec() }
            })
            .collect();
        let list = weekly(&p, &near, &new[20..], &lib[50..], ["n21".to_string(), "n22".to_string()].into(), "week:20808");
        let shown: Vec<String> = list.iter().map(|w| format!("{} | {} | {}", w.name, w.about, w.tracks.iter().map(|t| t.id.clone()).collect::<Vec<_>>().join(" "))).collect();
        assert_eq!(shown, WEEKLY);
        assert_eq!(list[2].image.as_deref(), Some("https://i/1"));
    }
    const WEEKLY: [&str; 5] = [
        "Découvertes | Des titres nouveaux pour toi | n46 n49 n38 n56 n52 n43 n30 n58 n53 n35 n26 n23 n47 n54 n44 n25 n48 n27 n32 n24 n18 n55 n14 n41 n31",
        "Mix Artiste 0 | Avec Artiste 7, Nouveau 1 et d’autres | k24 k7 k12 n1 k48 k14 n10 k13 k19 n9 k4 k11 k8 n8 k15 k6 n6 k17 k9 n5 k5 k16 k2 n7 k3",
        "Mix Artiste 1 | Avec Artiste 11, Nouveau 5 et d’autres | k13 k23 k25 n20 k37 k21 n15 k24 k22 n19 k30 k36 k39 n29 k28 k38 n21 k26 k29 n17 k33 k35 k20 n22 k34",
        "Tes favoris du moment | Ce que tu aimes et écoutes le plus | k21 k22 k13 k14 k3 k2 k19 k18 k9 k4 k11 k12 k1 k23 k16 k6 k7 k24 k8 k17 k10 k15 k43 k42 k35",
        "À redécouvrir | Des titres aimés, pas écoutés récemment | k5 k33 k28 k45 k46 k47 k40 k37 k27 k41 k39 k29 k31 k25 k32 k49 k30 k34 k48 k38 k36 k26 k44",
    ];
}
