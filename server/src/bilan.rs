//! Bilan d'écoute : le mois ou l'année d'un compte, d'après son journal. Tout est calculé ici, les
//! phrases aussi, pour que le PC, le téléphone et le site montrent exactement la même chose. Le
//! journal des appareils ne garde que les dernières semaines ; celui du serveur est complet.

use crate::{auth::User, error::Error, styles::{self, Styles}, Shared};
use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use chrono::{DateTime, Datelike, NaiveDate, Timelike};
use serde::Deserialize;
use serde_json::{json, value::RawValue, Value};
use std::collections::{BinaryHeap, HashMap, HashSet};

/// Sous ce temps d'écoute, un bilan ne veut rien dire.
const ENOUGH: f64 = 30.0 * 60.0;
/// Une écoute compte à partir de 30 s, ou de la moitié d'un titre très court.
const HEARD: f64 = 30.0;
/// Couleurs des trois premiers artistes, puis de tous les autres.
const COLORS: [&str; 4] = ["#4696FF", "#965AFF", "#28E6AA", "#5F8FC4"];
const OTHERS: usize = 3;
/// Couleurs des quatre premiers styles, puis du reste.
const STYLE_COLORS: [&str; 5] = ["#5AB8FF", "#E9B44C", "#4FB89B", "#E07F6A", "#5A73A3"];
/// Part du temps dont le style doit être connu pour en parler.
const STYLED: f64 = 0.6;
/// Sous ce temps, un trajet ne mérite pas d'être cité.
const ROAD: f64 = 60.0;
const MONTHS: [&str; 12] =
    ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
const SHORT_MONTHS: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
const WEEKDAYS: [&str; 7] = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];

/// Une écoute du journal. Les heures sont celles de la montre de l'utilisateur, en secondes depuis 1970.
#[derive(Clone)]
pub struct Listen {
    pub start: f64,
    pub end: f64,
    pub duration: f64,
    pub device: String,
    /// Le téléphone était relié à Android Auto. Noté seulement depuis fin décembre 2026.
    pub car: bool,
    /// Du temps de radio ou de podcast (événement `onair`) : il compte dans le temps d'écoute, pas
    /// dans les titres, les artistes ni les styles.
    pub air: bool,
    pub id: String,
    pub title: String,
    pub artist: String,
    /// Le titre complet, tel que l'app l'a écrit.
    pub track: String,
    /// Artistes du titre, un par un, avec leur nom en minuscules.
    pub names: Vec<(String, String)>,
    /// Le même morceau existe souvent sous plusieurs identifiants (single, album…).
    pub key: String,
}

impl Listen {
    fn played(&self) -> f64 {
        self.end - self.start
    }
    /// Nombre d'écoutes : une répétition en boucle est notée en une seule fois, plus longue que le titre.
    fn plays(&self) -> u32 {
        let p = self.played();
        if self.air {
            return 0;
        }
        if self.duration > 0.0 && p >= self.duration * 1.5 {
            return (p / self.duration).round() as u32;
        }
        u32::from(p >= HEARD || (self.duration > 0.0 && p >= self.duration / 2.0))
    }
    pub fn named(mut self) -> Self {
        // Le nom d'une émission n'est pas un artiste.
        self.names = if self.air { vec![] } else { artists_of(&self.artist) };
        self.key = format!("{}|{}", self.title.to_lowercase(), self.names.first().map_or("", |n| &n.1));
        self
    }
    fn podcast(&self) -> bool {
        self.id.starts_with("podcast:")
    }
    /// Ce qui réunit le temps d'antenne : la station, ou l'émission d'un épisode.
    fn source(&self) -> String {
        if self.podcast() { format!("podcast:{}", self.artist.to_lowercase()) } else { self.id.clone() }
    }
    fn raw_track(&self) -> Box<RawValue> {
        RawValue::from_string(self.track.clone()).unwrap_or_else(|_| RawValue::from_string("null".into()).unwrap())
    }
}

/* ---------- Mots ---------- */

/// Mêmes séparateurs que les apps (pc/src/api/mod.rs, `split_artists`).
pub fn artists_of(s: &str) -> Vec<(String, String)> {
    let mut parts = vec![s.to_string()];
    for sep in [" feat. ", " feat ", " ft. ", " ft ", " featuring ", " & ", ", ", " x ", " X ", " Feat. ", " Feat ", " Ft. ", " Ft ", "(feat. ", "(feat ", " avec "] {
        parts = parts.iter().flat_map(|p| p.split(sep).map(str::to_string).collect::<Vec<_>>()).collect();
    }
    let edge = |c: char| c.is_whitespace() || matches!(c, ',' | ';' | '&' | '+' | '/' | '(' | ')' | '·' | '-' | '–');
    let mut seen = HashSet::new();
    parts.into_iter().map(|p| p.trim_matches(edge).to_string()).map(|p| (p.to_lowercase(), p)).filter(|p| !p.0.is_empty() && seen.insert(p.0.clone())).map(|(low, p)| (p, low)).collect()
}

/// « 59 min », « 6 h 29 », « 312 h ».
fn duration(secs: f64) -> String {
    let m = (secs / 60.0).round() as i64;
    match (m / 60, m % 60) {
        (0, m) => format!("{m}\u{a0}min"),
        (h, _) if h >= 100 => format!("{h}\u{a0}h"),
        (h, m) => format!("{h}\u{a0}h\u{a0}{m:02}"),
    }
}

fn hour(h: u32) -> String {
    if h % 24 == 0 { "minuit".into() } else { format!("{}\u{a0}h", h % 24) }
}

fn count(n: usize, one: &str) -> String {
    format!("{n}\u{a0}{one}{}", if n > 1 { "s" } else { "" })
}

fn word(n: usize) -> String {
    const W: [&str; 11] = ["zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix"];
    W.get(n).map_or(n.to_string(), |w| w.to_string())
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// « de Tiësto », « d’Onlynumbers ».
fn of(name: &str) -> String {
    let vowel = name.chars().next().is_some_and(|c| "aeiouyàâäéèêëîïôöùûü".contains(&c.to_lowercase().to_string()));
    if vowel { format!("d’{name}") } else { format!("de {name}") }
}

/// Un nom de style au milieu d’une phrase. Les sigles gardent leurs capitales.
fn lower(style: &str) -> String {
    if style.chars().nth(1).is_some_and(|c| c.is_lowercase()) && style != "Hi-NRG" { style.to_lowercase() } else { style.into() }
}

fn at(secs: f64) -> chrono::NaiveDateTime {
    DateTime::from_timestamp(secs as i64, 0).unwrap_or_default().naive_utc()
}

/// « mercredi 23 décembre ».
fn day_name(d: NaiveDate) -> String {
    let n = if d.day() == 1 { "1er".into() } else { d.day().to_string() };
    format!("{} {n} {}", WEEKDAYS[d.weekday().num_days_from_monday() as usize], MONTHS[d.month0() as usize])
}

fn day_part(h: u32) -> &'static str {
    match h % 24 {
        5..=11 => "le matin",
        12..=17 => "l’après-midi",
        18..=22 => "le soir",
        _ => "la nuit",
    }
}

/* ---------- Périodes ---------- */

#[derive(Clone, Copy, PartialEq, Debug)]
enum Period {
    Month(i32, u32),
    Year(i32),
}

impl Period {
    fn parse(s: &str) -> Option<Period> {
        let year = |y: &str| y.parse::<i32>().ok().filter(|y| y.to_string().len() == 4);
        match s.split_once('-') {
            Some((y, m)) if m.len() == 2 => Some(Period::Month(year(y)?, m.parse().ok().filter(|m| (1..=12).contains(m))?)),
            None => Some(Period::Year(year(s)?)),
            _ => None,
        }
    }
    fn holding(d: NaiveDate) -> Period {
        Period::Month(d.year(), d.month())
    }
    fn id(self) -> String {
        match self {
            Period::Month(y, m) => format!("{y}-{m:02}"),
            Period::Year(y) => y.to_string(),
        }
    }
    fn label(self) -> String {
        match self {
            Period::Month(y, m) => capital(&format!("{} {y}", MONTHS[m as usize - 1])),
            Period::Year(y) => y.to_string(),
        }
    }
    fn first(self) -> NaiveDate {
        let (y, m) = match self {
            Period::Month(y, m) => (y, m),
            Period::Year(y) => (y, 1),
        };
        NaiveDate::from_ymd_opt(y, m, 1).unwrap_or_default()
    }
    fn shift(self, n: i32) -> Period {
        match self {
            Period::Month(y, m) => {
                let k = y * 12 + m as i32 - 1 + n;
                Period::Month(k.div_euclid(12), k.rem_euclid(12) as u32 + 1)
            }
            Period::Year(y) => Period::Year(y + n),
        }
    }
    /// Début compris, fin non comprise.
    fn bounds(self) -> (f64, f64) {
        (secs(self.first()), secs(self.shift(1).first()))
    }
    /// « le mois », « l’année ».
    fn noun(self) -> &'static str {
        if matches!(self, Period::Year(_)) { "L’année" } else { "Le mois" }
    }
}

fn secs(d: NaiveDate) -> f64 {
    d.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc().timestamp() as f64
}

/// L'aurore d'une année : vingt tranches de janvier à décembre, entre deux cases vides de chaque
/// côté, là où la lumière se fond dans la nuit.
const YEAR_SLOTS: usize = 20;
const YEAR_PAD: usize = 2;

fn year_days(y: i32) -> usize {
    NaiveDate::from_ymd_opt(y, 12, 31).map_or(365, |d| d.ordinal() as usize)
}

/// Ce qu'on lit quand une tranche de l'année est pointée : « du 1er au 18 janvier ». Une par case de l'aurore.
fn year_slots(y: i32) -> Vec<String> {
    let days = year_days(y);
    let day = |n: usize| NaiveDate::from_yo_opt(y, n as u32 + 1).unwrap_or_default();
    let nth = |d: NaiveDate| if d.day() == 1 { "1er".to_string() } else { d.day().to_string() };
    let one = |k: usize| {
        // Première tranche dont le premier jour atteint k, comme le calcul : jour * 20 / jours.
        let (a, b) = (day((k * days).div_ceil(YEAR_SLOTS)), day(((k + 1) * days).div_ceil(YEAR_SLOTS) - 1));
        if a.month() == b.month() {
            format!("du {} au {} {}", nth(a), b.day(), MONTHS[a.month0() as usize])
        } else {
            format!("du {} {} au {} {}", nth(a), MONTHS[a.month0() as usize], nth(b), MONTHS[b.month0() as usize])
        }
    };
    (0..24usize).map(|i| one(i.saturating_sub(YEAR_PAD).min(YEAR_SLOTS - 1))).collect()
}

/// Les repères sous l'aurore d'une année : leur place, de 0 à 1, et leur nom.
fn year_ticks(y: i32) -> Vec<(f64, &'static str)> {
    let at = |m: u32| NaiveDate::from_ymd_opt(y, m, 1).map_or(0.0, |d| f64::from(d.ordinal0())) / year_days(y) as f64;
    [(1, "Janv."), (4, "Avr."), (7, "Juil."), (10, "Oct.")].map(|(m, name)| (((YEAR_PAD as f64 + at(m) * YEAR_SLOTS as f64) / 24.0 * 1000.0).round() / 1000.0, name)).to_vec()
}

/* ---------- Calcul ---------- */

struct Artist {
    name: String,
    secs: f64,
    tracks: usize,
    /// Titre le plus écouté : sa pochette sert quand l'artiste n'a pas de photo.
    top: usize,
}

struct Title {
    /// Une écoute de ce titre.
    listen: usize,
    secs: f64,
    plays: u32,
}

struct Style {
    name: &'static str,
    secs: f64,
    /// Ses artistes, du plus au moins écouté.
    artists: Vec<String>,
}

/// Une radio ou une émission de podcast écoutée sur la période.
struct Air<'a> {
    /// Sa dernière écoute.
    listen: usize,
    secs: f64,
    episodes: HashSet<&'a str>,
}

struct Stats<'a> {
    listens: &'a [Listen],
    total: f64,
    artists: Vec<Artist>,
    titles: Vec<Title>,
    styles: Vec<Style>,
    /// Radios et émissions, de la plus à la moins écoutée.
    air: Vec<Air<'a>>,
    /// Secondes par jour, dans l'ordre.
    days: Vec<(NaiveDate, f64)>,
    /// Les artistes qui ont leur couleur (rangs dans `artists`), trois au plus.
    leaders: Vec<usize>,
    /// Secondes par heure de la journée, en cumulant : la 1re couleur, puis 1 et 2, puis 1 à 3, puis tous.
    hours: [[f64; 24]; 4],
    /// Ce que l'aurore dessine, cumulé de la même façon : les heures de la journée pour un mois ; pour
    /// une année, le fil de l'année en vingt tranches (cases 2 à 21, les bords restent vides).
    wave: [[f64; 24]; 4],
    /// L'année dessinée, quand l'aurore va de janvier à décembre.
    year: Option<i32>,
    /// L'heure la plus remplie.
    peak: (NaiveDate, u32, f64),
    segments: Vec<(f64, f64, usize)>,
}

/// Partage le temps entre les écoutes : une minute ne compte qu'une fois. Quand deux appareils
/// jouent ensemble, elle va au titre lancé en dernier.
pub fn share(listens: &[Listen], from: f64, to: f64) -> Vec<(f64, f64, usize)> {
    let mut order: Vec<usize> = (0..listens.len()).filter(|&i| listens[i].end > from && listens[i].start < to).collect();
    order.sort_by(|&a, &b| listens[a].start.total_cmp(&listens[b].start));
    let mut edges: Vec<f64> = order.iter().flat_map(|&i| [listens[i].start.max(from), listens[i].end.min(to)]).collect();
    edges.sort_by(f64::total_cmp);
    edges.dedup();
    let (mut out, mut playing, mut next) = (Vec::<(f64, f64, usize)>::new(), BinaryHeap::new(), 0);
    for w in edges.windows(2) {
        while next < order.len() && listens[order[next]].start <= w[0] {
            playing.push((next, order[next]));
            next += 1;
        }
        while playing.peek().is_some_and(|&(_, i)| listens[i].end <= w[0]) {
            playing.pop();
        }
        let Some(&(_, i)) = playing.peek() else { continue };
        match out.last_mut() {
            Some(last) if last.2 == i && last.1 == w[0] => last.1 = w[1],
            _ => out.push((w[0], w[1], i)),
        }
    }
    out
}

/// Coupe un morceau de temps à chaque heure pile.
fn by_hour(a: f64, b: f64) -> impl Iterator<Item = (f64, f64)> {
    let mut t = a;
    std::iter::from_fn(move || {
        if t >= b {
            return None;
        }
        let end = ((t / 3600.0).floor() * 3600.0 + 3600.0).min(b);
        let part = (t, end - t);
        t = end;
        Some(part)
    })
}

fn stats<'a>(listens: &'a [Listen], known: &Styles, period: Period) -> Stats<'a> {
    let (from, to) = period.bounds();
    let segments = share(listens, from, to);
    let mut titles: HashMap<&str, Title> = HashMap::new();
    let mut heard: HashMap<usize, f64> = HashMap::new();
    let mut days: HashMap<NaiveDate, f64> = HashMap::new();
    let mut slots: HashMap<(NaiveDate, u32), f64> = HashMap::new();
    for &(a, b, i) in &segments {
        *heard.entry(i).or_default() += b - a;
        for (t, s) in by_hour(a, b) {
            let t = at(t);
            *days.entry(t.date()).or_default() += s;
            *slots.entry((t.date(), t.hour())).or_default() += s;
        }
    }
    let mut air: HashMap<String, Air> = HashMap::new();
    for (i, l) in listens.iter().enumerate().filter(|(_, l)| l.end > from && l.end <= to) {
        let secs = heard.get(&i).copied().unwrap_or(0.0);
        if l.air && secs > 0.0 {
            let a = air.entry(l.source()).or_insert(Air { listen: i, secs: 0.0, episodes: HashSet::new() });
            a.secs += secs;
            a.episodes.insert(l.id.as_str());
            a.listen = i;
        }
        if !l.air && (secs > 0.0 || l.plays() > 0) {
            let t = titles.entry(l.key.as_str()).or_insert(Title { listen: i, secs: 0.0, plays: 0 });
            t.secs += secs;
            t.plays += l.plays();
            t.listen = i; // la version la plus récente du titre
        }
    }
    let mut titles: Vec<Title> = titles.into_values().collect();
    let name = |t: &Title| &listens[t.listen].key;
    // Au nombre d'écoutes, pas au temps : un titre long ne passe pas devant un titre plus écouté.
    // À égalité, celui qu'on écoute le plus en entier, puis le temps.
    let whole = |t: &Title| {
        let d = listens[t.listen].duration;
        if d > 0.0 { (t.secs / (d * f64::from(t.plays.max(1)))).min(1.0) } else { 0.0 }
    };
    titles.sort_by(|a, b| b.plays.cmp(&a.plays).then(whole(b).total_cmp(&whole(a))).then(b.secs.total_cmp(&a.secs)).then_with(|| name(a).cmp(name(b))));

    let mut artists: HashMap<&str, Artist> = HashMap::new();
    for t in &titles {
        for (n, low) in &listens[t.listen].names {
            // Les titres vont du plus au moins écouté : le premier vu est le plus écouté.
            let a = artists.entry(low.as_str()).or_insert(Artist { name: n.clone(), secs: 0.0, tracks: 0, top: t.listen });
            a.secs += t.secs;
            a.tracks += 1;
        }
    }
    let mut artists: Vec<Artist> = artists.into_values().collect();
    artists.sort_by(|a, b| b.secs.total_cmp(&a.secs).then_with(|| a.name.cmp(&b.name)));

    let styles = styles_of(listens, &titles, known);

    let mut hours = [[0.0; 24]; 4];
    let mut wave = [[0.0; 24]; 4];
    let year = match period {
        Period::Year(y) => Some(y),
        Period::Month(..) => None,
    };
    // Un invité toujours présent avec un artiste déjà en couleur n'aurait presque rien à lui sur le dessin.
    let mut leaders: Vec<usize> = vec![];
    let sings = |i: usize, a: usize| listens[i].names.iter().any(|n| n.1 == artists[a].name.to_lowercase());
    for a in 0..artists.len().min(12) {
        let alone: f64 = segments.iter().filter(|s| sings(s.2, a) && !leaders.iter().any(|&l| sings(s.2, l))).map(|s| s.1 - s.0).sum();
        if leaders.len() < OTHERS && alone * 2.0 >= artists[a].secs {
            leaders.push(a);
        }
    }
    for &(a, b, i) in &segments {
        let layer = leaders.iter().position(|&l| sings(i, l)).unwrap_or(OTHERS);
        for (t, s) in by_hour(a, b) {
            let h = at(t).hour() as usize;
            hours[layer..].iter_mut().for_each(|l| l[h] += s);
            let w = year.map_or(h, |y| YEAR_PAD + (at(t).ordinal0() as usize * YEAR_SLOTS / year_days(y)).min(YEAR_SLOTS - 1));
            wave[layer..].iter_mut().for_each(|l| l[w] += s);
        }
    }
    let mut days: Vec<(NaiveDate, f64)> = days.into_iter().collect();
    days.sort_by_key(|d| d.0);
    let peak = slots.into_iter().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0))).map(|((d, h), s)| (d, h, s)).unwrap_or_default();
    let mut air: Vec<Air> = air.into_values().collect();
    air.sort_by(|a, b| b.secs.total_cmp(&a.secs).then_with(|| listens[a.listen].id.cmp(&listens[b.listen].id)));
    Stats { listens, total: segments.iter().map(|s| s.1 - s.0).sum(), artists, titles, styles, air, days, leaders, hours, wave, year, peak, segments }
}

/// Le temps de chaque style. Un titre qui en a deux partage son temps.
fn styles_of(listens: &[Listen], titles: &[Title], known: &Styles) -> Vec<Style> {
    let mut all: HashMap<&'static str, (f64, HashMap<&str, f64>)> = HashMap::new();
    for t in titles {
        let l = &listens[t.listen];
        let names: Vec<&str> = l.names.iter().map(|n| n.1.as_str()).collect();
        for (style, part) in known.of(&l.title, &names) {
            let s = all.entry(style).or_default();
            s.0 += t.secs * part;
            *s.1.entry(l.names[0].0.as_str()).or_default() += t.secs * part;
        }
    }
    let mut out: Vec<Style> = all
        .into_iter()
        .map(|(name, (secs, by))| {
            let mut by: Vec<_> = by.into_iter().collect();
            by.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
            Style { name, secs, artists: by.into_iter().map(|a| a.0.to_string()).collect() }
        })
        .collect();
    out.sort_by(|a, b| b.secs.total_cmp(&a.secs).then(a.name.cmp(b.name)));
    out
}

/// Les styles de tout le journal, du plus au moins écouté : l'ordre des tuiles de la page de recherche.
/// `group` range un style précis avec un plus large.
fn ranked(listens: &[Listen], known: &Styles, group: fn(&'static str) -> &'static str) -> Vec<&'static str> {
    // Un titre écouté cent fois n'est reconnu qu'une fois.
    let mut titles: HashMap<&str, (usize, f64)> = HashMap::new();
    for (a, b, i) in share(listens, f64::MIN, f64::MAX) {
        titles.entry(listens[i].key.as_str()).or_insert((i, 0.0)).1 += b - a;
    }
    let mut secs: HashMap<&'static str, f64> = HashMap::new();
    for (i, time) in titles.into_values() {
        let names: Vec<&str> = listens[i].names.iter().map(|n| n.1.as_str()).collect();
        for (style, part) in known.of(&listens[i].title, &names) {
            *secs.entry(group(style)).or_default() += time * part;
        }
    }
    let mut out: Vec<_> = secs.into_iter().collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
    out.into_iter().map(|s| s.0).collect()
}

struct Night {
    date: NaiveDate,
    secs: f64,
    /// (heure de début, écoute)
    tracks: Vec<(f64, usize)>,
}

/// Le temps d'écoute en voiture.
struct Road {
    secs: f64,
    days: usize,
    /// L'artiste le plus écouté en route.
    artist: String,
    /// (secondes, une écoute du titre), du plus au moins écouté.
    titles: Vec<(f64, usize)>,
}

impl Road {
    fn text(&self) -> String {
        format!("{} de route, surtout avec {}.", capital(&days(self.days)), self.artist)
    }
}

struct Loop {
    listen: usize,
    plays: u32,
    secs: f64,
    start: f64,
    end: f64,
}

impl Stats<'_> {
    fn title(&self, i: usize) -> &str {
        &self.listens[i].title
    }

    /// L'empreinte, dessinée en aurore : 24 h, une couche par artiste, de la plus large à la plus
    /// étroite. L'heure la plus écoutée vaut 1 et dure `max` secondes.
    fn print(&self, layers: &[usize]) -> Value {
        let max = self.wave[OTHERS].iter().copied().fold(1.0, f64::max);
        let layer = |&l: &usize| {
            let name = if l == OTHERS { if self.air.is_empty() { "Les autres" } else { "Autres, radios et podcasts" } } else { self.artists[*self.leaders.get(l)?].name.as_str() };
            let v: Vec<f64> = self.wave[l].iter().map(|s| (s / max * 1000.0).round() / 1000.0).collect();
            Some(json!({ "name": name, "color": COLORS[l], "v": v, "max": max.round() }))
        };
        let mut out: Vec<Value> = layers.iter().filter_map(layer).collect();
        // Une année : l'app lit sous l'aurore les mois au lieu des heures, et la période pointée.
        if let (Some(y), Some(first)) = (self.year, out.first_mut()) {
            first["slots"] = json!(year_slots(y));
            first["ticks"] = json!(year_ticks(y));
        }
        Value::Array(out)
    }

    fn color(&self, artist: usize) -> &'static str {
        COLORS[self.leaders.iter().position(|&l| l == artist).unwrap_or(OTHERS)]
    }

    /// Les trois heures de suite les plus écoutées.
    fn window(&self) -> u32 {
        let sum = |h: usize| (h..h + 3).map(|h| self.hours[OTHERS][h % 24]).sum::<f64>();
        (0..24).max_by(|&a, &b| sum(a).total_cmp(&sum(b)).then(b.cmp(&a))).unwrap_or(0) as u32
    }

    fn share_of_top(&self) -> f64 {
        self.artists.first().map_or(0.0, |a| a.secs / self.total)
    }

    fn headline(&self, period: Period) -> String {
        match self.artists.first() {
            Some(a) if self.share_of_top() >= 0.15 => format!("{} {}", period.noun(), a.name),
            _ => format!("{} aux {} artistes", period.noun(), self.artists.len()),
        }
    }

    /// « une minute sur quatre »
    fn proportion(&self) -> Option<String> {
        match self.share_of_top() {
            s if s >= 0.55 => Some("plus d’une minute sur deux".into()),
            s if s >= 0.095 => Some(format!("une minute sur {}", word((1.0 / s).round() as usize))),
            _ => None,
        }
    }

    fn lede(&self) -> String {
        let h = self.window();
        let when = format!("tu écoutes surtout {}, entre {} et {}.", day_part(h + 1), hour(h), hour(h + 3));
        match self.proportion().filter(|_| self.share_of_top() >= 0.15) {
            Some(p) => format!("{} avec ce nom-là. Et {when}", capital(&p)),
            None => capital(&when),
        }
    }

    /// La nuit, entre minuit et 5 h, où tu as le plus écouté.
    fn night(&self) -> Option<Night> {
        let mut nights: HashMap<NaiveDate, Night> = HashMap::new();
        for &(a, b, i) in &self.segments {
            for (t, s) in by_hour(a, b).filter(|(t, _)| at(*t).hour() < 5) {
                let date = at(t).date();
                let n = nights.entry(date).or_insert(Night { date, secs: 0.0, tracks: vec![] });
                n.secs += s;
                if self.listens[i].plays() > 0 && n.tracks.iter().all(|x| self.listens[x.1].key != self.listens[i].key) {
                    n.tracks.push((t, i));
                }
            }
        }
        nights.into_values().filter(|n| n.secs >= 600.0 && !n.tracks.is_empty()).max_by(|a, b| a.secs.total_cmp(&b.secs).then(b.date.cmp(&a.date)))
    }

    fn road(&self) -> Option<Road> {
        let (mut secs, mut on) = (0.0, HashSet::new());
        let mut titles: HashMap<&str, (f64, usize)> = HashMap::new();
        let mut artists: HashMap<&str, f64> = HashMap::new();
        for &(a, b, i) in self.segments.iter().filter(|s| self.listens[s.2].car) {
            let l = &self.listens[i];
            secs += b - a;
            on.extend(by_hour(a, b).map(|(t, _)| at(t).date()));
            titles.entry(l.key.as_str()).or_insert((0.0, i)).0 += b - a;
            if let Some(n) = l.names.first() {
                *artists.entry(n.0.as_str()).or_default() += b - a;
            }
        }
        let artist = artists.into_iter().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(a.0)))?.0.to_string();
        let mut titles: Vec<_> = titles.into_values().collect();
        titles.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        (secs >= ROAD).then_some(Road { secs, days: on.len(), artist, titles })
    }

    /// Le titre remis le plus de fois d'affilée sur un même appareil.
    fn repeat(&self, (from, to): (f64, f64)) -> Option<Loop> {
        let mut last: HashMap<&str, Loop> = HashMap::new();
        let mut best: Option<Loop> = None;
        let mut order: Vec<usize> = (0..self.listens.len()).filter(|&i| self.listens[i].end > from && self.listens[i].end <= to).collect();
        order.sort_by(|&a, &b| self.listens[a].start.total_cmp(&self.listens[b].start));
        for i in order {
            let l = &self.listens[i];
            if l.plays() == 0 {
                continue;
            }
            let run = match last.remove(l.device.as_str()) {
                // Une demi-heure sans rien : ce n'est plus la même envie.
                Some(r) if self.listens[r.listen].key == l.key && l.start - r.end < 1800.0 => {
                    Loop { listen: i, plays: r.plays + l.plays(), secs: r.secs + l.played(), start: r.start, end: l.end }
                }
                _ => Loop { listen: i, plays: l.plays(), secs: l.played(), start: l.start, end: l.end },
            };
            if run.plays >= 3 && best.as_ref().is_none_or(|b| run.plays > b.plays) {
                best = Some(Loop { ..run });
            }
            last.insert(&l.device, run);
        }
        best
    }

    /// Les styles, quand on en connaît assez pour en parler.
    fn style(&self) -> Option<&[Style]> {
        let known: f64 = self.styles.iter().map(|s| s.secs).sum();
        (known >= self.total * STYLED && !self.styles.is_empty()).then_some(&self.styles)
    }

    /// « 38 % de ton temps, surtout avec Tiësto. Juste derrière : hard techno. »
    fn style_text(&self, styles: &[Style]) -> String {
        let first = &styles[0];
        let with = match first.artists.as_slice() {
            [a, b, ..] => format!("{a} et {b}"),
            [a] => a.clone(),
            [] => String::new(),
        };
        let part = (first.secs / self.total * 100.0).round();
        let then = styles.get(1).filter(|s| s.secs >= self.total * 0.1).map_or(String::new(), |s| format!(" Juste derrière\u{a0}: {}.", lower(s.name)));
        format!("{part}\u{a0}% de ton temps, surtout avec {with}.{then}")
    }

    /// Les quatre premiers styles, puis le reste.
    fn styles_json(&self, styles: &[Style]) -> Value {
        let row = |name: &str, about: String, secs: f64, color: &str| json!({ "name": name, "text": about, "time": duration(secs), "v": (secs / self.total * 1000.0).round() / 1000.0, "color": color });
        let shown = &styles[..styles.len().min(4)];
        let mut out: Vec<Value> = shown.iter().zip(STYLE_COLORS).map(|(s, c)| row(s.name, s.artists.iter().take(3).cloned().collect::<Vec<_>>().join(", "), s.secs, c)).collect();
        let rest = self.total - shown.iter().map(|s| s.secs).sum::<f64>();
        if rest >= 60.0 {
            let names: Vec<String> = styles.iter().skip(4).take(3).map(|s| s.name.to_string()).collect();
            out.push(row("Le reste", names.join(", "), rest, STYLE_COLORS[4]));
        }
        Value::Array(out)
    }

    /// Le titre le plus lancé en une seule journée.
    fn obsession(&self, (from, to): (f64, f64)) -> Option<(usize, u32, NaiveDate)> {
        let mut n: HashMap<(NaiveDate, &str), (usize, u32)> = HashMap::new();
        for (i, l) in self.listens.iter().enumerate().filter(|(_, l)| l.end > from && l.end <= to && l.plays() > 0) {
            let e = n.entry((at(l.start).date(), l.key.as_str())).or_insert((i, 0));
            e.1 += l.plays();
        }
        n.into_iter().filter(|(_, v)| v.1 >= 4).max_by(|a, b| a.1 .1.cmp(&b.1 .1).then_with(|| b.0.cmp(&a.0))).map(|((d, _), (i, c))| (i, c, d))
    }

    fn moments(&self, period: Period) -> Vec<Value> {
        let bounds = period.bounds();
        let mut out = vec![];
        let mut add = |kind: &str, title: String, text: String| out.push(json!({ "kind": kind, "title": title, "text": text }));
        if let Some(n) = self.night() {
            let names: Vec<&str> = n.tracks.iter().take(3).map(|t| self.title(t.1)).collect();
            let list = match names.as_slice() {
                [a, b, c] => format!("{a}, {b}, puis {c}"),
                [a, b] => format!("{a}, puis {b}"),
                l => l.join(""),
            };
            let h = at(n.tracks[0].0).hour();
            let when = if h == 0 { "après minuit".into() } else { format!("{} du matin", hour(h)) };
            add("night", format!("{}, {when}", capital(&day_name(n.date))), format!("{list}."));
        }
        let repeat = self.repeat(bounds);
        if let Some(r) = &repeat {
            let l = &self.listens[r.listen];
            add("loop", format!("{}, {}\u{a0}fois de suite", l.title, r.plays), format!("{}, pendant {}.", capital(&day_name(at(r.start).date())), duration(r.secs)));
        }
        if let Some(r) = self.road() {
            add("car", format!("{} en voiture", duration(r.secs)), r.text());
        }
        if let Some((i, n, d)) = self.obsession(bounds).filter(|o| repeat.as_ref().is_none_or(|r| self.listens[r.listen].key != self.listens[o.0].key)) {
            add("heart", self.title(i).into(), format!("{n}\u{a0}écoutes dans la seule journée du {}.", day_name(d)));
        }
        // Le tout premier titre du journal, le mois et l'année où il a commencé.
        if let Some(l) = self.listens.iter().filter(|l| l.plays() > 0).min_by(|a, b| a.start.total_cmp(&b.start)).filter(|l| l.start >= bounds.0 && l.start < bounds.1) {
            let t = at(l.start);
            add("first", "Ton premier titre noté".into(), format!("{}, {}. {} à {}\u{a0}h\u{a0}{:02}.", l.title, l.artist, capital(&day_name(t.date())), t.hour(), t.minute()));
        }
        if let Some((d, s)) = self.days.iter().max_by(|a, b| a.1.total_cmp(&b.1)).filter(|_| self.days.len() > 1) {
            add("day", "Ta plus grosse journée".into(), format!("{} : {} d’écoute.", capital(&day_name(*d)), duration(*s)));
        }
        out.truncate(4);
        out
    }

    /// Barres du temps d'écoute : par jour, ou par mois quand l'année est assez remplie. Au-delà
    /// de sept barres, seules quelques-unes portent un texte.
    fn bars(&self, period: Period, today: NaiveDate) -> Value {
        let (Some(first), Some(last)) = (self.days.first(), self.days.last()) else { return json!([]) };
        let span = (last.0 - first.0).num_days();
        let mut rows: Vec<(String, f64)> = vec![];
        if matches!(period, Period::Year(_)) && span > 13 {
            let end = Period::holding(last.0);
            let mut m = Period::holding(first.0);
            loop {
                let s = self.days.iter().filter(|d| Period::holding(d.0) == m).map(|d| d.1).sum();
                rows.push((SHORT_MONTHS[m.first().month0() as usize].into(), s));
                if m == end {
                    break;
                }
                m = m.shift(1);
            }
        } else {
            let end = today.min(period.shift(1).first().pred_opt().unwrap_or(today)).max(last.0);
            let of: HashMap<NaiveDate, f64> = self.days.iter().copied().collect();
            for d in first.0.iter_days().take_while(|d| *d <= end) {
                let name = &WEEKDAYS[d.weekday().num_days_from_monday() as usize][..3];
                rows.push((format!("{name}.\u{a0}{}", d.day()), of.get(&d).copied().unwrap_or(0.0)));
            }
        }
        let max = rows.iter().map(|r| r.1).fold(1.0, f64::max);
        let few = rows.len() <= 7;
        let months = matches!(period, Period::Year(_)) && span > 13;
        let bar = |(i, (label, s)): (usize, &(String, f64))| {
            let top = *s == max;
            let label = if few || months { label.as_str() } else if i % 5 == 0 { label.rsplit('\u{a0}').next().unwrap_or("") } else { "" };
            json!({ "label": label, "time": if few || top { duration(*s) } else { String::new() }, "v": (s / max * 1000.0).round() / 1000.0, "top": top })
        };
        Value::Array(rows.iter().enumerate().map(bar).collect())
    }

    /// Les radios et les podcasts de la période : rien quand il n'y en a pas eu. Les lignes ont la
    /// forme de celles des artistes, pour être montrées de la même façon.
    fn air_json(&self) -> Option<Value> {
        let total: f64 = self.air.iter().map(|a| a.secs).sum();
        if total < 60.0 {
            return None;
        }
        let of = |podcast: bool| -> f64 { self.air.iter().filter(|a| self.listens[a.listen].podcast() == podcast).map(|a| a.secs).sum() };
        let (radio, podcast) = (of(false), of(true));
        let text = match (radio >= 60.0, podcast >= 60.0) {
            (true, true) => format!("{} de radio et {} de podcasts, sur {} d’écoute.", duration(radio), duration(podcast), duration(self.total)),
            (true, false) => format!("{} de radio, sur {} d’écoute.", duration(radio), duration(self.total)),
            _ => format!("{} de podcasts, sur {} d’écoute.", duration(podcast), duration(self.total)),
        };
        let max = self.air[0].secs.max(1.0);
        let row = |a: &Air| {
            let l = &self.listens[a.listen];
            let (name, kind) = if l.podcast() { (l.artist.as_str(), format!("Podcast, {}", count(a.episodes.len(), "épisode"))) } else { (l.title.as_str(), "Radio".to_string()) };
            json!({ "name": name, "time": duration(a.secs), "tracks": kind, "v": (a.secs / max * 1000.0).round() / 1000.0, "color": COLORS[OTHERS], "track": l.raw_track() })
        };
        Some(json!({ "title": "Tes radios et podcasts", "text": text, "rows": self.air.iter().filter(|a| a.secs >= 60.0).take(5).map(row).collect::<Vec<_>>() }))
    }

    fn tracks_json(&self, n: usize) -> Vec<Value> {
        let max = self.titles.first().map_or(1.0, |t| f64::from(t.plays.max(1)));
        let row = |t: &Title| {
            json!({ "track": self.listens[t.listen].raw_track(), "time": duration(t.secs), "plays": count(t.plays.max(1) as usize, "écoute"), "v": (f64::from(t.plays.max(1)) / max * 1000.0).round() / 1000.0 })
        };
        self.titles.iter().take(n).map(row).collect()
    }

    /// Les écrans du récap de l'année. Un écran sans matière n'est pas montré.
    fn slides(&self, period: Period, name: &str, started: NaiveDate, today: NaiveDate) -> Vec<Value> {
        let year = period.id();
        let mut out = vec![];
        let hello = if name.is_empty() { format!("Voilà ton empreinte {year}") } else { format!("{name}, voilà ton empreinte {year}") };
        let young = if started >= period.first() && (period.shift(1).first() - started).num_days() < 60 {
            format!(" Tes écoutes sont notées depuis le {}, alors ce premier dessin est tout jeune.", day_of_month(started))
        } else {
            String::new()
        };
        out.push(json!({ "kind": "print", "bg": "#14284A", "title": hello, "text": format!("{} chaque couleur un artiste.{young}", if self.year.is_some() { "De janvier à décembre, chaque pic est un moment de ton année," } else { "Chaque pic est une heure de ta journée," }), "print": self.print(&[3, 2, 1, 0]) }));

        let long = days(self.days.len());
        let (d, h, s) = self.peak;
        let text = if s >= 50.0 * 60.0 {
            format!("{}, tu n’as presque pas arrêté : {}\u{a0}minutes sur\u{a0}60 entre {} et {}.", capital(&day_name(d)), (s / 60.0).round(), hour(h), hour(h + 1))
        } else {
            let (d, s) = self.days.iter().max_by(|a, b| a.1.total_cmp(&b.1)).copied().unwrap_or_default();
            format!("Ta plus grosse journée : {}, avec {}.", day_name(d), duration(s))
        };
        out.push(json!({ "kind": "time", "bg": "#10453C", "title": format!("{} de musique en {long}", duration(self.total)), "text": text, "bars": self.bars(period, today) }));

        if let Some(a) = self.artists.first() {
            let title = if self.share_of_top() >= 0.15 { format!("{} est partout chez toi", a.name) } else { format!("Ton artiste de l’année : {}", a.name) };
            let p = self.proportion().map_or(String::new(), |p| format!(", {p}"));
            out.push(json!({ "kind": "artist", "bg": "#1D3A66", "title": title, "text": format!("En bleu, sa place dans ton empreinte : {}, {}{p}.", duration(a.secs), count(a.tracks, "titre")), "print": self.print(&[3, 0]) }));
        }

        if let Some(styles) = self.style() {
            let row = |(s, c): (&Style, &str)| json!({ "name": s.name, "time": duration(s.secs), "v": (s.secs / styles[0].secs * 1000.0).round() / 1000.0, "color": c });
            let rows: Vec<Value> = styles.iter().zip(STYLE_COLORS).map(row).collect();
            out.push(json!({ "kind": "styles", "bg": "#3B2A5C", "title": format!("Ton style de l’année\u{a0}: {}", lower(styles[0].name).replace(' ', "\u{a0}")), "text": self.style_text(styles), "styles": rows }));
        }

        let five: Vec<&Listen> = self.titles.iter().take(5).map(|t| &self.listens[t.listen]).collect();
        if let (Some(first), Some(a)) = (self.titles.first(), self.artists.first()) {
            let has = |l: &Listen| l.names.iter().any(|n| n.0.to_lowercase() == a.name.to_lowercase());
            let k = five.iter().filter(|l| has(l)).count();
            let text = if k >= 2 {
                let lead = five[0].names.first().map_or("", |n| &n.0);
                let twist = if has(five[0]) { String::new() } else { format!(" Mais c’est {lead} qui prend la tête.") };
                format!("{} sont {}.{twist}", capital(&word(k)), of(&a.name))
            } else {
                format!("Le premier, {}, tu l’as écouté {}\u{a0}fois.", five[0].title, first.plays.max(1))
            };
            let title = if five.len() == 1 { "Ton titre de l’année".into() } else { format!("Tes {} titres de l’année", word(five.len())) };
            out.push(json!({ "kind": "titles", "bg": "#14284A", "title": title, "text": text, "titles": self.tracks_json(5) }));
        }
        if let Some(r) = self.road() {
            // Les trajets d'avant cette marque sont dans le journal, mais rien ne les distingue.
            let first = self.listens.iter().filter(|l| l.car).map(|l| l.start).min_by(f64::total_cmp).filter(|&s| s >= period.bounds().0);
            let since = first.map_or(String::new(), |s| format!(" Tes trajets sont comptés depuis le {}.", day_of_month(at(s).date())));
            let max = r.titles[0].0;
            let rows: Vec<Value> = r.titles.iter().take(4).map(|&(s, i)| json!({ "track": self.listens[i].raw_track(), "time": duration(s), "v": (s / max * 1000.0).round() / 1000.0 })).collect();
            // Même dessin que les titres de l'année : les apps déjà installées savent le montrer.
            out.push(json!({ "kind": "titles", "icon": "car", "bg": "#143F52", "title": format!("{} en\u{a0}voiture", duration(r.secs)), "text": format!("{}{since}", r.text()), "titles": rows }));
        }
        if let Some(n) = self.night() {
            let h = at(n.tracks[0].0).hour();
            let title = if h == 0 { "Et après minuit, il\u{a0}y\u{a0}avait ça".into() } else { format!("Et à {} du matin, il\u{a0}y\u{a0}avait ça", hour(h)) };
            let rows: Vec<Value> = n.tracks.iter().take(3).map(|(t, i)| json!({ "at": format!("{}\u{a0}h\u{a0}{:02}", at(*t).hour(), at(*t).minute()), "track": self.listens[*i].raw_track() })).collect();
            let text = format!("{}. {}\u{a0}minutes en pleine nuit.", capital(&day_name(n.date)), (n.secs / 60.0).round());
            out.push(json!({ "kind": "night", "bg": "#06090F", "title": title, "text": text, "tracks": rows }));
        }
        if let Some(r) = self.repeat(period.bounds()) {
            let l = &self.listens[r.listen];
            let text = format!("{}, pendant {}.", capital(&day_name(at(r.start).date())), duration(r.secs));
            out.push(json!({ "kind": "loop", "bg": "#3A2C10", "title": format!("{}, {} fois de suite", l.title, word(r.plays as usize)), "text": text, "count": r.plays, "track": l.raw_track() }));
        }
        let next = period.shift(1).id();
        let bye = if young.is_empty() { format!("Ton empreinte {next} commence le 1er\u{a0}janvier.") } else { format!("En {next}, ton empreinte aura douze mois pour grandir.") };
        out.push(json!({ "kind": "card", "bg": "#0B1018", "title": "Rendez-vous l’an prochain", "text": bye }));
        out
    }
}

/// « une journée », « trois jours », « 24 jours ».
fn days(n: usize) -> String {
    match n {
        1 => "une journée".into(),
        2..=10 => format!("{} jours", word(n)),
        _ => format!("{n}\u{a0}jours"),
    }
}

/// « 22 décembre »
fn day_of_month(d: NaiveDate) -> String {
    day_name(d).split_once(' ').map(|x| x.1.to_string()).unwrap_or_default()
}

/// Tes empreintes mois par mois : douze cases, depuis le début du journal ou de l'année.
fn collection(listens: &[Listen], known: &Styles, year: Period, started: NaiveDate, today: NaiveDate) -> Vec<Value> {
    let mut m = Period::holding(year.first().max(started));
    let mut out = vec![];
    for _ in 0..12 {
        let mut o = json!({ "period": m.id(), "label": m.label() });
        if m.first() <= today {
            let s = stats(listens, known, m);
            if s.total >= ENOUGH {
                o["title"] = json!(s.headline(m));
                o["print"] = s.print(&[3, 2, 1, 0]);
            }
        }
        out.push(o);
        m = m.shift(1);
    }
    out
}

fn build(listens: &[Listen], known: &Styles, period: Period, name: &str, today: NaiveDate) -> Value {
    let started = listens.iter().map(|l| l.start).min_by(f64::total_cmp).map_or(today, |t| at(t).date());
    let (first, current) = match period {
        Period::Year(_) => (Period::Year(started.year()), Period::Year(today.year())),
        _ => (Period::holding(started), Period::holding(today)),
    };
    let s = stats(listens, known, period);
    let mut o = json!({
        "period": period.id(), "label": period.label(), "month": Period::holding(today).id(), "year": today.year().to_string(),
        "previous": (period.first() > first.first()).then(|| period.shift(-1).id()),
        "next": (period.first() < current.first()).then(|| period.shift(1).id()),
        "enough": s.total >= ENOUGH,
    });
    if matches!(period, Period::Year(_)) {
        o["prints"] = json!(collection(listens, known, period, started, today));
    }
    if s.total < ENOUGH {
        let label = match period {
            Period::Month(_, m) => capital(MONTHS[m as usize - 1]),
            Period::Year(y) => y.to_string(),
        };
        let (title, text) = if period == current {
            (format!("{label} commence à peine"), "Ton empreinte se dessine à partir de 30\u{a0}minutes de musique. Reviens après quelques titres.")
        } else {
            (format!("{label} est resté silencieux"), "Il faut au moins 30\u{a0}minutes de musique pour dessiner une empreinte.")
        };
        o["title"] = json!(title);
        o["text"] = json!(text);
        return o;
    }
    let since = if started >= period.first() && started > period.first() {
        format!("Calculé avec tes écoutes depuis le {}, le premier jour noté. ", day_of_month(started))
    } else {
        String::new()
    };
    let max = s.artists.first().map_or(1.0, |a| a.secs);
    let artist = |(i, a): (usize, &Artist)| {
        let top = &listens[a.top];
        json!({ "name": a.name, "time": duration(a.secs), "tracks": count(a.tracks, "titre"), "v": (a.secs / max * 1000.0).round() / 1000.0, "color": s.color(i), "track": top.raw_track() })
    };
    let more = json!({
        "title": s.headline(period), "text": s.lede(),
        "stats": [[duration(s.total), "d’écoute"], [s.titles.len().to_string(), if s.titles.len() > 1 { "titres" } else { "titre" }], [s.artists.len().to_string(), if s.artists.len() > 1 { "artistes" } else { "artiste" }], [count(s.days.len(), "jour"), "avec de la musique"]],
        "print": s.print(&[3, 2, 1, 0]),
        "artists": s.artists.iter().take(5).enumerate().map(artist).collect::<Vec<_>>(),
        "titles": s.tracks_json(5),
        "moments": s.moments(period),
        "bars": s.bars(period, today),
        "onair": s.air_json(),
        "style": s.style().map(|l| json!({ "title": l[0].name, "text": s.style_text(l), "styles": s.styles_json(l) })),
        "soundtrack": { "name": format!("ta bande-son {}", match period { Period::Month(_, m) => of(MONTHS[m as usize - 1]), Period::Year(y) => y.to_string() }),
            "tracks": s.titles.iter().filter(|t| t.plays > 0).take(30).map(|t| listens[t.listen].raw_track()).collect::<Vec<_>>() },
        "note": format!("{since}Une minute compte une seule fois, même quand deux titres jouent en même temps. Les soirées ne comptent pas. Les radios et les podcasts comptent dans le temps d’écoute, pas dans les titres ni les artistes.{}", if s.style().is_some() { " Les styles viennent de MusicBrainz et d’Apple Music." } else { "" }),
    });
    o.as_object_mut().unwrap().extend(more.as_object().cloned().unwrap_or_default());
    if matches!(period, Period::Year(_)) {
        let slides = s.slides(period, name, started, today);
        // Avant décembre, l'année n'est pas finie.
        let ready = today >= NaiveDate::from_ymd_opt(period.first().year(), 12, 1).unwrap_or(today);
        o["recap"] = json!({
            "title": if ready { format!("Ton récap {} est prêt", period.id()) } else { format!("Ton année {}, jusqu’ici", period.id()) },
            "text": format!("{} écrans faits de tes écoutes, jusqu’à la carte que tu peux envoyer.", capital(&word(slides.len()))),
        });
        o["slides"] = json!(slides);
    }
    o
}

/// Ce que l'accueil annonce : le récap de l'année du 1er décembre au 15 janvier, sinon le bilan du
/// mois passé pendant sept jours.
fn announced(today: NaiveDate) -> Option<Period> {
    match (today.month(), today.day()) {
        (12, _) => Some(Period::Year(today.year())),
        (1, ..=15) => Some(Period::Year(today.year() - 1)),
        (_, ..=7) => Some(Period::holding(today).shift(-1)),
        _ => None,
    }
}

fn announce(listens: &[Listen], known: &Styles, today: NaiveDate) -> Value {
    let Some(p) = announced(today) else { return Value::Null };
    let s = stats(listens, known, p);
    if s.total < ENOUGH {
        return Value::Null;
    }
    let title = match p {
        Period::Year(y) => format!("Ton récap {y} est prêt"),
        Period::Month(_, m) => format!("Ton bilan {} est prêt", of(MONTHS[m as usize - 1])),
    };
    json!({ "period": p.id(), "title": title, "text": format!("{} de musique, et une empreinte qui n’est qu’à toi.", duration(s.total)), "print": s.print(&[3, 2, 1, 0]) })
}

/* ---------- Routes ---------- */

#[derive(Deserialize)]
pub struct Ask {
    /// `2026-12` ou `2026`.
    #[serde(default)]
    period: String,
    /// Fuseau de l'appareil, par exemple `Europe/Paris`.
    #[serde(default)]
    tz: String,
    #[serde(default)]
    name: String,
    /// Carte : `story` ou `square`.
    #[serde(default)]
    format: String,
}

const BAD_PERIOD: Error = Error(StatusCode::BAD_REQUEST, "Période invalide");

/// Tout le journal des écoutes, à l'heure du fuseau, les styles connus et l'heure qu'il est là-bas.
/// `air` : avec le temps de radio et de podcast, pour le bilan ; sans, pour tout ce qui parle de goûts.
pub async fn read(app: &Shared, user: &User, tz: &str, air: bool) -> Result<(Vec<Listen>, Styles, f64), Error> {
    let db = app.pool.get().await?;
    let tz = if tz.is_empty() { "Europe/Paris" } else { tz };
    let known = db.query_opt("SELECT 1 FROM pg_timezone_names WHERE name = $1", &[&tz]).await?;
    let tz = if known.is_some() { tz } else { "Europe/Paris" };
    let now: f64 = db.query_one("SELECT extract(epoch FROM now() AT TIME ZONE $1::text)::float8", &[&tz]).await?.get(0);
    // Un champ d'un type inattendu ne doit pas faire échouer toute la requête.
    let rows = db
        .query(
            "SELECT extract(epoch FROM to_timestamp((data->>'at')::float8 / 1000) AT TIME ZONE $2::text)::float8, (data->>'played')::float8,
                CASE WHEN jsonb_typeof(data->'duration') = 'number' THEN (data->>'duration')::float8 ELSE 0 END,
                coalesce(data->>'device', ''), coalesce(data->'track'->>'id', ''), coalesce(data->'track'->>'title', ''),
                coalesce(data->'track'->>'artist', ''), (data->'track')::text,
                coalesce(data->'car' = 'true'::jsonb, false), data->>'type' = 'onair'
             FROM events
             WHERE user_id = $1 AND (data->>'type' = 'listen' OR ($3 AND data->>'type' = 'onair')) AND jsonb_typeof(data->'at') = 'number'
                AND jsonb_typeof(data->'played') = 'number' AND jsonb_typeof(data->'track') = 'object'
                AND (data->>'at')::float8 BETWEEN 1e12 AND 4e12
             ORDER BY seq",
            &[&user.id, &tz, &air],
        )
        .await?;
    let listen = |r: &tokio_postgres::Row| {
        let (end, played): (f64, f64) = (r.get(0), r.get(1));
        Listen { start: end - played.clamp(0.0, 86_400.0), end, duration: r.get(2), device: r.get(3), id: r.get(4), title: r.get(5), artist: r.get(6), track: r.get(7), car: r.get(8), air: r.get(9), names: vec![], key: String::new() }.named()
    };
    let listens = rows.iter().map(listen).filter(|l| !l.id.is_empty() && l.end > l.start).collect();
    Ok((listens, Styles::read(&db).await?, now))
}

/// Le calcul prend quelques dizaines de millisecondes pour une année : hors des tâches du serveur.
async fn work<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, Error> {
    tokio::task::spawn_blocking(f).await.map_err(|e| {
        tracing::error!("bilan : {e}");
        Error(StatusCode::INTERNAL_SERVER_ERROR, "Bilan impossible à calculer")
    })
}

pub async fn show(State(app): State<Shared>, user: User, Query(ask): Query<Ask>) -> Result<Json<Value>, Error> {
    let period = Period::parse(&ask.period).ok_or(BAD_PERIOD)?;
    let (listens, known, now) = read(&app, &user, &ask.tz, true).await?;
    let name: String = ask.name.trim().chars().take(24).collect();
    Ok(Json(work(move || build(&listens, &known, period, &name, at(now).date())).await?))
}

/// L'annonce de l'accueil, ou `null`.
pub async fn home(State(app): State<Shared>, user: User, Query(ask): Query<Ask>) -> Result<Json<Value>, Error> {
    let (listens, known, now) = read(&app, &user, &ask.tz, true).await?;
    Ok(Json(work(move || announce(&listens, &known, at(now).date())).await?))
}

/// Les styles du plus au moins écouté : `styles` pour la recherche, `all` pour choisir ceux qu'on coupe.
pub async fn styles(State(app): State<Shared>, user: User) -> Result<Json<Value>, Error> {
    let (listens, known, _) = read(&app, &user, "", false).await?;
    Ok(Json(work(move || json!({ "styles": ranked(&listens, &known, styles::wide), "all": styles::all(ranked(&listens, &known, |s| s)) })).await?))
}

/// La carte à partager, en PNG.
pub async fn card(State(app): State<Shared>, user: User, Query(ask): Query<Ask>) -> Result<impl IntoResponse, Error> {
    let period = Period::parse(&ask.period).ok_or(BAD_PERIOD)?;
    let (listens, known, _) = read(&app, &user, &ask.tz, true).await?;
    let name: String = ask.name.trim().chars().take(24).collect();
    let png = work(move || {
        let s = stats(&listens, &known, period);
        if s.total < ENOUGH {
            return None;
        }
        let h = s.window();
        let layers = [3, 2, 1, 0].into_iter().filter(|&l| l == OTHERS || l < s.leaders.len()).map(|l| (COLORS[l], s.wave[l])).collect();
        let ticks = s.year.map(year_ticks);
        crate::card::render(&crate::card::Card {
            title: if name.is_empty() { "Mon empreinte".into() } else { format!("L’empreinte {}", of(&name)) },
            when: period.label(),
            text: format!("{} de musique, surtout {}", duration(s.total), day_part(h + 1)),
            rows: s.artists.iter().take(3).map(|a| (a.name.clone(), duration(a.secs))).collect(),
            layers,
            ticks,
            square: ask.format == "square",
        })
    })
    .await?
    .ok_or(Error(StatusCode::NOT_FOUND, "Pas assez d'écoutes pour cette période"))?;
    Ok(([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "no-store")], png))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: f64 = 86_400.0;

    /// Écoute finie `end` secondes après le 1er décembre 2026 à minuit.
    fn listen(end: f64, played: f64, duration: f64, device: &str, title: &str, artist: &str) -> Listen {
        let end = secs(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()) + end;
        let track = json!({ "id": title, "title": title, "artist": artist }).to_string();
        Listen { start: end - played, end, duration, device: device.into(), car: false, air: false, id: title.into(), title: title.into(), artist: artist.into(), track, names: vec![], key: String::new() }.named()
    }
    fn h(day: u32, hour: u32, min: u32) -> f64 {
        (day - 1) as f64 * DAY + (hour * 3600 + min * 60) as f64
    }
    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()
    }
    fn december() -> Vec<Listen> {
        vec![
            listen(h(22, 15, 36), 200.0, 200.0, "pc", "Animals", "Martin Garrix"),
            listen(h(23, 3, 6), 300.0, 300.0, "android", "Follow", "Martin Garrix & Zedd"),
            listen(h(23, 3, 11), 300.0, 300.0, "android", "Smalltown Boy", "Bronski Beat"),
            // En boucle sur le PC de 20 h 10 à 20 h 50, le téléphone joue 10 min au milieu.
            listen(h(23, 20, 50), 2400.0, 400.0, "pc", "Adagio", "Tiësto"),
            listen(h(23, 20, 30), 600.0, 600.0, "android", "Rage", "Onlynumbers"),
        ]
    }

    #[test]
    fn radios_et_podcasts_dans_le_temps_seulement() {
        let air = |end: f64, played: f64, id: &str, title: &str, artist: &str| Listen { air: true, id: id.into(), ..listen(end, played, 0.0, "pc", title, artist) }.named();
        let mut all = december();
        // Une heure de radio en deux tranches et vingt minutes de podcast sur deux épisodes.
        all.extend([
            air(h(20, 9, 0), 1800.0, "radio:fip", "FIP", "Un titre à l’antenne"),
            air(h(20, 9, 30), 1800.0, "radio:fip", "FIP", "Un autre"),
            air(h(21, 8, 10), 600.0, "podcast:1", "Épisode 1", "Les Couilles sur la table"),
            air(h(21, 8, 20), 600.0, "podcast:2", "Épisode 2", "Les Couilles sur la table"),
        ]);
        let period = Period::Month(2026, 12);
        let (plain, known) = (december(), styles());
        let (music, with) = (stats(&plain, &known, period), stats(&all, &known, period));
        assert_eq!(with.total, music.total + 4800.0);
        assert_eq!((with.titles.len(), with.artists.len(), with.styles.len()), (music.titles.len(), music.artists.len(), music.styles.len()));
        assert_eq!(with.hours[OTHERS][8], music.hours[OTHERS][8] + 3000.0);
        assert_eq!(with.hours[0], music.hours[0]);
        let b = build(&all, &styles(), period, "", today());
        let rows: Vec<String> = b["onair"]["rows"].as_array().unwrap().iter().map(|r| format!("{} {} {}", r["name"].as_str().unwrap(), r["tracks"].as_str().unwrap(), r["time"].as_str().unwrap()).replace('\u{a0}', " ")).collect();
        assert_eq!(rows, ["FIP Radio 1 h 00", "Les Couilles sur la table Podcast, 2 épisodes 20 min"]);
        assert_eq!(b["onair"]["text"].as_str().unwrap().replace('\u{a0}', " "), "1 h 00 de radio et 20 min de podcasts, sur 2 h 13 d’écoute.");
        assert_eq!(b["print"][0]["name"], "Autres, radios et podcasts");
        assert!(build(&december(), &styles(), period, "", today())["onair"].is_null());
        assert_eq!(b["titles"], build(&december(), &styles(), period, "", today())["titles"]);
    }

    fn styles() -> Styles {
        Styles::test(&[
            ("titre", "adagio|tiësto", json!({ "trance": 7, "techno": 2 })),
            ("apple", "rage|onlynumbers", json!({ "techno": 1 })),
            ("titre", "smalltown boy|bronski beat", json!({ "hi-nrg": 4, "synthpop": 4 })),
        ])
    }

    #[test]
    fn styles_du_plus_au_moins_ecoute() {
        assert_eq!(ranked(&december(), &styles(), crate::styles::wide), ["Trance", "Techno", "Hi-NRG", "Synth-pop"]);
        // Le punk et l'indie comptent pour le rock.
        let l = [listen(100.0, 60.0, 60.0, "pc", "A", "X"), listen(200.0, 50.0, 60.0, "pc", "B", "Y"), listen(300.0, 80.0, 80.0, "pc", "C", "Z")];
        let known = Styles::test(&[("artiste", "x", json!({ "punk": 1 })), ("artiste", "y", json!({ "indie": 1 })), ("artiste", "z", json!({ "disco": 1 }))]);
        assert_eq!(ranked(&l, &known, crate::styles::wide), ["Rock", "Disco"]);
        assert!(ranked(&[], &known, crate::styles::wide).is_empty());
    }

    #[test]
    fn style_du_mois() {
        let b = build(&december(), &styles(), Period::Month(2026, 12), "", today());
        assert_eq!((&b["style"]["title"], &b["style"]["text"]), (&json!("Trance"), &json!("56\u{a0}% de ton temps, surtout avec Tiësto. Juste derrière\u{a0}: techno.")));
        let rows: Vec<String> = b["style"]["styles"].as_array().unwrap().iter().map(|r| format!("{} {} {}", r["name"].as_str().unwrap(), r["time"].as_str().unwrap(), r["text"].as_str().unwrap()).replace('\u{a0}', " ")).collect();
        assert_eq!(rows, ["Trance 30 min Tiësto", "Techno 10 min Onlynumbers", "Hi-NRG 3 min Bronski Beat", "Synth-pop 3 min Bronski Beat", "Le reste 8 min "]);
        // Trop peu de titres reconnus : on n'en parle pas.
        let b = build(&december(), &Styles::default(), Period::Year(2026), "", today());
        assert_eq!(b["style"], Value::Null);
        assert!(b["slides"].as_array().unwrap().iter().all(|s| s["kind"] != "styles"));
    }

    #[test]
    fn aucun_appareil_nomme() {
        for p in [Period::Month(2026, 12), Period::Year(2026)] {
            let b = build(&december(), &styles(), p, "", today()).to_string();
            assert!(!["téléphone", "ton PC", "le site", "appareil"].iter().any(|w| b.contains(w)), "{b}");
        }
    }

    #[test]
    fn aurore_de_l_annee_de_janvier_a_decembre() {
        // Deux écoutes : mi-mars et fin décembre. L'aurore de l'année les place au fil de l'année, pas à leur heure.
        let l = vec![listen(h(1, 20, 0) - 260.0 * DAY, 600.0, 600.0, "pc", "Mars", "A"), listen(h(28, 9, 0), 1200.0, 1200.0, "pc", "Noël", "B")];
        let s = stats(&l, &styles(), Period::Year(2026));
        assert_eq!(s.wave[OTHERS].iter().sum::<f64>(), 1800.0);
        assert_eq!((s.wave[OTHERS][YEAR_PAD + 4], s.wave[OTHERS][YEAR_PAD + 19], s.wave[OTHERS][0], s.wave[OTHERS][23]), (600.0, 1200.0, 0.0, 0.0));
        let p = s.print(&[3, 2, 1, 0]);
        assert_eq!(p[0]["slots"].as_array().unwrap().len(), 24);
        assert_eq!((p[0]["slots"][2].as_str(), p[0]["slots"][21].as_str(), p[0]["slots"][23].as_str()), (Some("du 1er au 19 janvier"), Some("du 14 au 31 décembre"), Some("du 14 au 31 décembre")));
        assert_eq!(p[0]["slots"][3], json!("du 20 janvier au 6 février"));
        assert_eq!(p[0]["ticks"], json!([[0.083, "Janv."], [0.289, "Avr."], [0.497, "Juil."], [0.707, "Oct."]]));
        // Un mois garde les heures de la journée.
        let m = stats(&l, &styles(), Period::Month(2026, 12));
        assert_eq!((m.wave, m.print(&[3, 2, 1, 0])[0].get("slots")), (m.hours, None));
    }

    #[test]
    fn titres_classes_au_nombre_d_ecoutes() {
        // Un titre de six minutes écouté deux fois ne passe pas devant un titre court écouté trois fois.
        let mut l: Vec<Listen> = (0..2).map(|i| listen(h(3, 10 + i, 0), 360.0, 360.0, "pc", "Long", "A")).collect();
        l.extend((0..3).map(|i| listen(h(4, 10 + i, 0), 150.0, 150.0, "pc", "Court", "B")));
        // À égalité d'écoutes, celui qu'on écoute le plus en entier.
        l.extend((0..3).map(|i| listen(h(5, 10 + i, 0), 160.0, 300.0, "pc", "Coupé", "C")));
        let s = stats(&l, &styles(), Period::Month(2026, 12));
        assert_eq!(s.titles.iter().map(|t| l[t.listen].title.as_str()).collect::<Vec<_>>(), ["Court", "Coupé", "Long"]);
        let rows = s.tracks_json(3);
        assert_eq!((rows[0]["v"].as_f64(), rows[2]["v"].as_f64()), (Some(1.0), Some(0.667)));
    }

    #[test]
    fn une_minute_compte_une_fois() {
        let l = december();
        let s = stats(&l, &styles(), Period::Month(2026, 12));
        assert_eq!(s.total, 200.0 + 600.0 + 2400.0);
        assert_eq!((l[s.titles[0].listen].title.as_str(), s.titles[0].secs, s.titles[0].plays), ("Adagio", 1800.0, 6));
        assert_eq!(s.artists.iter().map(|a| (a.name.as_str(), a.secs)).collect::<Vec<_>>()[..3], [("Tiësto", 1800.0), ("Onlynumbers", 600.0), ("Martin Garrix", 500.0)]);
        assert_eq!(s.hours[OTHERS][20], 2400.0);
        assert_eq!(s.hours[0][20], 1800.0);
    }

    #[test]
    fn coupe_aux_bords_du_mois() {
        // De 23 h 50 le 30 novembre à 0 h 10 le 1er décembre.
        let l = vec![listen(600.0, 1200.0, 1200.0, "pc", "Long", "A")];
        assert_eq!(stats(&l, &styles(), Period::Month(2026, 11)).total, 600.0);
        assert_eq!(stats(&l, &styles(), Period::Month(2026, 12)).total, 600.0);
        assert_eq!(stats(&l, &styles(), Period::Year(2026)).total, 1200.0);
    }

    #[test]
    fn invite_sans_couleur() {
        let l = vec![listen(h(2, 10, 0), 900.0, 300.0, "pc", "Duo", "A, Invité"), listen(h(2, 11, 0), 600.0, 300.0, "pc", "Solo", "B")];
        let s = stats(&l, &styles(), Period::Month(2026, 12));
        let colored: Vec<&str> = s.leaders.iter().map(|&i| s.artists[i].name.as_str()).collect();
        assert_eq!(colored, ["A", "B"]);
        assert_eq!(s.print(&[3, 2, 1, 0]).as_array().unwrap().len(), 3);
    }

    #[test]
    fn phrases_du_mois() {
        let b = build(&december(), &styles(), Period::Month(2026, 12), "Camille", today());
        assert_eq!(b["title"], "Le mois Tiësto");
        assert_eq!(b["text"], "Plus d’une minute sur deux avec ce nom-là. Et tu écoutes surtout le soir, entre 18\u{a0}h et 21\u{a0}h.");
        assert_eq!(b["stats"][0][0], "53\u{a0}min");
        let m: Vec<String> = b["moments"].as_array().unwrap().iter().map(|m| format!("{} / {}", m["title"].as_str().unwrap(), m["text"].as_str().unwrap()).replace('\u{a0}', " ")).collect();
        assert_eq!(m, [
            "Mercredi 23 décembre, 3 h du matin / Follow, puis Smalltown Boy.",
            "Adagio, 6 fois de suite / Mercredi 23 décembre, pendant 40 min.",
            "Ton premier titre noté / Animals, Martin Garrix. Mardi 22 décembre à 15 h 32.",
            "Ta plus grosse journée / Mercredi 23 décembre : 50 min d’écoute.",
        ]);
        assert_eq!((&b["previous"], &b["next"]), (&Value::Null, &Value::Null));
        assert_eq!(b["bars"].as_array().unwrap().len(), 3);
        assert_eq!(b["soundtrack"]["name"], "ta bande-son de décembre");
    }

    #[test]
    fn recap_de_l_annee() {
        let b = build(&december(), &styles(), Period::Year(2026), "Camille", today());
        let kinds: Vec<&str> = b["slides"].as_array().unwrap().iter().map(|s| s["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["print", "time", "artist", "styles", "titles", "night", "loop", "card"]);
        assert_eq!(b["slides"][0]["title"], "Camille, voilà ton empreinte 2026");
        assert_eq!(b["recap"]["title"], "Ton récap 2026 est prêt");
        assert_eq!(b["recap"]["text"], "Huit écrans faits de tes écoutes, jusqu’à la carte que tu peux envoyer.");
        let p = b["prints"].as_array().unwrap();
        assert_eq!((p.len(), &p[0]["period"], &p[1]["period"], &p[1]["print"]), (12, &json!("2026-12"), &json!("2027-01"), &Value::Null));
        // La case de décembre garde les heures de la journée ; l'aurore de l'année va de janvier à décembre.
        assert_eq!(p[0]["print"], build(&december(), &styles(), Period::Month(2026, 12), "", today())["print"]);
        assert!(p[0]["print"][0].get("slots").is_none() && b["print"][0]["slots"][21] == "du 14 au 31 décembre");
    }

    #[test]
    fn temps_en_voiture() {
        let slides = |l: &[Listen]| build(l, &styles(), Period::Year(2026), "", today())["slides"].as_array().unwrap().clone();
        // Sans trajet noté, rien n'en parle.
        assert!(slides(&december()).iter().all(|s| s["icon"] != "car"));
        let mut l = december();
        (l[1].car, l[4].car) = (true, true);
        // « Rage » a joué 10 min en voiture, « Follow » 5 min.
        let all = slides(&l);
        let i = all.iter().position(|s| s["icon"] == "car").unwrap();
        assert_eq!((&all[i - 1]["kind"], &all[i + 1]["kind"]), (&json!("titles"), &json!("night")));
        assert_eq!(all[i]["title"], "15\u{a0}min en\u{a0}voiture");
        assert_eq!(all[i]["text"], "Une journée de route, surtout avec Onlynumbers. Tes trajets sont comptés depuis le 23 décembre.");
        let rows: Vec<_> = all[i]["titles"].as_array().unwrap().iter().map(|t| (t["track"]["title"].as_str().unwrap(), t["v"].as_f64().unwrap())).collect();
        assert_eq!(rows, [("Rage", 1.0), ("Follow", 0.5)]);
        let b = build(&l, &styles(), Period::Month(2026, 12), "", today());
        let m = b["moments"].as_array().unwrap().iter().find(|m| m["kind"] == "car").unwrap();
        assert_eq!((&m["title"], &m["text"]), (&json!("15\u{a0}min en voiture"), &json!("Une journée de route, surtout avec Onlynumbers.")));
    }

    #[test]
    fn pas_assez_d_ecoutes() {
        let b = build(&december(), &styles(), Period::Month(2027, 1), "", NaiveDate::from_ymd_opt(2027, 1, 2).unwrap());
        assert_eq!((&b["enough"], &b["title"], &b["previous"]), (&json!(false), &json!("Janvier commence à peine"), &json!("2026-12")));
        assert_eq!(build(&[], &styles(), Period::Year(2026), "", today())["enough"], false);
    }

    #[test]
    fn annonce_de_l_accueil() {
        let d = |y, m, d| announced(NaiveDate::from_ymd_opt(y, m, d).unwrap()).map(Period::id);
        assert_eq!(d(2026, 12, 24).as_deref(), Some("2026"));
        assert_eq!(d(2027, 1, 15).as_deref(), Some("2026"));
        assert_eq!(d(2027, 1, 16), None);
        assert_eq!(d(2027, 3, 7).as_deref(), Some("2027-02"));
        assert_eq!(d(2027, 3, 8), None);
        assert_eq!(announce(&december(), &styles(), today())["title"], "Ton récap 2026 est prêt");
        assert_eq!(announce(&[], &styles(), today()), Value::Null);
    }

    /// Une année entière doit rester rapide.
    #[test]
    fn annee_pleine() {
        let l: Vec<Listen> = (0..30_000).map(|i| listen(i as f64 * 900.0 - 300.0 * DAY, 200.0, 210.0, "pc", &format!("T{}", i % 700), &format!("A{}", i % 90))).collect();
        let t = std::time::Instant::now();
        let b = build(&l, &styles(), Period::Year(2026), "", today());
        assert_eq!(b["slides"][1]["bars"].as_array().unwrap().len(), 11);
        assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
    }
}
