//! Sortie audio : le flux cpal, et le fil qui le surveille. En sortie de veille, ou quand la carte son
//! change, Windows peut couper le flux ou l'arrêter sans rien dire : le bouton montrait alors « lecture »,
//! bloqué à 0:00. Ici on compte les demandes de son ; dès qu'elles s'arrêtent, on refait la sortie.

use super::audio::{Play, RATE, render_into};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_millis(250);
/// Sans sortie audio depuis ce temps, on le dit.
const SAY: Duration = Duration::from_secs(4);

struct Shared {
    play: Arc<Mutex<Play>>,
    ended: Arc<AtomicBool>,
    /// Numéro de la sortie en service : une ancienne qui se réveille ne doit plus rien jouer.
    live: AtomicU64,
    /// Demandes de son reçues par la sortie en service.
    beats: AtomicU64,
    /// Numéro de la dernière sortie qui a signalé une panne.
    broken: AtomicU64,
    /// Depuis quand la musique devrait s'entendre sans y arriver.
    silent: Mutex<Option<Instant>>,
    pressed: Mutex<bool>,
    wake: Condvar,
}

pub struct Output(Arc<Shared>);

impl Output {
    pub fn start(play: Arc<Mutex<Play>>, ended: Arc<AtomicBool>) -> Self {
        let shared = Arc::new(Shared {
            play,
            ended,
            live: AtomicU64::new(0),
            beats: AtomicU64::new(0),
            broken: AtomicU64::new(0),
            silent: Mutex::new(None),
            pressed: Mutex::new(true),
            wake: Condvar::new(),
        });
        let s = shared.clone();
        // Dans son propre fil : au réveil, ouvrir la carte son peut prendre plusieurs secondes.
        std::thread::spawn(move || run(&s));
        Output(shared)
    }

    /// La lecture démarre : si la sortie est morte, on la refait sans attendre.
    pub fn check(&self) {
        *self.0.pressed.lock().unwrap() = true;
        self.0.wake.notify_one();
    }

    pub fn lost(&self) -> bool {
        // Calculé ici : ouvrir une carte son bloquée peut retenir le veilleur.
        self.0.silent.lock().unwrap().is_some_and(|t| t.elapsed() >= SAY)
    }
}

fn run(s: &Arc<Shared>) {
    let mut watch = Watch::new(Instant::now());
    let mut stream: Option<cpal::Stream> = None;
    let mut first = true;
    loop {
        let pressed = {
            let p = s.pressed.lock().unwrap();
            let (mut p, _) = s.wake.wait_timeout_while(p, EVERY, |p| !*p).unwrap();
            std::mem::take(&mut *p)
        };
        let id = s.live.load(Ordering::Relaxed);
        // Au lancement, la sortie est ouverte d'avance : le premier titre part sans attendre.
        let wanted = std::mem::take(&mut first) || s.play.lock().unwrap().playing;
        let broken = s.broken.load(Ordering::Relaxed) == id;
        let redo = watch.step(Instant::now(), s.beats.load(Ordering::Relaxed), broken, wanted, pressed);
        *s.silent.lock().unwrap() = watch.silent;
        if !redo {
            continue;
        }
        let id = id + 1;
        s.live.store(id, Ordering::Relaxed);
        // Fermer une sortie bloquée peut bloquer aussi : à part.
        if let Some(old) = stream.take() {
            std::thread::spawn(move || drop(old));
        }
        match build(s.clone(), id).and_then(|new| new.play().map(|_| new).map_err(|e| e.to_string())) {
            Ok(new) => stream = Some(new),
            Err(e) => eprintln!("audio: {e}"),
        }
        watch.rebuilt(Instant::now(), stream.is_some());
    }
}

/// Décide quand refaire la sortie.
struct Watch {
    beats: u64,
    /// Dernière demande de son, ou dernier essai.
    heard: Instant,
    open: bool,
    /// Essais depuis la dernière demande de son.
    tries: u32,
    /// Depuis quand la musique devrait s'entendre sans y arriver.
    silent: Option<Instant>,
}

impl Watch {
    fn new(now: Instant) -> Self {
        Watch { beats: 0, heard: now, open: false, tries: 0, silent: None }
    }

    /// Vrai s'il faut refaire la sortie maintenant. `pressed` : tu viens d'appuyer sur lecture.
    fn step(&mut self, now: Instant, beats: u64, broken: bool, wanted: bool, pressed: bool) -> bool {
        if beats != self.beats {
            self.beats = beats;
            self.heard = now;
            self.tries = 0;
            self.silent = None;
        }
        if !wanted {
            self.silent = None;
            return false;
        }
        // Une sortie Bluetooth met parfois plusieurs secondes à partir : on patiente de plus en plus.
        let patience = if self.open { Duration::from_secs(2 << self.tries.saturating_sub(1).min(2)) } else { Duration::from_secs(1) };
        let dead = now.duration_since(self.heard) >= patience || (broken && self.tries == 0) || (pressed && !self.open);
        if dead {
            self.silent.get_or_insert(now);
        }
        dead
    }

    fn rebuilt(&mut self, now: Instant, open: bool) {
        self.heard = now;
        self.open = open;
        self.tries += 1;
    }
}

/// Cette erreur arrête-t-elle le son ? Un simple accroc, non.
fn stops(kind: cpal::ErrorKind) -> bool {
    !matches!(kind, cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::DeviceChanged)
}

fn build(s: Arc<Shared>, id: u64) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("aucune sortie audio")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let out_channels = config.channels as usize;
    let step = RATE / config.sample_rate as f64;
    let errors = s.clone();
    let err_fn = move |e: cpal::Error| {
        // Une sortie en panne peut répéter son erreur des milliers de fois : une suffit.
        if stops(e.kind()) && errors.broken.fetch_max(id, Ordering::Relaxed) < id {
            eprintln!("audio: {e}");
        }
    };

    // Remplit `out` (f32 entrelacé, out_channels) ; renvoyé à chaque format de sortie.
    let render = move |out: &mut [f32]| {
        out.fill(0.0);
        if s.live.load(Ordering::Relaxed) != id {
            return;
        }
        s.beats.fetch_add(1, Ordering::Relaxed);
        // Verrou bloquant : l'interface et le mixeur ne le tiennent que quelques microsecondes ;
        // try_lock sautait tout le tampon (silence) dès qu'ils le tenaient, surtout pendant les transitions.
        let Ok(mut guard) = s.play.lock() else { return };
        render_into(&mut guard, out, out_channels, step, &s.ended);
    };

    let stream = match format {
        cpal::SampleFormat::F32 => device.build_output_stream(config.clone(), move |d: &mut [f32], _| render(d), err_fn, None),
        cpal::SampleFormat::I16 => {
            let mut buf = Vec::new();
            device.build_output_stream(
                config.clone(),
                move |d: &mut [i16], _| {
                    buf.resize(d.len(), 0.0);
                    render(&mut buf);
                    for (o, s) in d.iter_mut().zip(&buf) {
                        *o = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
                    }
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let mut buf = Vec::new();
            device.build_output_stream(
                config.clone(),
                move |d: &mut [u16], _| {
                    buf.resize(d.len(), 0.0);
                    render(&mut buf);
                    for (o, s) in d.iter_mut().zip(&buf) {
                        *o = ((s.clamp(-1.0, 1.0) + 1.0) * 32767.5) as u16;
                    }
                },
                err_fn,
                None,
            )
        }
        f => return Err(format!("format audio non géré : {f:?}")),
    };
    stream.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fait vivre le veilleur par pas de 250 ms ; `beating` : la sortie demande du son. Renvoie les essais (s).
    fn live(w: &mut Watch, from: Instant, secs: u64, opens: bool, mut beating: impl FnMut(u32) -> bool) -> Vec<f64> {
        let mut redone = Vec::new();
        for i in 1..=secs * 4 {
            let now = from + EVERY * i as u32;
            let beats = w.beats + beating(redone.len() as u32) as u64;
            if w.step(now, beats, false, true, false) {
                redone.push((now - from).as_secs_f64());
                w.rebuilt(now, opens);
            }
        }
        redone
    }

    fn started(t: Instant) -> Watch {
        let mut w = Watch::new(t);
        assert!(w.step(t, 0, false, true, true));
        w.rebuilt(t, true);
        w
    }

    /// Le cas de la veille : la sortie s'est tue sans erreur, un titre est lancé après.
    #[test]
    fn a_silent_output_is_redone() {
        let t = Instant::now();
        let mut w = started(t);
        assert!(live(&mut w, t, 60, true, |_| true).is_empty());
        // En pause, rien ne presse ; à la reprise, tout de suite.
        let later = t + Duration::from_secs(3600);
        assert!(!w.step(later, w.beats, false, false, false));
        assert!(w.step(later, w.beats, false, true, true));
        w.rebuilt(later, true);
        assert!(live(&mut w, later, 60, true, |_| true).is_empty());
        assert!(w.silent.is_none());
    }

    #[test]
    fn a_failure_is_redone_at_once() {
        let t = Instant::now();
        let mut w = started(t);
        assert!(!w.step(t + EVERY, 1, false, true, false));
        assert!(w.step(t + EVERY * 2, 1, true, true, false));
    }

    /// Pas de carte son pendant un moment : on réessaie, et on le dit.
    #[test]
    fn waits_for_a_sound_card() {
        let t = Instant::now();
        let mut w = Watch::new(t);
        assert_eq!(live(&mut w, t, 6, false, |_| false), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(w.silent, Some(t + Duration::from_secs(1)));
        // Elle revient.
        let back = t + Duration::from_secs(7);
        assert!(w.step(back, 0, false, true, false));
        w.rebuilt(back, true);
        w.step(back + EVERY, 1, false, true, false);
        assert!(w.silent.is_none());
    }

    /// Une sortie lente à partir n'est pas refaite en boucle avant d'avoir pu démarrer.
    #[test]
    fn leaves_time_to_slow_outputs() {
        let t = Instant::now();
        let mut w = started(t);
        assert_eq!(live(&mut w, t, 30, true, |_| false), [2.0, 6.0, 14.0, 22.0, 30.0]);
    }

    #[test]
    fn a_glitch_is_not_a_failure() {
        assert!(!stops(cpal::ErrorKind::Xrun) && !stops(cpal::ErrorKind::RealtimeDenied));
        assert!(stops(cpal::ErrorKind::StreamInvalidated) && stops(cpal::ErrorKind::DeviceNotAvailable));
    }
}
