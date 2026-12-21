//! Moteur audio : décode l'Ogg/Opus (opus-pure, 100 % Rust) en PCM 48 kHz stéréo
//! pendant la lecture, et l'envoie à la carte son via cpal (rééchantillonnage linéaire si besoin).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use opus_pure::{MAX_PACKET_SAMPLES, OggOpusReader, Trim};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

pub const RATE: f64 = 48_000.0;

/// PCM décodé (stéréo entrelacé, i16), rempli au fil du décodage.
pub struct Source {
    pub pcm: RwLock<Vec<i16>>,
    pub done: AtomicBool,
    pub error: Mutex<Option<String>>,
    cancel: AtomicBool,
}

impl Source {
    fn frames(&self) -> usize {
        self.pcm.read().map(|p| p.len() / 2).unwrap_or(0)
    }
}

struct Play {
    source: Option<Arc<Source>>,
    /// Position en trames 48 kHz.
    pos: f64,
    playing: bool,
    volume: f32,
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
            play: Arc::new(Mutex::new(Play { source: None, pos: 0.0, playing: false, volume })),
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
        self.ensure_stream();
        let src = Arc::new(Source { pcm: RwLock::new(Vec::new()), done: AtomicBool::new(false), error: Mutex::new(None), cancel: AtomicBool::new(false) });
        {
            let mut p = self.play.lock().unwrap();
            if let Some(old) = p.source.take() {
                old.cancel.store(true, Ordering::Relaxed);
            }
            p.source = Some(src.clone());
            p.pos = (start.max(0.0) * RATE).floor();
            p.playing = autoplay;
        }
        self.ended.store(false, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Relaxed);
        let s2 = src.clone();
        std::thread::spawn(move || {
            if let Err(e) = decode(&file, &s2) {
                *s2.error.lock().unwrap() = Some(e);
            }
            s2.done.store(true, Ordering::Relaxed);
        });
        src
    }

    pub fn stop(&self) {
        let mut p = self.play.lock().unwrap();
        if let Some(old) = p.source.take() {
            old.cancel.store(true, Ordering::Relaxed);
        }
        p.playing = false;
        p.pos = 0.0;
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

    pub fn source_error(&self) -> Option<String> {
        let p = self.play.lock().unwrap();
        p.source.as_ref().and_then(|s| s.error.lock().unwrap().clone())
    }

    /// Vrai une fois quand le morceau est arrivé au bout.
    pub fn take_ended(&self) -> bool {
        self.ended.swap(false, Ordering::Relaxed)
    }
}

fn decode(file: &PathBuf, src: &Source) -> Result<(), String> {
    let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mut reader = OggOpusReader::new(std::io::BufReader::new(f)).map_err(|e| e.to_string())?;
    let channels = reader.head().channel_count as usize;
    let mut decoder = reader.head().decoder(48_000).map_err(|e| e.to_string())?;
    let mut trim = Trim::new(reader.head(), 48_000, channels).map_err(|e| e.to_string())?;
    let mut block = vec![0.0f32; MAX_PACKET_SAMPLES * channels.max(1)];
    let mut chunk: Vec<i16> = Vec::with_capacity(48_000);
    let to_i16 = |x: f32| (x.clamp(-1.0, 1.0) * 32767.0) as i16;
    let flush = |chunk: &mut Vec<i16>| {
        if let Ok(mut p) = src.pcm.write() {
            p.extend_from_slice(chunk);
        }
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
        let Ok(mut p) = play.try_lock() else { return };
        if !p.playing {
            return;
        }
        let Some(src) = p.source.clone() else { return };
        let Ok(pcm) = src.pcm.try_read() else { return };
        let frames = pcm.len() / 2;
        let done = src.done.load(Ordering::Relaxed);
        let vol = p.volume * p.volume; // courbe plus naturelle
        let mut pos = p.pos;
        for frame in out.chunks_mut(out_channels) {
            let i = pos as usize;
            if i + 1 >= frames {
                if done {
                    if i >= frames.saturating_sub(1) {
                        p.playing = false;
                        ended.store(true, Ordering::Relaxed);
                    }
                }
                break; // en attente du décodage
            }
            let t = (pos - i as f64) as f32;
            let l = pcm[i * 2] as f32 * (1.0 - t) + pcm[i * 2 + 2] as f32 * t;
            let r = pcm[i * 2 + 1] as f32 * (1.0 - t) + pcm[i * 2 + 3] as f32 * t;
            let (l, r) = (l / 32768.0 * vol, r / 32768.0 * vol);
            if out_channels == 1 {
                frame[0] = (l + r) * 0.5;
            } else {
                frame[0] = l;
                frame[1] = r;
            }
            pos += step;
        }
        p.pos = pos;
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
