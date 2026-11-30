//! Lecteur audio de Luma : décodage (symphonia), mixage (deck) et sortie (cpal).
//!
//! Le deck est la partie testable sans carte son : il remplit un tampon de sortie à partir du
//! morceau chargé (rééchantillonnage linéaire, volume, fondus, boucle) et tient la position,
//! qui servira d'horloge maître au moteur (timeline, lot 11).
//! La sortie cpal vit dans son propre fil : sous Windows, un flux cpal ne change pas de fil.

pub mod analysis;
pub mod capture;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Morceau décodé en mémoire (échantillons f32 entrelacés).
/// shortcut: décodage complet au chargement (~10 Mo par minute en stéréo 44,1 kHz) ;
/// passer à un décodage en flux si des médias de plus de 20 minutes sont courants.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub rate: u32,
    pub channels: usize,
    pub samples: Vec<f32>,
}

impl Track {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1)
    }

    pub fn duration_ms(&self) -> u64 {
        if self.rate == 0 { 0 } else { self.frames() as u64 * 1000 / self.rate as u64 }
    }

    /// Décode tout le fichier (MP3, WAV, FLAC, AAC/M4A, OGG Vorbis…).
    pub fn open(path: &Path) -> Result<Track, String> {
        use symphonia::core::codecs::audio::AudioDecoderOptions;
        use symphonia::core::errors::Error;
        use symphonia::core::formats::probe::Hint;
        use symphonia::core::formats::{FormatOptions, TrackType};
        use symphonia::core::io::MediaSourceStream;
        use symphonia::core::meta::MetadataOptions;

        let name = path.display();
        let file = std::fs::File::open(path).map_err(|e| format!("{name} : {e}"))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let mut format = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| format!("{name} : format audio non reconnu ({e})"))?;
        let track = format.default_track(TrackType::Audio).ok_or_else(|| format!("{name} : aucune piste audio"))?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| format!("{name} : piste audio illisible"))?;
        let mut decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default())
            .map_err(|e| format!("{name} : codec non pris en charge ({e})"))?;
        let track_id = track.id;
        let (mut rate, mut channels, mut samples) = (0u32, 0usize, Vec::new());
        let mut buf: Vec<f32> = Vec::new();
        loop {
            let packet = match format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => break,
                Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(format!("{name} : lecture interrompue ({e})")),
            };
            if packet.track_id != track_id {
                continue;
            }
            match decoder.decode(&packet) {
                Ok(audio) => {
                    rate = audio.spec().rate();
                    channels = audio.spec().channels().count();
                    buf.resize(audio.samples_interleaved(), 0.0);
                    audio.copy_to_slice_interleaved(&mut buf);
                    samples.extend_from_slice(&buf);
                }
                Err(Error::DecodeError(_)) => {} // paquet abîmé : on saute, comme un lecteur classique
                Err(e) => return Err(format!("{name} : décodage impossible ({e})")),
            }
        }
        if samples.is_empty() || channels == 0 || rate == 0 {
            return Err(format!("{name} : fichier audio vide"));
        }
        Ok(Track { rate, channels, samples })
    }
}

/// État de lecture, partagé entre l'application et le fil audio.
#[derive(Debug, Default)]
pub struct Deck {
    track: Option<Arc<Track>>,
    /// Position en images du morceau (fractionnaire : rééchantillonnage).
    pos: f64,
    playing: bool,
    ended: bool,
    looped: bool,
    volume: f32,
    master: f32,
    fade_in_ms: u32,
    fade_out_ms: u32,
    /// Horloge maître publiée pour le moteur (ms ; `NO_CLOCK` sans morceau), lue sans verrou.
    clock: Arc<AtomicU64>,
}

/// Aucun morceau chargé : la timeline se tait.
pub const NO_CLOCK: u64 = u64::MAX;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct DeckStatus {
    pub loaded: bool,
    pub playing: bool,
    /// Le morceau est allé au bout (hors boucle) depuis son chargement.
    pub ended: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
}

/// Réglages d'un morceau au chargement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cue {
    /// 0..=1
    pub volume: f32,
    pub looped: bool,
    pub fade_in_ms: u32,
    pub fade_out_ms: u32,
}

impl Deck {
    pub fn new() -> Self {
        Self { volume: 1.0, master: 1.0, clock: Arc::new(AtomicU64::new(NO_CLOCK)), ..Default::default() }
    }

    /// L'horloge partagée : la position en ms tant qu'un morceau est chargé (lecture ou pause).
    pub fn clock(&self) -> Arc<AtomicU64> {
        self.clock.clone()
    }

    fn publish(&self) {
        let ms = match &self.track {
            Some(t) => (self.pos * 1000.0 / t.rate as f64) as u64,
            None => NO_CLOCK,
        };
        self.clock.store(ms, Ordering::Relaxed);
    }

    pub fn load(&mut self, track: Arc<Track>, cue: Cue) {
        self.track = Some(track);
        self.pos = 0.0;
        self.playing = false;
        self.ended = false;
        self.volume = cue.volume.clamp(0.0, 1.0);
        self.looped = cue.looped;
        self.fade_in_ms = cue.fade_in_ms;
        self.fade_out_ms = cue.fade_out_ms;
        self.publish();
    }

    pub fn unload(&mut self) {
        // L'horloge reste la même (le moteur la tient) : seule sa valeur change.
        *self = Self { master: self.master, clock: self.clock.clone(), ..Self::new() };
        self.publish();
    }

    pub fn play(&mut self) {
        if self.track.is_some() && !self.ended {
            self.playing = true;
        }
    }

    pub fn pause(&mut self) {
        self.playing = false;
    }

    pub fn seek_ms(&mut self, ms: u64) {
        if let Some(t) = &self.track {
            self.pos = (ms as f64 * t.rate as f64 / 1000.0).min(t.frames() as f64);
            self.ended = false;
        }
        self.publish();
    }

    pub fn set_master(&mut self, v: f32) {
        self.master = v.clamp(0.0, 1.0);
    }

    pub fn master(&self) -> f32 {
        self.master
    }

    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
    }

    pub fn status(&self) -> DeckStatus {
        let (pos, dur) = match &self.track {
            Some(t) => ((self.pos * 1000.0 / t.rate as f64) as u64, t.duration_ms()),
            None => (0, 0),
        };
        DeckStatus { loaded: self.track.is_some(), playing: self.playing, ended: self.ended, position_ms: pos.min(dur), duration_ms: dur }
    }

    /// Remplit `out` (entrelacé, `channels` voies à `rate` Hz). Silence si rien ne joue.
    pub fn fill(&mut self, out: &mut [f32], channels: usize, rate: u32) {
        out.fill(0.0);
        self.render(out, channels, rate);
        self.publish();
    }

    fn render(&mut self, out: &mut [f32], channels: usize, rate: u32) {
        let Some(t) = self.track.clone() else { return };
        if !self.playing || channels == 0 || rate == 0 {
            return;
        }
        let frames = t.frames();
        let step = t.rate as f64 / rate as f64;
        let dur_ms = t.duration_ms() as f32;
        for frame in out.chunks_mut(channels) {
            if self.pos >= frames as f64 {
                if self.looped {
                    self.pos -= frames as f64;
                } else {
                    self.playing = false;
                    self.ended = true;
                    self.pos = frames as f64;
                    return;
                }
            }
            let i = self.pos as usize;
            let frac = (self.pos - i as f64) as f32;
            let j = if i + 1 < frames { i + 1 } else if self.looped { 0 } else { i };
            let t_ms = (self.pos * 1000.0 / t.rate as f64) as f32;
            let mut gain = self.volume * self.master;
            if self.fade_in_ms > 0 {
                gain *= (t_ms / self.fade_in_ms as f32).min(1.0);
            }
            if self.fade_out_ms > 0 && !self.looped {
                gain *= ((dur_ms - t_ms) / self.fade_out_ms as f32).clamp(0.0, 1.0);
            }
            for (c, s) in frame.iter_mut().enumerate() {
                // Mono → toutes les voies ; sinon voie à voie, les voies en trop restent muettes.
                let src = if t.channels == 1 { 0 } else if c < t.channels { c } else { continue };
                let a = t.samples[i * t.channels + src];
                let b = t.samples[j * t.channels + src];
                *s = (a + (b - a) * frac) * gain;
            }
            self.pos += step;
        }
    }
}

/// Deck + sortie cpal sur le périphérique par défaut.
pub struct Player {
    deck: Arc<Mutex<Deck>>,
    output: Option<Output>,
}

struct Output {
    device: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    error: Arc<Mutex<Option<String>>>,
}

impl Drop for Output {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct OutputStatus {
    pub device: Option<String>,
    pub error: Option<String>,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Self {
        Self { deck: Arc::new(Mutex::new(Deck::new())), output: None }
    }

    /// Horloge maître du moteur (position du morceau en ms).
    pub fn clock(&self) -> Arc<AtomicU64> {
        self.deck().clock()
    }

    /// Accès au deck (chargement, transport). Le verrou est tenu très brièvement.
    pub fn deck(&self) -> std::sync::MutexGuard<'_, Deck> {
        self.deck.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn output_status(&self) -> OutputStatus {
        match &self.output {
            Some(o) => OutputStatus { device: Some(o.device.clone()), error: o.error.lock().ok().and_then(|e| e.clone()) },
            None => OutputStatus { device: None, error: None },
        }
    }

    /// Ouvre la sortie audio par défaut (WASAPI sous Windows). Sans carte son : erreur claire.
    pub fn start_output(&mut self) -> Result<String, String> {
        if let Some(o) = &self.output {
            return Ok(o.device.clone());
        }
        let deck = self.deck.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let error = Arc::new(Mutex::new(None));
        let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
        let (stop_t, error_t) = (stop.clone(), error.clone());
        let thread = std::thread::Builder::new()
            .name("luma-audio-out".into())
            .spawn(move || {
                let stream = match open_stream(deck, error_t) {
                    Ok((s, name)) => {
                        let _ = tx.send(Ok(name));
                        s
                    }
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                };
                while !stop_t.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                drop(stream);
            })
            .map_err(|e| e.to_string())?;
        let device = rx.recv_timeout(Duration::from_secs(5)).map_err(|_| "la sortie audio ne répond pas".to_string())??;
        self.output = Some(Output { device: device.clone(), stop, thread: Some(thread), error });
        Ok(device)
    }
}

fn open_stream(deck: Arc<Mutex<Deck>>, error: Arc<Mutex<Option<String>>>) -> Result<(cpal::Stream, String), String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("aucune sortie audio sur cet ordinateur")?;
    let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "sortie audio par défaut".into());
    let supported = device.default_output_config().map_err(|e| format!("sortie audio : {e}"))?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let (channels, rate) = (config.channels as usize, config.sample_rate);
    let err_fn = move |e: cpal::Error| {
        if let Ok(mut slot) = error.lock() {
            *slot = Some(e.to_string());
        }
    };
    let mut scratch: Vec<f32> = Vec::new();
    // Le fil audio ne bloque jamais : si l'application tient le deck à cet instant, ce tampon reste muet.
    // shortcut: un tampon de silence possible pendant une commande ; passer à une file sans verrou si on l'entend.
    let mut render = move |len: usize| -> Vec<f32> {
        scratch.resize(len, 0.0);
        match deck.try_lock() {
            Ok(mut d) => d.fill(&mut scratch, channels, rate),
            Err(_) => scratch.fill(0.0),
        }
        scratch.clone()
    };
    use cpal::SampleFormat as F;
    let stream = match format {
        F::F32 => device.build_output_stream(config, move |out: &mut [f32], _: &cpal::OutputCallbackInfo| out.copy_from_slice(&render(out.len())), err_fn, None),
        F::I16 => device.build_output_stream(
            config,
            move |out: &mut [i16], _: &cpal::OutputCallbackInfo| {
                let buf = render(out.len());
                for (o, s) in out.iter_mut().zip(buf) {
                    *o = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                }
            },
            err_fn,
            None,
        ),
        F::I32 => device.build_output_stream(
            config,
            move |out: &mut [i32], _: &cpal::OutputCallbackInfo| {
                let buf = render(out.len());
                for (o, s) in out.iter_mut().zip(buf) {
                    *o = (s.clamp(-1.0, 1.0) as f64 * i32::MAX as f64) as i32;
                }
            },
            err_fn,
            None,
        ),
        other => return Err(format!("format de sortie audio non pris en charge : {other}")),
    }
    .map_err(|e| format!("sortie audio : {e}"))?;
    stream.play().map_err(|e| format!("sortie audio : {e}"))?;
    Ok((stream, name))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// WAV PCM 16 bits écrit pour les tests.
    pub fn wav(path: &Path, rate: u32, channels: u16, samples: &[i16]) {
        let data_len = (samples.len() * 2) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_len).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * channels as u32 * 2).to_le_bytes());
        b.extend_from_slice(&(channels * 2).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            b.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, b).unwrap();
    }

    fn mono(values: &[f32], rate: u32) -> Arc<Track> {
        Arc::new(Track { rate, channels: 1, samples: values.to_vec() })
    }

    const CUE: Cue = Cue { volume: 1.0, looped: false, fade_in_ms: 0, fade_out_ms: 0 };

    #[test]
    fn wav_is_decoded_with_rate_channels_and_duration() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("bip.wav");
        let samples: Vec<i16> = (0..8000).flat_map(|i| [(i % 100) as i16 * 100, -1000]).collect(); // 1 s stéréo à 8 kHz
        wav(&f, 8000, 2, &samples);
        let t = Track::open(&f).unwrap();
        assert_eq!((t.rate, t.channels, t.frames(), t.duration_ms()), (8000, 2, 8000, 1000));
        assert!((t.samples[1] - (-1000.0 / 32768.0)).abs() < 1e-4, "voie droite : {}", t.samples[1]);
        let bad = dir.path().join("faux.mp3");
        std::fs::write(&bad, b"pas de l'audio").unwrap();
        assert!(Track::open(&bad).is_err());
        assert!(Track::open(&dir.path().join("absent.wav")).unwrap_err().contains("absent.wav"));
    }

    #[test]
    fn silent_until_play_then_resamples_and_ends() {
        let mut d = Deck::new();
        d.load(mono(&[0.0, 0.5, 1.0, 0.5], 4), CUE);
        let mut out = [9.0f32; 4];
        d.fill(&mut out, 1, 8);
        assert_eq!(out, [0.0; 4], "chargé mais pas lancé : silence");
        d.play();
        d.fill(&mut out, 1, 8); // sortie deux fois plus rapide : une demi-image par échantillon
        assert_eq!(out, [0.0, 0.25, 0.5, 0.75]);
        assert_eq!(d.status().position_ms, 500);
        let mut rest = [9.0f32; 8];
        d.fill(&mut rest, 1, 8);
        assert!(d.status().ended && !d.status().playing, "fin du morceau détectée");
        assert_eq!(rest[4..], [0.0; 4], "silence après la fin");
        d.play();
        assert!(!d.status().playing, "un morceau terminé ne repart pas sans retour en arrière");
        d.seek_ms(0);
        d.play();
        assert!(d.status().playing);
    }

    #[test]
    fn mono_goes_to_every_channel_with_volume_and_master() {
        let mut d = Deck::new();
        d.load(mono(&[1.0; 4], 4), Cue { volume: 0.5, ..CUE });
        d.set_master(0.5);
        d.play();
        let mut out = [0.0f32; 4];
        d.fill(&mut out, 2, 4);
        assert_eq!(out, [0.25; 4]);
    }

    #[test]
    fn loop_wraps_and_fades_shape_gain() {
        let mut d = Deck::new();
        d.load(mono(&[1.0; 10], 10), Cue { looped: true, ..CUE });
        d.play();
        let mut out = [0.0f32; 25];
        d.fill(&mut out, 1, 10);
        assert!(d.status().playing && !d.status().ended, "en boucle, jamais fini");
        assert_eq!(d.status().position_ms, 500);

        let mut d = Deck::new();
        d.load(mono(&[1.0; 10], 10), Cue { fade_in_ms: 500, fade_out_ms: 500, ..CUE });
        d.play();
        let mut out = [0.0f32; 10];
        d.fill(&mut out, 1, 10);
        assert_eq!(out[0], 0.0, "fondu d'entrée : départ à zéro");
        assert_eq!(out[5], 1.0, "à 500 ms : entrée finie, sortie pas commencée");
        assert!((out[7] - 0.6).abs() < 1e-6, "à 700 ms : fondu de sortie à 60 % : {}", out[7]);
        assert!(out[9] < 0.25, "fin du fondu de sortie : {}", out[9]);
    }

    #[test]
    fn clock_follows_load_play_seek_and_unload() {
        let mut d = Deck::new();
        let clock = d.clock();
        assert_eq!(clock.load(Ordering::Relaxed), NO_CLOCK);
        d.load(mono(&[0.0; 100], 100), CUE);
        assert_eq!(clock.load(Ordering::Relaxed), 0);
        d.play();
        d.fill(&mut [0.0; 50], 1, 100);
        assert_eq!(clock.load(Ordering::Relaxed), 500);
        d.seek_ms(200);
        assert_eq!(clock.load(Ordering::Relaxed), 200);
        d.unload();
        assert_eq!(clock.load(Ordering::Relaxed), NO_CLOCK, "même horloge après déchargement");
        d.load(mono(&[0.0; 100], 100), CUE);
        assert_eq!(clock.load(Ordering::Relaxed), 0);
    }

    /// V1 : le son de l'ordinateur est-il capturé (loopback WASAPI) ? Joue 1,5 s d'un son faible.
    /// Lancé à la main : `cargo test -p luma-audio -- --ignored loopback`.
    #[test]
    #[ignore]
    fn loopback_captures_what_the_computer_plays() {
        let mut p = Player::new();
        p.start_output().expect("sortie audio");
        let tone: Vec<f32> = (0..48_000 * 2).map(|i| (std::f32::consts::TAU * 220.0 * i as f32 / 48_000.0).sin() * 0.05).collect();
        let levels = Arc::new(Mutex::new(Vec::new()));
        let l = levels.clone();
        let cap = capture::Capture::start(&capture::CaptureSource::System, move |f| l.lock().unwrap().push(f.level)).expect("capture");
        p.deck().load(mono(&tone, 48_000), CUE);
        p.deck().play();
        std::thread::sleep(Duration::from_millis(1500));
        drop(cap);
        let v = levels.lock().unwrap();
        let max = v.iter().copied().fold(0.0f32, f32::max);
        eprintln!("loopback : {} mesures, niveau max {max}", v.len());
        assert!(v.len() > 20 && max > 0.2, "rien capturé");
    }

    #[test]
    fn output_opens_or_explains_why_not() {
        // Selon la machine : une carte son (nom renvoyé) ou un message clair, jamais de blocage.
        let mut p = Player::new();
        match p.start_output() {
            Ok(name) => {
                assert!(!name.is_empty() && p.output_status().device.is_some());
                // La carte son consomme vraiment le flux : la position avance (morceau silencieux, rien d'audible).
                p.deck().load(mono(&[0.0; 48_000], 48_000), CUE);
                p.deck().play();
                std::thread::sleep(Duration::from_millis(400));
                let st = p.deck().status();
                assert!(st.position_ms >= 100 && st.position_ms <= 700, "position après 400 ms : {} ms", st.position_ms);
                eprintln!("sortie audio réelle : {name}, position {} ms après 400 ms", st.position_ms);
            }
            Err(e) => assert!(!e.is_empty()),
        }
    }
}
