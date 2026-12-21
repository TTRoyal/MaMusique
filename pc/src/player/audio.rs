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
    /// Qualité du flux : « Opus · 48 kHz · 160 kb/s ».
    pub info: Mutex<Option<String>>,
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
        let src = Arc::new(Source { pcm: RwLock::new(Vec::new()), done: AtomicBool::new(false), error: Mutex::new(None), info: Mutex::new(None), cancel: AtomicBool::new(false) });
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
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{CODEC_TYPE_NULL, CODEC_TYPE_OPUS, DecoderOptions};
    use symphonia::core::errors::Error as SErr;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let f = std::fs::File::open(file).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(f), Default::default());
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
                if src.frames() > 0 || !chunk.is_empty() {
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
        rs.push(&frames, &mut chunk);
        if chunk.len() >= 96_000 {
            if let Ok(mut p) = src.pcm.write() {
                p.extend_from_slice(&chunk);
            }
            chunk.clear();
        }
    }
    if let Ok(mut p) = src.pcm.write() {
        p.extend_from_slice(&chunk);
    }
    if src.frames() == 0 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_formats() {
        for name in ["a.webm", "a.m4a", "a.mp3", "a.ogg", "a.oga"] {
            let p = PathBuf::from("/tmp/af").join(name);
            if !p.exists() {
                continue;
            }
            let src = Source { pcm: RwLock::new(Vec::new()), done: AtomicBool::new(false), error: Mutex::new(None), info: Mutex::new(None), cancel: AtomicBool::new(false) };
            let r = decode(&p, &src);
            let secs = src.frames() as f64 / RATE;
            println!("{name}: {r:?} {secs:.2}s {:?}", src.info.lock().unwrap());
            assert!(r.is_ok(), "{name}: {r:?}");
            assert!((secs - 3.0).abs() < 0.15, "{name}: {secs}");
        }
    }
}
