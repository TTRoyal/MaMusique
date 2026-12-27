//! Ce que tes écoutes disent d'un artiste, par son style : l'écoutes-tu souvent, et l'écoutes-tu
//! plutôt à ce moment-ci (heure, semaine ou week-end, voiture) ? Les apps ajoutent ces deux notes à
//! celles qu'elles calculent (reco/algo.rs, Reco.kt, reco.js) ; les règles des styles restent ici.

use crate::bilan::{self, Listen};
use crate::styles::{self, Styles};
use crate::{auth::User, error::Error, Shared};
use axum::{extract::State, http::StatusCode, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const DAY: f64 = 86_400.0;
/// Comme dans les apps, une écoute compte moitié moins au bout de ce nombre de jours.
const HALF_LIFE_DAYS: f64 = 30.0;
/// Temps d'écoute à partir duquel une note pèse plus de la moitié de sa valeur.
const TRUST: f64 = 3600.0;
/// Poids d'une écoute faite l'autre partie de la semaine, ou pas en voiture quand tu y es (et l'inverse).
const ELSEWHERE: f64 = 0.3;
/// Une journée finit à 5 h : la nuit du vendredi au samedi est encore vendredi.
const NIGHT: f64 = 5.0 * 3600.0;

const MAX_ARTISTS: usize = 1500;
/// Artistes au style encore inconnu cherchés à chaque demande, et temps laissé à cette recherche.
const MAX_NEW: usize = 80;
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Deserialize, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
enum When {
    /// À cette heure-ci.
    Now,
    /// N'importe quand aujourd'hui.
    Today,
    /// Sans moment précis.
    #[default]
    Any,
}

#[derive(Deserialize)]
pub struct Ask {
    /// Noms en minuscules, les plus utiles d'abord.
    artists: Vec<String>,
    #[serde(default)]
    when: When,
    #[serde(default)]
    car: bool,
    #[serde(default)]
    tz: String,
}

/// 0 lundi … 6 dimanche. Le 1er janvier 1970 était un jeudi.
fn weekend(t: f64) -> bool {
    (((t - NIGHT) / DAY).floor() + 3.0).rem_euclid(7.0) >= 5.0
}

/// Combien une écoute faite à `t` ressemble à maintenant, de 0 à 1.
fn alike(t: f64, car: bool, now: f64, when: When, in_car: bool) -> f64 {
    let hour = if when == When::Now {
        let apart = ((t - now) / 3600.0).rem_euclid(24.0);
        (1.0 - (apart.min(24.0 - apart) - 1.0) / 3.0).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let same = |b: bool| if b { 1.0 } else { ELSEWHERE };
    // Le mix du jour s'écoute partout : la voiture ne compte que pour la suite immédiate.
    hour * same(weekend(t) == weekend(now)) * if when == When::Now { same(car == in_car) } else { 1.0 }
}

type Secs<'a> = HashMap<&'a str, f64>;

/// Pour chaque artiste au style connu : [style, moment], de -1 à 1. 0 : rien à en dire.
fn notes(listens: &[Listen], known: &Styles, now: f64, when: When, car: bool, artists: &[String]) -> HashMap<String, [f64; 2]> {
    let mut titles: HashMap<&str, Vec<(&'static str, f64)>> = HashMap::new();
    let (mut all, mut here): (Secs, Secs) = Default::default();
    let mut own: HashMap<&str, Secs> = HashMap::new();
    for (a, b, i) in bilan::share(listens, f64::MIN, f64::MAX) {
        let l = &listens[i];
        let Some(artist) = l.names.first() else { continue };
        let found = titles.entry(&l.key).or_insert_with(|| known.of(&l.title, &l.names.iter().map(|n| n.1.as_str()).collect::<Vec<_>>()));
        let middle = (a + b) / 2.0;
        let secs = (b - a) * 0.5f64.powf(((now - middle) / DAY).max(0.0) / HALF_LIFE_DAYS);
        let near = secs * alike(middle, l.car, now, when, car);
        for &(style, part) in found.iter() {
            let style = styles::wide(style);
            *all.entry(style).or_default() += secs * part;
            *here.entry(style).or_default() += near * part;
            *own.entry(&artist.1).or_default().entry(style).or_default() += secs * part;
        }
    }
    let sum = |m: &Secs| m.values().sum::<f64>();
    let (total, near) = (sum(&all), sum(&here));
    if total <= 0.0 {
        return HashMap::new();
    }
    let most = all.values().copied().fold(0.0, f64::max);
    let taste = |s: &str| (2.0 * (all.get(s).copied().unwrap_or(0.0) / most).sqrt() - 1.0) * total / (total + TRUST);
    let moment = |s: &str| {
        let usual = all.get(s).copied().unwrap_or(0.0) / total;
        if when == When::Any || usual <= 0.0 {
            return 0.0;
        }
        // Peu d'écoutes à ce moment : on reste près de l'habitude.
        let now = (here.get(s).copied().unwrap_or(0.0) + TRUST * usual) / (near + TRUST);
        (now / usual).log2().clamp(-1.0, 1.0)
    };
    let round = |x: f64| (x * 1000.0).round() / 1000.0;
    let note = |artist: &String| {
        // Les titres écoutés disent mieux le style que les étiquettes de l'artiste.
        let parts: Vec<(&str, f64)> = match own.get(artist.as_str()) {
            Some(m) => m.iter().map(|(s, x)| (*s, x / sum(m))).collect(),
            None => known.of("", &[artist]).into_iter().map(|(s, x)| (styles::wide(s), x)).collect(),
        };
        let mean = |f: &dyn Fn(&str) -> f64| round(parts.iter().map(|(s, x)| f(s) * x).sum());
        (!parts.is_empty()).then(|| (artist.clone(), [mean(&taste), mean(&moment)]))
    };
    artists.iter().filter_map(note).collect()
}

/// Cherche les artistes au style encore inconnu, sans faire attendre longtemps.
async fn find(app: &Shared, known: &mut Styles, artists: impl Iterator<Item = &String>) -> Result<(), Error> {
    let mut seen = HashSet::new();
    let new: Vec<String> = artists.filter(|a| !a.trim().is_empty() && a.len() <= 100 && known.unasked(a) && seen.insert(a.as_str())).take(MAX_NEW).cloned().collect();
    if new.is_empty() {
        return Ok(());
    }
    let search = app.clone();
    // La recherche continue après la réponse : ces styles serviront la prochaine fois.
    let task = tokio::spawn(async move {
        if let Err(e) = styles::find_artists(&search, &new).await {
            tracing::warn!("styles d'artistes : {e}");
        }
    });
    let _ = tokio::time::timeout(PATIENCE, task).await;
    *known = Styles::read(&app.pool.get().await?).await?;
    Ok(())
}

pub async fn tastes(State(app): State<Shared>, user: User, Json(ask): Json<Ask>) -> Result<Json<Value>, Error> {
    if ask.artists.len() > MAX_ARTISTS || ask.artists.iter().any(|a| a.contains('\0')) {
        return Err(Error(StatusCode::BAD_REQUEST, "Liste d'artistes invalide"));
    }
    let (listens, mut known, now) = bilan::read(&app, &user, &ask.tz, false).await?;
    find(&app, &mut known, ask.artists.iter()).await?;
    let notes = tokio::task::spawn_blocking(move || notes(&listens, &known, now, ask.when, ask.car, &ask.artists)).await;
    let notes = notes.map_err(|e| {
        tracing::error!("goûts : {e}");
        Error(StatusCode::INTERNAL_SERVER_ERROR, "Goûts impossibles à calculer")
    })?;
    Ok(Json(json!({ "artists": notes })))
}

#[derive(Deserialize)]
pub struct Named {
    id: String,
    title: String,
    artist: String,
}
#[derive(Deserialize)]
pub struct Tracks {
    tracks: Vec<Named>,
}

/// Les styles de ces titres, pour sauter ceux que tu as coupés. Un titre absent de la réponse n'est
/// pas encore connu : à redemander un peu plus tard.
pub async fn styles_of(State(app): State<Shared>, _: User, Json(ask): Json<Tracks>) -> Result<Json<Value>, Error> {
    if ask.tracks.len() > MAX_ARTISTS || ask.tracks.iter().any(|t| t.artist.contains('\0')) {
        return Err(Error(StatusCode::BAD_REQUEST, "Liste de titres invalide"));
    }
    let artists: Vec<Vec<String>> = ask.tracks.iter().map(|t| bilan::artists_of(&t.artist).into_iter().map(|a| a.1).collect()).collect();
    let mut known = Styles::read(&app.pool.get().await?).await?;
    find(&app, &mut known, artists.iter().filter_map(|a| a.first())).await?;
    let found = ask.tracks.iter().zip(&artists).filter_map(|(t, a)| {
        let names = known.names(&t.title, &a.iter().map(String::as_str).collect::<Vec<_>>())?;
        Some((t.id.clone(), json!(names)))
    });
    Ok(Json(json!({ "tracks": found.collect::<serde_json::Map<_, _>>() })))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lundi 21 décembre 2026 à minuit.
    const MONDAY: f64 = 20_808.0 * DAY;

    fn listen(day: f64, hour: f64, minutes: f64, artist: &str, car: bool) -> Listen {
        let start = MONDAY + day * DAY + hour * 3600.0;
        let text = format!("{artist} {day} {hour}");
        Listen { start, end: start + minutes * 60.0, duration: minutes * 60.0, device: "android".into(), air: false, id: text.clone(), title: text, artist: artist.into(), track: String::new(), car, names: vec![], key: String::new() }.named()
    }
    fn known() -> Styles {
        let tag = |n, t: &str| ("artiste", n, json!({ t: 3 }));
        Styles::test(&[tag("calme", "ambient"), tag("fort", "techno"), tag("autre calme", "ambient"), tag("autre fort", "techno"), tag("jamais", "country")])
    }
    fn ask(l: &[Listen], now: f64, when: When, car: bool) -> impl Fn(&str) -> [f64; 2] {
        let names = ["calme", "fort", "autre calme", "autre fort", "jamais", "inconnu"].map(String::from);
        let n = notes(l, &known(), now, when, car, &names);
        assert!(!n.contains_key("inconnu"));
        move |a| n[a]
    }
    /// Du calme le matin, du fort le soir, du lundi au jeudi.
    fn week() -> Vec<Listen> {
        (0..4).flat_map(|d| [listen(d as f64, 8.0, 60.0, "Calme", false), listen(d as f64, 21.0, 120.0, "Fort", false)]).collect()
    }

    #[test]
    fn les_styles_les_plus_ecoutes_d_abord() {
        let n = ask(&week(), MONDAY + 4.0 * DAY, When::Any, false);
        assert!(n("autre fort")[0] > n("autre calme")[0] && n("autre calme")[0] > n("jamais")[0]);
        assert!(n("jamais")[0] < 0.0 && n("autre fort")[1] == 0.0);
        assert_eq!(n("fort"), n("autre fort"));
        assert!(notes(&[], &known(), MONDAY, When::Now, false, &["fort".into()]).is_empty());
    }

    #[test]
    fn l_heure_change_le_choix() {
        let friday = MONDAY + 4.0 * DAY;
        let (morning, evening) = (ask(&week(), friday + 8.5 * 3600.0, When::Now, false), ask(&week(), friday + 22.0 * 3600.0, When::Now, false));
        assert!(morning("autre calme")[1] > 0.5 && morning("autre fort")[1] < -0.5);
        assert!(evening("autre calme")[1] < -0.5 && evening("autre fort")[1] > 0.2);
        // Jamais écouté : l'heure n'en dit rien.
        assert_eq!(morning("jamais")[1], 0.0);
        // En plein après-midi, aucune écoute à comparer.
        assert_eq!(ask(&week(), friday + 14.5 * 3600.0, When::Now, false)("fort")[1], 0.0);
    }

    #[test]
    fn semaine_et_week_end() {
        assert!(!weekend(MONDAY + 5.0 * DAY + 3.0 * 3600.0) && weekend(MONDAY + 5.0 * DAY + 6.0 * 3600.0));
        assert!(weekend(MONDAY + 7.0 * DAY + 3600.0) && !weekend(MONDAY + 7.0 * DAY + 6.0 * 3600.0));
        let l = [listen(0.0, 14.0, 180.0, "Calme", false), listen(5.0, 14.0, 180.0, "Fort", false)];
        assert!(ask(&l, MONDAY + 6.0 * DAY + 9.0 * 3600.0, When::Today, false)("fort")[1] > 0.0);
        assert!(ask(&l, MONDAY + 7.0 * DAY + 9.0 * 3600.0, When::Today, false)("fort")[1] < 0.0);
    }

    #[test]
    fn en_voiture() {
        let l = [listen(0.0, 14.0, 90.0, "Calme", false), listen(1.0, 14.0, 90.0, "Fort", true)];
        let now = MONDAY + 2.0 * DAY + 14.0 * 3600.0;
        assert!(ask(&l, now, When::Now, true)("fort")[1] > 0.1);
        assert!(ask(&l, now, When::Now, false)("fort")[1] < -0.1);
        assert_eq!(ask(&l, now, When::Today, true)("fort")[1], ask(&l, now, When::Today, false)("fort")[1]);
    }
}
