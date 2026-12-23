//! Moteur audio : décode l'Ogg/Opus (opus-pure, 100 % Rust) en PCM 48 kHz stéréo
//! pendant la lecture, et l'envoie à la carte son via cpal (rééchantillonnage linéaire si besoin).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use opus_pure::{MAX_PACKET_SAMPLES, OggOpusReader, Trim};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

pub const RATE: f64 = 48_000.0;

/// Radio ou podcast : ce qui est décodé d'avance, et gardé derrière, en trames.
const AHEAD: usize = 60 * 48_000;
const BEHIND: usize = 30 * 48_000;
/// Après un manque de données, on attend cette avance pour ne pas hacher le son.
const CUSHION: f64 = 1.5 * RATE;

/// PCM décodé (stéréo entrelacé, i16), rempli au fil du décodage.
#[derive(Default)]
pub struct Source {
    pub pcm: RwLock<Vec<i16>>,
    pub done: AtomicBool,
    pub error: Mutex<Option<String>>,
    /// Qualité du flux : « Opus · 48 kHz · 160 kb/s ».
    pub info: Mutex<Option<String>>,
    cancel: AtomicBool,
    /// Lu sur internet (stream.rs) : seule une fenêtre autour de la lecture reste dans `pcm`.
    window: bool,
    /// Trame du titre à laquelle commence `pcm` ; ne change que sous le verrou d'écriture.
    base: AtomicUsize,
    /// Trame en cours de lecture.
    played: AtomicUsize,
    /// En attente d'assez de son d'avance.
    filling: AtomicBool,
    /// Ce qui passe à la radio, si elle le dit.
    pub on_air: Mutex<Option<String>>,
}

impl Source {
    /// Source lue sur internet à partir de `start` secondes.
    pub fn stream(start: f64) -> Self {
        let at = (start.max(0.0) * RATE) as usize;
        Source { window: true, base: AtomicUsize::new(at), played: AtomicUsize::new(at), filling: AtomicBool::new(true), ..Default::default() }
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Trame à laquelle s'arrête ce qui est décodé.
    pub fn frames(&self) -> usize {
        self.pcm.read().map(|p| self.base.load(Ordering::Relaxed) + p.len() / 2).unwrap_or(0)
    }

    /// Comme `append` ; une source lue sur internet attend que la lecture avance, et oublie ce qui est passé.
    fn push(&self, chunk: &[i16]) {
        if self.window {
            while self.frames() > self.played.load(Ordering::Relaxed) + AHEAD {
                if self.cancelled() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            self.forget_old();
        }
        self.append(chunk);
    }

    fn forget_old(&self) {
        let base = self.base.load(Ordering::Relaxed);
        let from = self.played.load(Ordering::Relaxed).saturating_sub(BEHIND);
        // Par gros morceaux : chaque fois, le reste est recopié (hors du verrou d'écriture).
        if from < base + BEHIND {
            return;
        }
        let (kept, cut) = {
            let Ok(p) = self.pcm.read() else { return };
            let cut = (from - base).min(p.len() / 2);
            let mut v = Vec::with_capacity((AHEAD + 3 * BEHIND) * 2);
            v.extend_from_slice(&p[cut * 2..]);
            (v, cut)
        };
        if let Ok(mut p) = self.pcm.write() {
            let old = std::mem::replace(&mut *p, kept);
            self.base.store(base + cut, Ordering::Relaxed);
            drop(p);
            drop(old);
        }
    }

    /// Ajoute du PCM décodé sans bloquer la lecture : quand le tampon doit grandir,
    /// la copie (plusieurs Mo) se fait hors du verrou d'écriture, qui ne sert
    /// ensuite qu'à échanger les tampons et à copier le petit morceau.
    fn append(&self, chunk: &[i16]) {
        if chunk.is_empty() {
            return;
        }
        let grown = {
            let Ok(p) = self.pcm.read() else { return };
            if p.capacity() - p.len() >= chunk.len() {
                None
            } else {
                // Seul le décodeur écrit : le contenu ne change pas entre cette copie et l'échange.
                let mut v = Vec::with_capacity((p.len() + chunk.len()).max(p.capacity() * 2).max(48_000 * 2 * 60));
                v.extend_from_slice(&p);
                Some(v)
            }
        };
        if let Ok(mut p) = self.pcm.write() {
            if let Some(v) = grown {
                let old = std::mem::replace(&mut *p, v);
                p.extend_from_slice(chunk);
                drop(p);
                drop(old); // libéré hors du verrou
            } else {
                p.extend_from_slice(chunk);
            }
        }
    }
}

/// Effets d'une voix (transitions DJ) : gain, basses coupées, passe-haut, vitesse.
#[derive(Clone, Copy)]
struct Fx {
    gain_t: f32,
    gain: f32,
    bass_t: f32,
    bass: f32,
    hp_hz: f32,
    rate: f64,
    /// Vitesse visée : `rate` la rejoint en douceur (~40 ms), sans à-coup de hauteur.
    rate_t: f64,
    lp_bass: [f32; 2],
    lp_hp: [f32; 2],
}

impl Default for Fx {
    fn default() -> Self {
        Fx { gain_t: 1.0, gain: 1.0, bass_t: 0.0, bass: 0.0, hp_hz: 0.0, rate: 1.0, rate_t: 1.0, lp_bass: [0.0; 2], lp_hp: [0.0; 2] }
    }
}

impl Fx {
    /// Applique les effets à une trame (gain lissé pour éviter les clics).
    fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        self.gain += (self.gain_t - self.gain) * 0.0015;
        self.bass += (self.bass_t - self.bass) * 0.0015;
        self.rate += (self.rate_t - self.rate) * 0.0005;
        let mut x = [l, r];
        if self.bass > 0.001 {
            // Coupe les basses (~200 Hz, jusqu'à -26 dB).
            let a = 0.0258; // 1 - exp(-2π·200/48000)
            for c in 0..2 {
                self.lp_bass[c] += a * (x[c] - self.lp_bass[c]);
                x[c] -= self.bass * 0.95 * self.lp_bass[c];
            }
        } else {
            self.lp_bass = [0.0; 2];
        }
        if self.hp_hz > 1.0 {
            let a = 1.0 - (-2.0 * std::f32::consts::PI * self.hp_hz / 48_000.0).exp();
            for c in 0..2 {
                self.lp_hp[c] += a * (x[c] - self.lp_hp[c]);
                x[c] -= self.lp_hp[c];
            }
        } else {
            self.lp_hp = [0.0; 2];
        }
        (x[0] * self.gain, x[1] * self.gain)
    }
}

/// Second lecteur, utilisé pendant une transition.
struct Aux {
    source: Arc<Source>,
    pos: f64,
    playing: bool,
    /// Démarrage calé à l'échantillon près : position du lecteur principal (trames) où entrer.
    start_at: Option<f64>,
    fx: Fx,
}

struct Play {
    source: Option<Arc<Source>>,
    /// Position en trames 48 kHz.
    pos: f64,
    playing: bool,
    volume: f32,
    fx: Fx,
    aux: Option<Aux>,
}

/// Réglages d'effets envoyés par le mixeur.
#[derive(Clone, Copy, Debug)]
pub struct FxSet {
    pub gain: f32,
    pub bass_cut: f32,
    pub hp_hz: f32,
    pub rate: f64,
}

impl FxSet {
    pub const NEUTRAL: FxSet = FxSet { gain: 1.0, bass_cut: 0.0, hp_hz: 0.0, rate: 1.0 };
}

fn apply_set(fx: &mut Fx, s: FxSet) {
    fx.gain_t = s.gain;
    fx.bass_t = s.bass_cut;
    fx.hp_hz = s.hp_hz;
    fx.rate_t = s.rate;
}

/// Lit une trame interpolée d'un PCM stéréo i16.
#[inline]
fn sample(pcm: &[i16], pos: f64) -> Option<(f32, f32)> {
    let i = pos as usize;
    if (i + 1) * 2 + 1 >= pcm.len() {
        return None;
    }
    let t = (pos - i as f64) as f32;
    let l = pcm[i * 2] as f32 * (1.0 - t) + pcm[i * 2 + 2] as f32 * t;
    let r = pcm[i * 2 + 1] as f32 * (1.0 - t) + pcm[i * 2 + 3] as f32 * t;
    Some((l / 32768.0, r / 32768.0))
}

pub struct Engine {
    play: Arc<Mutex<Play>>,
    ended: Arc<AtomicBool>,
    stream_ok: Arc<AtomicBool>,
    stream: Mutex<Option<cpal::Stream>>,
    /// Compteur de chargements : ignore un décodage arrivé après un autre.
    generation: AtomicU64,
}

// cpal::Stream n'est pas Send sur toutes les plateformes ; il n'est touché que sous Mutex.
unsafe impl Send for Engine {}
unsafe impl Sync for Engine {}

impl Engine {
    pub fn new(volume: f32) -> Arc<Self> {
        let e = Arc::new(Engine {
            play: Arc::new(Mutex::new(Play { source: None, pos: 0.0, playing: false, volume, fx: Fx::default(), aux: None })),
            ended: Arc::new(AtomicBool::new(false)),
            stream_ok: Arc::new(AtomicBool::new(false)),
            stream: Mutex::new(None),
            generation: AtomicU64::new(0),
        });
        e.ensure_stream();
        e
    }

    /// (Re)crée la sortie audio si elle n'existe pas ou a planté (casque débranché…).
    fn ensure_stream(&self) {
        if self.stream_ok.load(Ordering::Relaxed) {
            return;
        }
        let mut slot = self.stream.lock().unwrap();
        *slot = None;
        match build_stream(self.play.clone(), self.ended.clone(), self.stream_ok.clone()) {
            Ok(s) => {
                let _ = s.play();
                *slot = Some(s);
                self.stream_ok.store(true, Ordering::Relaxed);
            }
            Err(e) => eprintln!("audio: {e}"),
        }
    }

    /// Charge un fichier .ogg et commence à le décoder ; démarre à `start` secondes.
    pub fn load(&self, file: PathBuf, start: f64, autoplay: bool) -> Arc<Source> {
        let src = Arc::new(Source::default());
        self.install(src.clone(), start, autoplay);
        spawn_decode(file, src.clone());
        src
    }

    /// Radio (`live`) ou épisode de podcast, lu directement sur internet.
    pub fn load_stream(&self, url: String, start: f64, autoplay: bool, live: bool) {
        let src = Arc::new(Source::stream(start));
        self.install(src.clone(), start, autoplay);
        super::stream::spawn(url, src, start, live);
    }

    /// Cette position est-elle déjà en mémoire ? Sinon il faut relire la source à cet endroit.
    pub fn in_memory(&self, secs: f64) -> bool {
        let p = self.play.lock().unwrap();
        let at = (secs.max(0.0) * RATE) as usize;
        p.source.as_ref().is_some_and(|s| !s.window || (at >= s.base.load(Ordering::Relaxed) && at < s.frames()))
    }

    /// La source a assez d'avance pour jouer (ou a fini, ou échoué).
    pub fn stream_ready(&self) -> bool {
        let p = self.play.lock().unwrap();
        p.source.as_ref().is_some_and(|s| s.done.load(Ordering::Relaxed) || s.frames() as f64 > p.pos + CUSHION)
    }

    /// Ce qui passe à la radio en ce moment.
    pub fn on_air(&self) -> Option<String> {
        self.play.lock().unwrap().source.as_ref()?.on_air.lock().unwrap().clone()
    }

    fn install(&self, src: Arc<Source>, start: f64, autoplay: bool) {
        self.ensure_stream();
        let _old;
        {
            let mut p = self.play.lock().unwrap();
            _old = p.source.take();
            if let Some(old) = &_old {
                old.cancel.store(true, Ordering::Relaxed);
            }
            p.source = Some(src);
            p.pos = (start.max(0.0) * RATE).floor();
            p.playing = autoplay;
            p.fx = Fx::default();
            if let Some(a) = p.aux.take() {
                a.source.cancel.store(true, Ordering::Relaxed);
            }
        }
        self.ended.store(false, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    /* ---------- Transitions (second lecteur) ---------- */

    /// Prépare le titre suivant dans le second lecteur, à `entry` secondes, sans le lancer.
    pub fn aux_prepare(&self, file: PathBuf, entry: f64) {
        let src = Arc::new(Source::default());
        spawn_decode(file, src.clone());
        let mut p = self.play.lock().unwrap();
        if let Some(a) = p.aux.take() {
            a.source.cancel.store(true, Ordering::Relaxed);
        }
        let mut fx = Fx::default();
        fx.gain = 0.0;
        fx.gain_t = 0.0;
        p.aux = Some(Aux { source: src, pos: (entry.max(0.0) * RATE).floor(), playing: false, start_at: None, fx });
    }

    /// Vrai quand le second lecteur a assez de son décodé pour démarrer.
    pub fn aux_ready(&self) -> bool {
        let p = self.play.lock().unwrap();
        p.aux.as_ref().is_some_and(|a| a.source.frames() as f64 > a.pos + RATE * 3.0 || (a.source.done.load(Ordering::Relaxed) && a.source.frames() as f64 > a.pos))
    }

    pub fn aux_active(&self) -> bool {
        self.play.lock().unwrap().aux.is_some()
    }

    /// Lance le second lecteur quand le principal atteint `secs` (calé dans le rendu audio,
    /// pas au rythme du mixeur) : les temps tombent juste dès l'entrée.
    pub fn aux_start_at(&self, secs: f64) {
        if let Some(a) = self.play.lock().unwrap().aux.as_mut() {
            if !a.playing {
                a.start_at = Some(secs * RATE);
            }
        }
    }

    /// Positions du principal et du second lecteur lues ensemble (secondes).
    pub fn positions(&self) -> (f64, Option<f64>) {
        let p = self.play.lock().unwrap();
        (p.pos / RATE, p.aux.as_ref().map(|a| a.pos / RATE))
    }

    #[allow(dead_code)]
    pub fn aux_start(&self) {
        if let Some(a) = self.play.lock().unwrap().aux.as_mut() {
            a.playing = true;
        }
    }

    /// Position du second lecteur (secondes).
    pub fn aux_position(&self) -> Option<f64> {
        self.play.lock().unwrap().aux.as_ref().map(|a| a.pos / RATE)
    }

    pub fn set_fx(&self, main: FxSet, aux: Option<FxSet>) {
        let mut p = self.play.lock().unwrap();
        apply_set(&mut p.fx, main);
        if let (Some(a), Some(s)) = (p.aux.as_mut(), aux) {
            apply_set(&mut a.fx, s);
        }
    }

    pub fn set_rate(&self, rate: f64) {
        self.play.lock().unwrap().fx.rate_t = rate;
    }

    /// Le second lecteur devient le lecteur principal (fin du mix), sans coupure.
    pub fn promote_aux(&self) -> bool {
        let mut p = self.play.lock().unwrap();
        let Some(a) = p.aux.take() else { return false };
        // L'ancien PCM (dizaines de Mo) est libéré après le verrou, pas pendant le rendu.
        let old = p.source.take();
        if let Some(old) = &old {
            old.cancel.store(true, Ordering::Relaxed);
        }
        p.source = Some(a.source);
        p.pos = a.pos;
        let (rate, rate_t) = (a.fx.rate, a.fx.rate_t);
        p.fx = Fx::default();
        p.fx.rate = rate;
        p.fx.rate_t = rate_t;
        p.fx.gain = a.fx.gain;
        p.playing = true;
        drop(p);
        drop(old);
        self.ended.store(false, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Relaxed);
        true
    }

    /// Abandonne la transition : coupe le second lecteur, effets neutres.
    pub fn aux_cancel(&self) {
        let mut p = self.play.lock().unwrap();
        if let Some(a) = p.aux.take() {
            a.source.cancel.store(true, Ordering::Relaxed);
        }
        let rate = p.fx.rate;
        p.fx.gain_t = 1.0;
        p.fx.bass_t = 0.0;
        p.fx.hp_hz = 0.0;
        p.fx.rate = rate;
    }

    /// Copie du PCM du titre en cours (pour l'analyse du tempo), une fois décodé en entier.
    pub fn current_pcm(&self) -> Option<Arc<Source>> {
        let p = self.play.lock().unwrap();
        p.source.clone().filter(|s| s.done.load(Ordering::Relaxed) && s.error.lock().unwrap().is_none())
    }

    pub fn duration_decoded(&self) -> Option<f64> {
        let p = self.play.lock().unwrap();
        p.source.as_ref().filter(|s| s.done.load(Ordering::Relaxed)).map(|s| s.frames() as f64 / RATE)
    }
}

fn spawn_decode(file: PathBuf, s2: Arc<Source>) {
        std::thread::spawn(move || {
            match decode(&file, &s2) {
                Err(e) => *s2.error.lock().unwrap() = Some(e),
                Ok(()) => {
                    // Débit moyen = taille du fichier / durée.
                    let secs = s2.frames() as f64 / RATE;
                    let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
                    if secs > 1.0 && size > 0 && !s2.cancel.load(Ordering::Relaxed) {
                        let kbps = (size as f64 * 8.0 / secs / 1000.0).round();
                        let mut i = s2.info.lock().unwrap();
                        let base = i.clone().unwrap_or_default();
                        *i = Some(if base.is_empty() { format!("{kbps} kb/s") } else { format!("{base} · {kbps} kb/s") });
                    }
                }
            }
            s2.done.store(true, Ordering::Relaxed);
        });
}

impl Engine {
    pub fn stop(&self) {
        let mut p = self.play.lock().unwrap();
        if let Some(old) = p.source.take() {
            old.cancel.store(true, Ordering::Relaxed);
        }
        p.playing = false;
        p.pos = 0.0;
        if let Some(a) = p.aux.take() {
            a.source.cancel.store(true, Ordering::Relaxed);
        }
        p.fx = Fx::default();
    }

    pub fn set_playing(&self, on: bool) {
        if on {
            self.ensure_stream();
        }
        self.play.lock().unwrap().playing = on;
    }

    pub fn is_playing(&self) -> bool {
        self.play.lock().unwrap().playing
    }

    pub fn seek(&self, secs: f64) {
        let mut p = self.play.lock().unwrap();
        p.pos = (secs.max(0.0) * RATE).floor();
        if let Some(s) = &p.source {
            s.played.store(p.pos as usize, Ordering::Relaxed);
        }
        // Un déplacement manuel annule une transition en cours.
        if let Some(a) = p.aux.take() {
            a.source.cancel.store(true, Ordering::Relaxed);
        }
        p.fx = Fx::default();
        self.ended.store(false, Ordering::Relaxed);
    }

    pub fn set_volume(&self, v: f32) {
        self.play.lock().unwrap().volume = v.clamp(0.0, 1.0);
    }

    pub fn position(&self) -> f64 {
        self.play.lock().unwrap().pos / RATE
    }

    /// Durée connue (fin de décodage) ou décodée jusqu'ici.
    pub fn decoded(&self) -> (f64, bool) {
        let p = self.play.lock().unwrap();
        match &p.source {
            Some(s) => (s.frames() as f64 / RATE, s.done.load(Ordering::Relaxed)),
            None => (0.0, false),
        }
    }

    pub fn source_info(&self) -> Option<String> {
        let p = self.play.lock().unwrap();
        p.source.as_ref().and_then(|s| s.info.lock().unwrap().clone())
    }

    pub fn source_error(&self) -> Option<String> {
        let p = self.play.lock().unwrap();
        p.source.as_ref().and_then(|s| s.error.lock().unwrap().clone())
    }

    /// Vrai une fois quand le morceau est arrivé au bout.
    pub fn take_ended(&self) -> bool {
        self.ended.swap(false, Ordering::Relaxed)
    }
}

/// Décode un fichier entier en PCM 48 kHz stéréo (analyse du tempo).
pub fn decode_file_pcm(file: &PathBuf) -> Result<Vec<i16>, String> {
    let src = Source::default();
    decode(file, &src)?;
    Ok(src.pcm.into_inner().unwrap_or_default())
}

/// Décode n'importe quel format reçu : Ogg/Opus en direct, sinon WebM, MP4/M4A, MP3, FLAC…
fn decode(file: &PathBuf, src: &Source) -> Result<(), String> {
    let mut head = [0u8; 16];
    {
        use std::io::Read;
        let mut f = std::fs::File::open(file).map_err(|e| e.to_string())?;
        let _ = f.read(&mut head);
    }
    if &head[..4] == b"OggS" {
        if let Err(e) = decode_ogg_opus(file, src) {
            if src.frames() > 0 {
                return Ok(());
            }
            // Ogg mais pas Opus (Vorbis…) : on laisse symphonia essayer.
            return decode_any(file, src).map_err(|e2| format!("{e} / {e2}"));
        }
        return Ok(());
    }
    decode_any(file, src).map_err(|e| {
        let hex: Vec<String> = head.iter().take(8).map(|b| format!("{b:02x}")).collect();
        format!("{e} (début du fichier : {})", hex.join(" "))
    })
}

/// Rééchantillonnage linéaire en flux vers 48 kHz stéréo i16.
struct Resampler {
    step: f64,
    t: f64,
    prev: Option<[f32; 2]>,
}

impl Resampler {
    fn new(in_rate: u32) -> Self {
        Resampler { step: in_rate.max(1) as f64 / RATE, t: 0.0, prev: None }
    }

    fn push(&mut self, frames: &[[f32; 2]], out: &mut Vec<i16>) {
        let to_i16 = |x: f32| (x.clamp(-1.0, 1.0) * 32767.0) as i16;
        if (self.step - 1.0).abs() < 1e-9 {
            for f in frames {
                out.push(to_i16(f[0]));
                out.push(to_i16(f[1]));
            }
            return;
        }
        if frames.is_empty() {
            return;
        }
        let (prev, input) = match self.prev {
            Some(p) => (p, frames),
            None => (frames[0], &frames[1..]),
        };
        // Séquence virtuelle : [prev] + input, indices 0..=input.len().
        let get = |i: usize| if i == 0 { prev } else { input[i - 1] };
        let last = input.len();
        while self.t < last as f64 {
            let i = self.t.floor() as usize;
            let fr = (self.t - i as f64) as f32;
            let a = get(i);
            let b = get(i + 1);
            out.push(to_i16(a[0] + (b[0] - a[0]) * fr));
            out.push(to_i16(a[1] + (b[1] - a[1]) * fr));
            self.t += self.step;
        }
        self.t -= last as f64;
        self.prev = Some(get(last));
    }
}

fn decode_any(file: &PathBuf, src: &Source) -> Result<(), String> {
    let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    decode_media(symphonia::core::io::MediaSourceStream::new(Box::new(f), Default::default()), src, 0.0)
}

/// Décode à partir de `start` secondes.
pub fn decode_media(mss: symphonia::core::io::MediaSourceStream, src: &Source, start: f64) -> Result<(), String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{CODEC_TYPE_NULL, CODEC_TYPE_OPUS, DecoderOptions};
    use symphonia::core::errors::Error as SErr;
    use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let probed = symphonia::default::get_probe()
        .format(&Hint::new(), mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("format audio non reconnu : {e}"))?;
    let mut format = probed.format;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or("aucune piste audio")?;
    let tid = track.id;
    let params = track.codec_params.clone();
    let channels = params.channels.map(|c| c.count()).unwrap_or(2).max(1);

    enum Dec {
        Sym(Box<dyn symphonia::core::codecs::Decoder>),
        Opus(opus_pure::OpusDecoder, Vec<f32>),
    }
    let (mut dec, in_rate) = if params.codec == CODEC_TYPE_OPUS {
        let d = opus_pure::OpusDecoder::new(48_000, channels.min(2)).map_err(|e| e.to_string())?;
        (Dec::Opus(d, vec![0.0; MAX_PACKET_SAMPLES * channels.min(2)]), 48_000)
    } else {
        let d = symphonia::default::get_codecs().make(&params, &DecoderOptions::default()).map_err(|e| format!("codec non pris en charge : {e}"))?;
        (Dec::Sym(d), params.sample_rate.unwrap_or(48_000))
    };
    let codec_name = if params.codec == CODEC_TYPE_OPUS {
        "Opus".to_string()
    } else {
        symphonia::default::get_codecs().get_codec(params.codec).map(|d| match d.short_name {
            "vorbis" => "Vorbis".to_string(),
            n if n.starts_with("pcm") => "WAV".to_string(),
            n => n.to_uppercase(),
        }).unwrap_or_else(|| "Audio".into())
    };
    let rate_txt = match params.sample_rate.unwrap_or(in_rate) {
        r if r % 1000 == 0 => format!("{} kHz", r / 1000),
        r => format!("{:.1} kHz", r as f64 / 1000.0),
    };
    // Profondeur seulement pour les formats sans perte (FLAC, ALAC, WAV).
    let lossless = matches!(codec_name.as_str(), "FLAC" | "ALAC" | "WAV");
    let bits = params.bits_per_sample.filter(|_| lossless).map(|b| format!(" · {b} bits")).unwrap_or_default();
    *src.info.lock().unwrap() = Some(format!("{codec_name} · {rate_txt}{bits}"));
    // Trames à passer quand la source ne permet pas de se déplacer.
    let mut skip = 0usize;
    if start > 0.5 {
        match format.seek(SeekMode::Coarse, SeekTo::Time { time: start.into(), track_id: Some(tid) }) {
            Ok(_) => {
                if let Dec::Sym(d) = &mut dec {
                    d.reset();
                }
            }
            Err(_) => skip = (start * in_rate as f64) as usize,
        }
    }
    let mut heard = false;
    let mut rs = Resampler::new(in_rate);
    let mut chunk: Vec<i16> = Vec::with_capacity(96_000);
    let mut frames: Vec<[f32; 2]> = Vec::new();
    let mut sbuf: Option<SampleBuffer<f32>> = None;
    loop {
        if src.cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SErr::IoError(_)) | Err(SErr::ResetRequired) => break,
            Err(e) => {
                if heard {
                    break;
                }
                return Err(e.to_string());
            }
        };
        if packet.track_id() != tid {
            continue;
        }
        frames.clear();
        match &mut dec {
            Dec::Opus(d, block) => {
                let ch = channels.min(2);
                let n = match d.decode(&packet.data, MAX_PACKET_SAMPLES, block) {
                    Ok(n) => n,
                    Err(_) => continue,
                };
                for i in 0..n {
                    let l = block[i * ch];
                    let r = if ch > 1 { block[i * ch + 1] } else { l };
                    frames.push([l, r]);
                }
            }
            Dec::Sym(d) => {
                let decoded = match d.decode(&packet) {
                    Ok(b) => b,
                    Err(SErr::DecodeError(_)) => continue,
                    Err(e) => return Err(e.to_string()),
                };
                let spec = *decoded.spec();
                let ch = spec.channels.count().max(1);
                let cap = decoded.capacity() as u64;
                if sbuf.as_ref().map_or(true, |b| b.capacity() < cap as usize * ch) {
                    sbuf = Some(SampleBuffer::<f32>::new(cap, spec));
                }
                let b = sbuf.as_mut().unwrap();
                b.copy_interleaved_ref(decoded);
                for fr in b.samples().chunks_exact(ch) {
                    frames.push([fr[0], if ch > 1 { fr[1] } else { fr[0] }]);
                }
            }
        }
        if skip > 0 {
            let n = skip.min(frames.len());
            frames.drain(..n);
            skip -= n;
        }
        heard |= !frames.is_empty();
        rs.push(&frames, &mut chunk);
        if chunk.len() >= 96_000 {
            src.push(&chunk);
            chunk.clear();
        }
    }
    src.push(&chunk);
    if !heard {
        return Err("aucun son décodé".into());
    }
    Ok(())
}

fn decode_ogg_opus(file: &PathBuf, src: &Source) -> Result<(), String> {
    let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut reader = OggOpusReader::new(std::io::BufReader::new(f)).map_err(|e| e.to_string())?;
    let channels = reader.head().channel_count as usize;
    let mut decoder = reader.head().decoder(48_000).map_err(|e| e.to_string())?;
    let mut trim = Trim::new(reader.head(), 48_000, channels).map_err(|e| e.to_string())?;
    *src.info.lock().unwrap() = Some("Opus · 48 kHz".into());
    let mut block = vec![0.0f32; MAX_PACKET_SAMPLES * channels.max(1)];
    let mut chunk: Vec<i16> = Vec::with_capacity(48_000);
    let to_i16 = |x: f32| (x.clamp(-1.0, 1.0) * 32767.0) as i16;
    let flush = |chunk: &mut Vec<i16>| {
        src.append(chunk);
        chunk.clear();
    };
    for packet in reader.packets() {
        if src.cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let packet = packet.map_err(|e| e.to_string())?;
        let n = match decoder.decode(&packet.data, MAX_PACKET_SAMPLES, &mut block) {
            Ok(n) => n,
            Err(_) => continue,
        };
        let kept = trim.keep(&packet, &block[..n * channels]);
        if channels == 1 {
            for &s in kept {
                let v = to_i16(s);
                chunk.push(v);
                chunk.push(v);
            }
        } else {
            for fr in kept.chunks_exact(channels) {
                chunk.push(to_i16(fr[0]));
                chunk.push(to_i16(fr[1]));
            }
        }
        if chunk.len() >= 48_000 {
            flush(&mut chunk);
        }
    }
    flush(&mut chunk);
    Ok(())
}

/// Limiteur doux : linéaire jusqu'à 0,9, puis courbe qui tend vers 1 sans jamais le dépasser.
#[inline]
fn soft_clip(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.9 {
        x
    } else {
        let over = (a - 0.9) / 0.1;
        (0.9 + 0.1 * over / (1.0 + over)).copysign(x)
    }
}

/// Mélange le lecteur principal et le second lecteur (transitions) dans `out`.
fn render_into(p: &mut Play, out: &mut [f32], out_channels: usize, step: f64, ended: &AtomicBool) {
    if !p.playing {
        return;
    }
    let Some(src) = p.source.clone() else { return };
    // Lecture bloquante : le décodeur ne tient le verrou que le temps d'ajouter un petit morceau
    // (try_read rendait un tampon entier de silence au moindre conflit : saccades).
    let Ok(pcm) = src.pcm.read() else { return };
    let done = src.done.load(Ordering::Relaxed);
    let base = src.base.load(Ordering::Relaxed);
    if src.filling.load(Ordering::Relaxed) {
        if !done && (base + pcm.len() / 2) as f64 <= p.pos + CUSHION {
            return;
        }
        src.filling.store(false, Ordering::Relaxed);
    }
    let vol = p.volume * p.volume; // courbe plus naturelle
    // Entrée calée du second lecteur : s'il démarre en retard (tampon audio), on l'avance d'autant.
    let main_pos = p.pos;
    let main_rate = p.fx.rate;
    if let Some(a) = p.aux.as_mut() {
        if let Some(at) = a.start_at {
            if main_pos >= at {
                a.start_at = None;
                a.playing = true;
                let late = ((main_pos - at) / main_rate.max(0.01)).max(0.0);
                a.pos += late * a.fx.rate_t;
            }
        }
    }
    let aux_src = p.aux.as_ref().filter(|a| a.playing).map(|a| a.source.clone());
    let aux_pcm = aux_src.as_ref().and_then(|s| s.pcm.read().ok());
    let mut main_alive = true;
    for frame in out.chunks_mut(out_channels) {
        let (mut l, mut r) = (0.0f32, 0.0f32);
        if main_alive {
            match sample(&pcm, p.pos - base as f64) {
                Some((a, b)) => {
                    let (a, b) = p.fx.process(a, b);
                    l += a;
                    r += b;
                    p.pos += step * p.fx.rate;
                }
                None => {
                    main_alive = false;
                    src.filling.store(src.window, Ordering::Relaxed);
                    // Pendant un mix, c'est le mixeur qui enchaîne (le second lecteur continue).
                    if done && aux_pcm.is_none() {
                        ended.store(true, Ordering::Relaxed);
                    }
                }
            }
        }
        if let (Some(apcm), Some(a)) = (aux_pcm.as_ref(), p.aux.as_mut()) {
            if let Some((x, y)) = sample(apcm, a.pos) {
                let (x, y) = a.fx.process(x, y);
                l += x;
                r += y;
                a.pos += step * a.fx.rate;
            }
        }
        if !main_alive && aux_pcm.is_none() {
            break; // fin du titre ou en attente du décodage
        }
        // Pendant un mix, deux titres s'additionnent : on arrondit les crêtes au lieu d'écrêter (craquements).
        let (l, r) = (soft_clip(l * vol), soft_clip(r * vol));
        if out_channels == 1 {
            frame[0] = (l + r) * 0.5;
        } else {
            frame[0] = l;
            frame[1] = r;
        }
    }
    src.played.store(p.pos as usize, Ordering::Relaxed);
    if !main_alive && done && aux_pcm.is_none() && ended.load(Ordering::Relaxed) {
        p.playing = false;
    }
}

fn build_stream(play: Arc<Mutex<Play>>, ended: Arc<AtomicBool>, ok: Arc<AtomicBool>) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("aucune sortie audio")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let out_channels = config.channels as usize;
    let step = RATE / config.sample_rate as f64;
    let err_ok = ok.clone();
    let err_fn = move |e: cpal::Error| {
        eprintln!("audio: {e}");
        err_ok.store(false, Ordering::Relaxed);
    };

    // Remplit `out` (f32 entrelacé, out_channels) ; renvoyé à chaque format de sortie.
    let render = move |out: &mut [f32]| {
        out.fill(0.0);
        // Verrou bloquant : l'interface et le mixeur ne le tiennent que quelques microsecondes ;
        // try_lock sautait tout le tampon (silence) dès qu'ils le tenaient, surtout pendant les transitions.
        let Ok(mut guard) = play.lock() else { return };
        render_into(&mut guard, out, out_channels, step, &ended);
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

    fn src_of(frames: usize, value: i16) -> Arc<Source> {
        let s = Source { pcm: RwLock::new(vec![value; frames * 2]), done: AtomicBool::new(true), ..Default::default() };
        Arc::new(s)
    }

    /// Une radio de 5 min : la mémoire reste bornée, rien ne manque, et un trou attend le coussin.
    #[test]
    fn a_stream_keeps_a_window() {
        let ended = AtomicBool::new(false);
        let src = Arc::new(Source::stream(100.0));
        let mut p = Play { source: Some(src.clone()), pos: 100.0 * RATE, playing: true, volume: 1.0, fx: Fx::default(), aux: None };
        let mut out = vec![0f32; 2 * 48_000];
        src.push(&vec![8_000; 48_000 * 2]);
        render_into(&mut p, &mut out, 2, 1.0, &ended);
        assert_eq!(p.pos, 100.0 * RATE, "pas assez d'avance");
        for _ in 0..300 {
            src.push(&vec![8_000; 48_000 * 2]);
            out.fill(0.0);
            render_into(&mut p, &mut out, 2, 1.0, &ended);
            if p.pos > 101.0 * RATE {
                assert!(out.iter().all(|x| (x - 8_000.0 / 32_768.0).abs() < 1e-3));
            }
        }
        assert_eq!(p.pos, 400.0 * RATE);
        assert_eq!(src.frames(), 401 * 48_000);
        assert!(src.pcm.read().unwrap().len() < (AHEAD + 3 * BEHIND) * 2);
        for _ in 0..2 {
            render_into(&mut p, &mut out, 2, 1.0, &ended);
        }
        assert!(src.filling.load(Ordering::Relaxed) && !ended.load(Ordering::Relaxed) && p.playing);
        src.done.store(true, Ordering::Relaxed);
        render_into(&mut p, &mut out, 2, 1.0, &ended);
        assert!(ended.load(Ordering::Relaxed));
    }

    #[test]
    fn mix_and_handoff() {
        let ended = AtomicBool::new(false);
        let mut p = Play { source: Some(src_of(48_000, 8_000)), pos: 0.0, playing: true, volume: 1.0, fx: Fx::default(), aux: None };
        let mut out = vec![0f32; 2 * 4800];
        render_into(&mut p, &mut out, 2, 1.0, &ended);
        assert!((out[2 * 4799] - 8000.0 / 32768.0).abs() < 1e-3);
        // Second lecteur à mi-volume, vitesse 1,05 ; principal coupé.
        let mut fx = Fx::default();
        fx.gain = 0.5;
        fx.gain_t = 0.5;
        fx.rate = 1.05;
        fx.rate_t = 1.05;
        p.aux = Some(Aux { source: src_of(96_000, 16_000), pos: 100.0, playing: true, start_at: None, fx });
        apply_set(&mut p.fx, FxSet { gain: 0.0, ..FxSet::NEUTRAL });
        let mut out = vec![0f32; 2 * 48_000];
        render_into(&mut p, &mut out, 2, 1.0, &ended);
        // Le principal finit pendant le mix : pas de « fin » signalée, le second continue.
        assert!(!ended.load(Ordering::Relaxed));
        let last = out[2 * 47_999];
        assert!((last - 0.5 * 16000.0 / 32768.0).abs() < 1e-2, "{last}");
        let aux_pos = p.aux.as_ref().unwrap().pos;
        assert!((aux_pos - (100.0 + 48_000.0 * 1.05)).abs() < 2.0, "{aux_pos}");
        // Bascule : même position, même vitesse.
        let a = p.aux.take().unwrap();
        p.source = Some(a.source);
        p.pos = a.pos;
        p.fx = Fx::default();
        p.fx.rate = a.fx.rate;
        p.fx.rate_t = a.fx.rate_t;
        let before = p.pos;
        let mut out = vec![0f32; 2 * 100];
        render_into(&mut p, &mut out, 2, 1.0, &ended);
        assert!((p.pos - before - 105.0).abs() < 0.01);
        assert!(out[0] > 0.4);
    }

    #[test]
    fn aux_starts_on_the_sample() {
        let ended = AtomicBool::new(false);
        let mut p = Play { source: Some(src_of(48_000, 0)), pos: 1000.0, playing: true, volume: 1.0, fx: Fx::default(), aux: None };
        p.aux = Some(Aux { source: src_of(48_000, 0), pos: 0.0, playing: false, start_at: Some(900.0), fx: Fx::default() });
        let mut out = vec![0f32; 2 * 480];
        render_into(&mut p, &mut out, 2, 1.0, &ended);
        // Armé avec 100 trames de retard : le second lecteur a été avancé d'autant.
        let a = p.aux.as_ref().unwrap();
        assert!(a.playing && (a.pos - 580.0).abs() < 1.0, "{}", a.pos);
    }

    #[test]
    fn bass_cut_and_highpass() {
        // 50 Hz : fortement atténué par la coupe des basses ; 5 kHz : presque intact.
        let gain_at = |hz: f64, set: FxSet| {
            let mut fx = Fx::default();
            apply_set(&mut fx, set);
            fx.bass = fx.bass_t;
            let mut peak = 0f32;
            for i in 0..48_000 {
                let x = (2.0 * std::f64::consts::PI * hz * i as f64 / 48_000.0).sin() as f32;
                let (y, _) = fx.process(x, x);
                if i > 24_000 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        let cut = FxSet { bass_cut: 1.0, ..FxSet::NEUTRAL };
        assert!(gain_at(50.0, cut) < 0.25, "{}", gain_at(50.0, cut));
        assert!(gain_at(5000.0, cut) > 0.9);
        let hp = FxSet { hp_hz: 900.0, ..FxSet::NEUTRAL };
        assert!(gain_at(100.0, hp) < 0.2);
        assert!(gain_at(8000.0, hp) > 0.8, "{}", gain_at(8000.0, hp));
    }

    #[test]
    fn decode_formats() {
        for name in ["a.webm", "a.m4a", "a.mp3", "a.ogg", "a.oga"] {
            let p = PathBuf::from("/tmp/af").join(name);
            if !p.exists() {
                continue;
            }
            let src = Source::default();
            let r = decode(&p, &src);
            let secs = src.frames() as f64 / RATE;
            println!("{name}: {r:?} {secs:.2}s {:?}", src.info.lock().unwrap());
            assert!(r.is_ok(), "{name}: {r:?}");
            assert!((secs - 3.0).abs() < 0.15, "{name}: {secs}");
        }
    }
}
