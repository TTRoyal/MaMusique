//! « Récemment écoutés » : ce qui a démarré ici (history.json), réuni avec les écoutes du journal,
//! qui contient aussi celles des autres appareils. Mêmes règles sur Android (player/PlayHistory.kt)
//! et sur le web (`recentTracks` dans normalize.js).

use crate::api::dedup_by;
use crate::api::models::Track;
use crate::reco::algo::Listen;
use crate::reco::log;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX: usize = 100;
const FILE: &str = "history.json";
/// Change dès qu'un titre démarre ici ou que des écoutes d'un autre appareil arrivent.
static VERSION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Serialize, Deserialize)]
struct Started {
    #[serde(flatten)]
    track: Track,
    /// Début de l'écoute (ms) ; 0 dans les fichiers d'avant cette date.
    #[serde(default)]
    at: i64,
}

pub fn changed() {
    VERSION.fetch_add(1, Ordering::Relaxed);
}

pub fn version() -> u64 {
    VERSION.load(Ordering::Relaxed)
}

pub struct History {
    started: Mutex<Vec<Started>>,
    /// Dernière liste calculée, et sa version.
    merged: Mutex<(u64, Vec<Track>)>,
}

impl History {
    pub fn load() -> Self {
        History { started: Mutex::new(crate::store::read_json(FILE).unwrap_or_default()), merged: Mutex::new((0, vec![])) }
    }

    pub fn push(&self, t: &Track) {
        let mut h = self.started.lock().unwrap();
        h.retain(|x| x.track.id != t.id);
        h.insert(0, Started { track: t.clone(), at: log::now_ms() });
        h.truncate(MAX);
        crate::store::write_json(FILE, &*h);
        changed();
    }

    /// Oublie que ce titre a démarré ici.
    pub fn remove(&self, id: &str) {
        let mut h = self.started.lock().unwrap();
        h.retain(|x| x.track.id != id);
        crate::store::write_json(FILE, &*h);
        changed();
    }

    /// Du plus récent au plus ancien, chaque titre une fois.
    pub fn tracks(&self) -> Vec<Track> {
        let mut m = self.merged.lock().unwrap();
        let v = version();
        if m.0 != v {
            let started = self.started.lock().unwrap().clone();
            *m = (v, merge(started, log::read().listens));
        }
        m.1.clone()
    }
}

fn merge(started: Vec<Started>, listens: Vec<Listen>) -> Vec<Track> {
    let mut all: Vec<(i64, Track)> = started.into_iter().map(|s| (s.at, s.track)).collect();
    // Le journal note la fin de l'écoute : on revient à son début.
    all.extend(listens.into_iter().map(|l| (l.at - (l.played * 1000.0) as i64, l.track)));
    all.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let mut out: Vec<Track> = all.into_iter().map(|(_, t)| t).filter(|t| !t.id.is_empty()).collect();
    dedup_by(&mut out, |t| t.id.clone());
    out.truncate(MAX);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reco::algo::End;

    fn t(id: &str) -> Track {
        Track { id: id.into(), title: id.into(), ..Default::default() }
    }
    fn heard(id: &str, end: i64, played: f64) -> Listen {
        Listen { track: t(id), at: end, played, duration: 200.0, end: End::Done, playlist: None }
    }
    fn ids(v: Vec<Track>) -> Vec<String> {
        v.into_iter().map(|t| t.id).collect()
    }

    // Même jeu de données que `écoutes récentes` dans web/test/recent.test.mjs.
    #[test]
    fn other_devices_are_included() {
        let started = vec![Started { track: t("en cours"), at: 1_000_000 }, Started { track: t("a"), at: 500_000 }];
        let listens = vec![heard("a", 600_000, 100.0), heard("téléphone", 900_000, 100.0), heard("avant", 1_002_000, 150.0), heard("a", 950_000, 10.0)];
        assert_eq!(ids(merge(started, listens)), ["en cours", "a", "avant", "téléphone"]);
    }

    #[test]
    fn reads_files_without_dates() {
        let old = serde_json::to_vec(&vec![t("x"), t("y")]).unwrap();
        let old: Vec<Started> = serde_json::from_slice(&old).unwrap();
        assert_eq!(ids(merge(old, vec![heard("z", 5_000, 1.0)])), ["z", "x", "y"]);
    }
}
