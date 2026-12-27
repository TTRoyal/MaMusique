//! Styles coupés : leurs titres sont sautés jusqu'au prochain 5 h du matin, comme la pause des
//! recommandations. Mêmes règles que web/public/js/cuts.js et reco/StyleCuts.kt.

use crate::api::Api;
use crate::api::models::Track;
use crate::store::settings;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Réglage partagé : les styles choisis, séparés par « | » et gardés pour la prochaine fois.
pub const STYLES: &str = "muted_styles";
/// Réglage partagé : fin de la coupure (ms), 0 quand il n'y en a pas.
pub const UNTIL: &str = "styles_pause_until";
/// Réglage partagé : montrer le style des titres, sur les pochettes et dans les listes.
pub const SHOW: &str = "show_style";
/// Le serveur cherche un style inconnu en quelques secondes : on redemande ensuite.
const AGAIN: Duration = Duration::from_secs(45);

/// Ce qui est coupé en ce moment ; vide quand rien ne l'est.
#[derive(Clone, Default, PartialEq)]
pub struct Cuts(Vec<String>);

impl Cuts {
    pub fn now() -> Self {
        Cuts(if on() { chosen() } else { vec![] })
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Le style coupé de ce titre, ou rien s'il passe (style pas trouvé compris).
    pub fn why(&self, t: &Track) -> Option<String> {
        if self.0.is_empty() || t.is_on_air() {
            return None;
        }
        KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(&t.id)?.iter().find(|s| self.0.contains(s)).cloned()
    }
}

pub fn shown() -> bool {
    settings().get_bool(SHOW).unwrap_or(true)
}

/// Le style de ce titre, à montrer : le plus précis d'abord. Rien s'il n'est pas trouvé, ou si le réglage est coupé.
pub fn style(t: &Track) -> Option<String> {
    if t.is_on_air() || !shown() {
        return None;
    }
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(&t.id)?.first().cloned()
}

pub fn on() -> bool {
    settings().get_f64(UNTIL).is_some_and(|until| until > super::log::now_ms() as f64)
}

pub fn chosen() -> Vec<String> {
    let list = settings().get(STYLES).and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    list.split('|').filter(|s| !s.is_empty()).map(str::to_string).collect()
}

pub fn set(cut: bool) {
    crate::shared::set(UNTIL, if cut { super::pause::next_five() } else { 0 });
}

pub fn toggle(style: &str) {
    let mut list = chosen();
    match list.iter().position(|s| s == style) {
        Some(i) => drop(list.remove(i)),
        None => list.push(style.to_string()),
    }
    crate::shared::set(STYLES, list.join("|"));
}

static KNOWN: LazyLock<Mutex<HashMap<String, Vec<String>>>> = LazyLock::new(Mutex::default);
static ASKED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Mutex::default);

fn remember(styles: &Value) {
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    for (id, names) in styles.as_object().into_iter().flatten() {
        known.insert(id.clone(), names.as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_string)).collect());
    }
}

/// Y a-t-il des styles à demander pour ces titres ?
pub fn unknown(tracks: &[Track]) -> bool {
    let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    tracks.iter().any(|t| to_ask(t, &known, &asked))
}

fn to_ask(t: &Track, known: &HashMap<String, Vec<String>>, asked: &HashMap<String, Instant>) -> bool {
    !t.is_on_air() && !known.contains_key(&t.id) && asked.get(&t.id).is_none_or(|at| at.elapsed() > AGAIN)
}

/// Demande au serveur les styles pas encore connus de ces titres, et attend. Sans réponse, ils passent.
pub fn learn(api: &Api, tracks: &[Track]) {
    let ask: HashMap<&str, &Track> = {
        let known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let ask: HashMap<&str, &Track> = tracks.iter().filter(|t| to_ask(t, &known, &asked)).take(1500).map(|t| (t.id.as_str(), t)).collect();
        asked.extend(ask.keys().map(|id| (id.to_string(), Instant::now())));
        ask
    };
    if ask.is_empty() {
        return;
    }
    let tracks: Vec<Value> = ask.values().map(|t| json!({ "id": t.id, "title": t.title, "artist": t.artist })).collect();
    if let Ok(v) = crate::server::call(api, reqwest::Method::POST, "/v1/styles", Some(&json!({ "tracks": tracks })), 15) {
        remember(&v["tracks"]);
    }
}

/// Les styles à proposer : les plus écoutés et ceux déjà choisis, ou tous.
pub fn offer(all: &[String], every: bool, picked: &[String], few: usize) -> Vec<String> {
    let list = all.iter().chain(picked.iter().filter(|s| !all.contains(s)));
    list.enumerate().filter(|(i, s)| every || *i < few.min(all.len()) || picked.contains(s)).map(|(_, s)| s.clone()).collect()
}

#[cfg(test)]
pub fn know(id: &str, style: &str) {
    remember(&json!({ id: [style] }));
}

#[cfg(test)]
impl Cuts {
    pub fn of(styles: &[&str]) -> Self {
        Cuts(styles.iter().map(|s| s.to_string()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mêmes cas que web/test/cuts.test.mjs.
    #[test]
    fn names_the_cut_style() {
        remember(&json!({ "cut-a": ["Hard techno", "Techno"], "cut-b": ["Techno"], "cut-c": [] }));
        let t = |id: &str| Track { id: id.into(), ..Default::default() };
        let why = |cut: &[&str], id: &str| Cuts::of(cut).why(&t(id));
        assert_eq!(why(&["Hard techno"], "cut-a").as_deref(), Some("Hard techno"));
        for id in ["cut-b", "cut-c", "cut-d"] {
            assert_eq!(why(&["Hard techno"], id), None);
        }
        assert_eq!(why(&["Rap", "Techno"], "cut-a").as_deref(), Some("Techno"));
        assert_eq!(why(&["Rap", "Techno"], "cut-b").as_deref(), Some("Techno"));
        assert_eq!(why(&[], "cut-a"), None);
        assert_eq!(["cut-a", "cut-c", "cut-d"].map(|id| style(&t(id))), [Some("Hard techno".to_string()), None, None]);
    }

    #[test]
    fn offers_the_most_played_and_the_picked() {
        let list = |s: &str| s.chars().map(|c| c.to_string()).collect::<Vec<_>>();
        assert_eq!(offer(&list("ABCD"), false, &list("D"), 2), list("ABD"));
        assert_eq!(offer(&list("ABCD"), true, &[], 2), list("ABCD"));
        assert_eq!(offer(&[], false, &list("D"), 2), list("D"));
    }
}
