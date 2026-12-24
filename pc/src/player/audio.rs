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

/// Transition en cours : un seul morceau de son, déjà mixé, joué à la place des deux titres.
struct Overlay {
    mix: Arc<Vec<i16>>,
    /// Position dans `mix` (trames).
    pos: f64,
    /// Position du titre en cours où le mix commence.
    start: f64,
    playing: bool,
    /// Trame du mix où le titre suivant prend le dessus.
    drop: f64,
    next: Arc<Source>,
    /// Position du titre suivant à ce moment-là, et à la fin du mix.
    b_drop: f64,
    b_end: f64,
    /// Dernière trame du mix : le titre suivant reprend là, à la trame `b_end`.
    end: f64,
    dropped: bool,
    /// Le mixeur a été prévenu du changement de titre.
    told: bool,
    /// Titre sortant, gardé ici pour ne pas libérer sa mémoire pendant le rendu.
    old: Option<Arc<Source>>,
}

/// Titre quitté à la main : il s'éteint en douceur pendant que le nouveau arrive.
struct Ghost {
    source: Arc<Source>,
    mix: Option<Arc<Vec<i16>>>,
    pos: f64,
    /// Trames restantes, et au départ.
    left: f64,
    len: f64,
    /// Niveau au départ : le titre quitté montait peut-être encore.
    level: f32,
}

impl Ghost {
    fn gain(&self) -> f32 {
        self.level * smooth(self.left / self.len)
    }
}

/// Fondus (trames) quand on change de titre à la main : le titre quitté s'éteint pendant que l'autre monte.
/// Plus court, on n'entend qu'une coupure. Durées proches de DjMixer.kt et player.js.
const LEAVE: (f64, f64) = (1.1 * RATE, 0.9 * RATE);
/// Quand un mix abandonné rend la place au titre en cours.
const BACK: (f64, f64) = (0.35 * RATE, 0.2 * RATE);
/// Quand on se déplace dans le titre : juste de quoi éviter un claquement.
const SEEK: (f64, f64) = (0.2 * RATE, 0.1 * RATE);

struct Play {
    source: Option<Arc<Source>>,
    /// Position en trames 48 kHz.
    pos: f64,
    playing: bool,
    volume: f32,
    /// Baisse du minuteur de sommeil (0 à 1), à part du volume choisi.
    dim: f32,
    overlay: Option<Overlay>,
    ghost: Option<Ghost>,
    /// Trames jouées depuis le changement à la main, et durée de la montée.
    faded: f64,
    rise: f64,
}

impl Play {
    fn new(volume: f32) -> Self {
        Play { source: None, pos: 0.0, playing: false, volume, dim: 1.0, overlay: None, ghost: None, faded: 0.0, rise: 0.0 }
    }

    /// Ce qu'on entend s'éteint en douceur (`out`, `rise` : voir [`LEAVE`]). Renvoie l'ancien fantôme, à libérer hors du verrou.
    fn let_go(&mut self, (out, rise): (f64, f64)) -> Option<Ghost> {
        let overlay = self.overlay.take();
        let Some(source) = self.source.clone().filter(|s| self.playing && !s.window) else { return None };
        let (mix, pos) = match overlay {
            Some(o) if o.playing && o.pos < o.end => (Some(o.mix), o.pos),
            _ => (None, self.pos),
        };
        let level = if self.rise > 0.0 { smooth(self.faded / self.rise) } else { 1.0 };
        self.faded = 0.0;
        self.rise = rise;
        // Appuis rapides : le nouveau titre s'entend à peine, l'ancien finit de s'éteindre.
        if self.ghost.as_ref().is_some_and(|g| g.gain() > level) {
            return None;
        }
        self.ghost.replace(Ghost { source, mix, pos, left: out, len: out, level })
    }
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
            play: Arc::new(Mutex::new(Play::new(volume))),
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
        let _ghost;
        {
            let mut p = self.play.lock().unwrap();
            // Un titre encore en lecture (reprise au même endroit…) s'éteint en douceur.
            _ghost = if src.window { None } else { p.let_go(LEAVE) };
            _old = p.source.take();
            if let Some(old) = &_old {
                old.cancel.store(true, Ordering::Relaxed);
            }
            p.source = Some(src);
            p.pos = (start.max(0.0) * RATE).floor();
            p.playing = autoplay;
            p.overlay = None;
        }
        self.ended.store(false, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    /* ---------- Transitions ---------- */

    /// Arme un mix : il remplace le titre en cours quand celui-ci atteint `start` (secondes), à
    /// l'échantillon près. Refusé (faux) si le titre a changé ou si c'est trop tard.
    pub fn arm(&self, current: &Arc<Source>, start: f64, drop: f64, mix: super::dj::Mix, next: Vec<i16>, info: Option<String>) -> bool {
        // La lecture interpole avec la trame d'après : on s'arrête une trame avant la fin.
        let end = (mix.pcm.len() / 2).saturating_sub(1) as f64;
        let next = Source { pcm: RwLock::new(next), done: AtomicBool::new(true), info: Mutex::new(info), ..Default::default() };
        let overlay = Overlay {
            mix: Arc::new(mix.pcm),
            pos: 0.0,
            start: (start * RATE).floor(),
            playing: false,
            drop: (drop * RATE).floor(),
            next: Arc::new(next),
            b_drop: (mix.b_drop * RATE).round(),
            b_end: (mix.b_end * RATE).round() - 1.0,
            end,
            dropped: false,
            told: false,
            old: None,
        };
        let mut p = self.play.lock().unwrap();
        if !p.source.as_ref().is_some_and(|s| Arc::ptr_eq(s, current)) || p.pos > overlay.start {
            return false;
        }
        p.overlay = Some(overlay);
        true
    }

    /// Avancement du mix en cours, en secondes ; None s'il n'a pas commencé ou s'il est fini.
    pub fn mix_position(&self) -> Option<f64> {
        let p = self.play.lock().unwrap();
        p.overlay.as_ref().filter(|o| o.playing && o.pos < o.end).map(|o| o.pos / RATE)
    }

    /// Vrai une fois, quand le titre suivant a pris le dessus.
    pub fn take_dropped(&self) -> bool {
        let mut old = None;
        let mut p = self.play.lock().unwrap();
        let Some(o) = p.overlay.as_mut().filter(|o| o.dropped && !o.told) else { return false };
        o.told = true;
        std::mem::swap(&mut old, &mut o.old);
        drop(p);
        self.generation.fetch_add(1, Ordering::Relaxed);
        true
    }

    /// Libère un mix terminé. Renvoie vrai s'il n'y en a plus.
    pub fn mix_finished(&self) -> bool {
        let mut p = self.play.lock().unwrap();
        let done = p.overlay.as_ref().is_none_or(|o| o.told && o.pos >= o.end);
        let old = if done { p.overlay.take() } else { None };
        drop(p);
        drop(old);
        done
    }

    /// Abandonne le mix. S'il joue déjà, on revient au titre en cours par un fondu court.
    pub fn disarm(&self) {
        let mut p = self.play.lock().unwrap();
        let old = if p.overlay.as_ref().is_some_and(|o| o.playing) { p.let_go(BACK) } else { None };
        let o = p.overlay.take();
        drop(p);
        drop((old, o));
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
    /// Arrête le titre ; s'il jouait, il s'éteint en douceur (le suivant peut déjà arriver).
    pub fn stop(&self) {
        let mut p = self.play.lock().unwrap();
        let ghost = p.let_go(LEAVE);
        if let Some(old) = p.source.take() {
            old.cancel.store(true, Ordering::Relaxed);
        }
        p.playing = false;
        p.pos = 0.0;
        drop(p);
        drop(ghost);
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
        self.go_to(secs, SEEK);
    }

    /// Reprend le titre au début, avec le même fondu qu'un changement de titre.
    pub fn restart(&self) {
        self.go_to(0.0, LEAVE);
    }

    fn go_to(&self, secs: f64, how: (f64, f64)) {
        let mut p = self.play.lock().unwrap();
        // Un déplacement manuel annule une transition en cours.
        let ghost = p.let_go(how);
        p.pos = (secs.max(0.0) * RATE).floor();
        if let Some(s) = &p.source {
            s.played.store(p.pos as usize, Ordering::Relaxed);
        }
        drop(p);
        drop(ghost);
        self.ended.store(false, Ordering::Relaxed);
    }

    pub fn set_volume(&self, v: f32) {
        self.play.lock().unwrap().volume = v.clamp(0.0, 1.0);
    }

    pub fn set_dim(&self, x: f32) {
        self.play.lock().unwrap().dim = x;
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

/// Décode un fichier entier en PCM 48 kHz stéréo (analyse, transitions)
/// et qualité du flux.
pub fn decode_file_pcm(file: &PathBuf) -> Result<(Vec<i16>, Option<String>), String> {
    let src = Source::default();
    decode(file, &src)?;
    let info = src.info.into_inner().unwrap_or_default();
    Ok((src.pcm.into_inner().unwrap_or_default(), info))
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

/// Remplit `out` : le titre en cours, ou le mix pendant une transition, plus le titre qu'on quitte.
fn render_into(p: &mut Play, out: &mut [f32], out_channels: usize, step: f64, ended: &AtomicBool) {
    let vol = p.volume * p.volume * p.dim; // courbe plus naturelle
    let mut rest = &mut *out;
    while p.playing && !rest.is_empty() {
        let n = rest.len() / out_channels;
        // Trames avant le prochain changement : début du mix, bascule, fin du mix.
        let until = |from: f64, to: f64| (((to - from) / step).ceil().max(1.0) as usize).min(n);
        let part = match p.overlay.as_mut() {
            Some(o) if !o.playing && p.pos >= o.start => {
                o.playing = true;
                o.pos = p.pos - o.start;
                continue;
            }
            Some(o) if !o.playing => until(p.pos, o.start),
            Some(o) if !o.dropped && o.pos >= o.drop => {
                o.dropped = true;
                o.old = p.source.replace(o.next.clone());
                p.pos = o.b_drop + (o.pos - o.drop);
                continue;
            }
            Some(o) if !o.dropped => until(o.pos, o.drop),
            Some(o) if o.pos < o.end => until(o.pos, o.end),
            _ => n,
        };
        let (now, later) = rest.split_at_mut(part * out_channels);
        rest = later;
        let mixing = p.overlay.as_ref().is_some_and(|o| o.playing && o.pos < o.end);
        if mixing {
            let o = p.overlay.as_mut().unwrap();
            let total = o.end;
            // Vitesse du titre affiché : la sienne, ou celle du suivant une fois qu'il a pris le dessus.
            let rate = if o.dropped { (o.b_end - o.b_drop) / (total - o.drop).max(1.0) } else { 1.0 };
            for frame in now.chunks_mut(out_channels) {
                let s = sample(&o.mix, o.pos).unwrap_or_default();
                put(frame, s, vol * fade_in(&mut p.faded, p.rise, step));
                o.pos += step;
                p.pos += step * rate;
            }
            if o.pos >= total {
                p.pos = o.b_end + (o.pos - total);
            }
            continue;
        }
        let Some(src) = p.source.clone() else { break };
        // Lecture bloquante : le décodeur ne tient le verrou que le temps d'ajouter un petit morceau
        // (try_read rendait un tampon entier de silence au moindre conflit : saccades).
        let Ok(pcm) = src.pcm.read() else { break };
        let done = src.done.load(Ordering::Relaxed);
        let base = src.base.load(Ordering::Relaxed);
        if src.filling.load(Ordering::Relaxed) {
            if !done && (base + pcm.len() / 2) as f64 <= p.pos + CUSHION {
                break;
            }
            src.filling.store(false, Ordering::Relaxed);
        }
        for frame in now.chunks_mut(out_channels) {
            let Some(s) = sample(&pcm, p.pos - base as f64) else {
                // Fin du titre, ou en attente du décodage.
                src.filling.store(src.window, Ordering::Relaxed);
                if done {
                    ended.store(true, Ordering::Relaxed);
                    p.playing = false;
                }
                rest = &mut [];
                break;
            };
            put(frame, s, vol * fade_in(&mut p.faded, p.rise, step));
            p.pos += step;
        }
        src.played.store(p.pos as usize, Ordering::Relaxed);
    }
    let Some(g) = p.ghost.as_mut().filter(|g| g.left > 0.0) else { return };
    let source = g.source.pcm.read();
    let pcm: &[i16] = match (&g.mix, &source) {
        (Some(m), _) => m,
        (None, Ok(s)) => s,
        _ => return,
    };
    for frame in out.chunks_mut(out_channels) {
        let Some(s) = sample(pcm, g.pos).filter(|_| g.left > 0.0) else { break };
        put(frame, s, vol * g.gain());
        g.pos += step;
        g.left -= step;
    }
}

/// Niveau du titre qui arrive après un changement à la main.
#[inline]
fn fade_in(faded: &mut f64, rise: f64, step: f64) -> f32 {
    if *faded >= rise {
        return 1.0;
    }
    *faded += step;
    smooth(*faded / rise)
}

#[inline]
fn smooth(x: f64) -> f32 {
    let x = x.clamp(0.0, 1.0);
    (x * x * (3.0 - 2.0 * x)) as f32
}

/// Ajoute une trame, crêtes arrondies au lieu d'être écrêtées (craquements).
#[inline]
fn put(frame: &mut [f32], (l, r): (f32, f32), gain: f32) {
    let (l, r) = (l * gain, r * gain);
    if frame.len() == 1 {
        frame[0] = soft_clip(frame[0] + (l + r) * 0.5);
    } else {
        frame[0] = soft_clip(frame[0] + l);
        frame[1] = soft_clip(frame[1] + r);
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
        let mut p = playing(src.clone());
        p.pos = 100.0 * RATE;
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

    /// Titre dont chaque trame vaut son numéro (× `k`) : on lit la position jouée dans le son.
    fn ramp(frames: usize, k: usize) -> Vec<i16> {
        (0..frames).flat_map(|i| [(i * k % 20_000) as i16; 2]).collect()
    }

    fn playing(source: Arc<Source>) -> Play {
        Play { source: Some(source), playing: true, ..Play::new(1.0) }
    }

    #[test]
    fn mix_starts_and_hands_over_on_the_sample() {
        let ended = AtomicBool::new(false);
        let src = |pcm: Vec<i16>| Arc::new(Source { pcm: RwLock::new(pcm), done: AtomicBool::new(true), ..Default::default() });
        let (a, b) = (src(ramp(10_000, 1)), src(ramp(20_000, 1)));
        // Mix de 3000 trames à valeur fixe, à partir de la trame 1000 ; bascule à la 2000e.
        let mut p = playing(a);
        p.overlay = Some(Overlay {
            mix: Arc::new(vec![8_000; 6_000]), pos: 0.0, start: 1000.0, playing: false, drop: 2000.0,
            next: b.clone(), b_drop: 5000.0, b_end: 6099.0, end: 2999.0, dropped: false, told: false, old: None,
        });
        let mut all = Vec::new();
        for _ in 0..10 {
            let mut out = vec![0f32; 2 * 480];
            render_into(&mut p, &mut out, 2, 1.0, &ended);
            all.extend(out.chunks(2).map(|f| (f[0] * 32_768.0).round() as i32));
        }
        assert_eq!(all[999], 999);
        assert!(all[1000..3999].iter().all(|v| *v == 8_000));
        // Après le mix, le titre suivant reprend exactement à la position prévue.
        assert_eq!(&all[4000..4003], &[6100, 6101, 6102]);
        assert!(Arc::ptr_eq(p.source.as_ref().unwrap(), &b));
        assert!((p.pos - (6100.0 + 800.0)).abs() < 1e-6 && !ended.load(Ordering::Relaxed));
    }

    #[test]
    fn skipping_fades_instead_of_cutting() {
        let ended = AtomicBool::new(false);
        let mut p = playing(src_of(96_000, 16_000));
        let mut out = vec![0f32; 2 * 480];
        render_into(&mut p, &mut out, 2, 1.0, &ended);
        // Titre quitté, rien de prêt : le son descend sans marche jusqu'au silence.
        p.let_go(LEAVE);
        p.source = None;
        p.playing = false;
        let mut last = out[2 * 479];
        let mut all = Vec::new();
        for _ in 0..120 {
            let mut out = vec![0f32; 2 * 480];
            render_into(&mut p, &mut out, 2, 1.0, &ended);
            all.extend(out.chunks(2).map(|f| f[0]));
        }
        for v in &all {
            assert!((v - last).abs() < 0.001 && *v <= last + 1e-6);
            last = *v;
        }
        assert_eq!(last, 0.0);
        // Assez long pour s'entendre : encore bien présent après une demi-seconde.
        assert!(all[24_000] > 0.2);
        // Le nouveau titre monte de zéro à son niveau.
        p.source = Some(src_of(96_000, 16_000));
        p.playing = true;
        let mut out = vec![0f32; 2 * 45_000];
        render_into(&mut p, &mut out, 2, 1.0, &ended);
        assert!(out[0] < 0.001 && (out[2 * 44_999] - 16_000.0 / 32_768.0).abs() < 1e-3);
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
