//! Analyse audio : FFT par bandes, RMS, onsets (flux spectral), BPM de 40 à 200, sections musicales.
//! Deux usages, mêmes calculs : pré-analyse d'un morceau entier (timeline, IA par média) et analyse
//! en continu d'une source Live (son de l'ordinateur, micro ou ligne).
//! Détecteur écrit pour Luma (pas d'aubio, sous GPL).

use luma_model::{AudioFeatures, MusicState};
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Arc;

pub const FRAME: usize = 2048;
pub const HOP: usize = 512;
pub const BPM_MIN: f32 = 40.0;
pub const BPM_MAX: f32 = 200.0;
/// Résolution de la forme d'onde envoyée à l'interface.
pub const WAVE_MS: u64 = 10;

/// Mesures d'une fenêtre : niveau (RMS), énergies des trois bandes, flux spectral.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measure {
    pub rms: f32,
    pub bass: f32,
    pub mid: f32,
    pub high: f32,
    pub flux: f32,
}

/// FFT fenêtrée (Hann) et découpage en bandes : graves 20–250 Hz, médiums 250 Hz–4 kHz, aigus 4–20 kHz.
pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    buf: Vec<Complex<f32>>,
    prev: Vec<f32>,
}

impl Default for Spectrum {
    fn default() -> Self {
        Self::new()
    }
}

impl Spectrum {
    pub fn new() -> Self {
        let window = (0..FRAME).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FRAME as f32).cos()).collect();
        Self { fft: FftPlanner::new().plan_fft_forward(FRAME), window, buf: vec![Complex::default(); FRAME], prev: vec![0.0; FRAME / 2] }
    }

    /// `frame` : FRAME échantillons mono.
    pub fn measure(&mut self, frame: &[f32], rate: u32) -> Measure {
        let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len().max(1) as f32).sqrt();
        for (b, (s, w)) in self.buf.iter_mut().zip(frame.iter().zip(&self.window)) {
            *b = Complex::new(s * w, 0.0);
        }
        self.fft.process(&mut self.buf);
        let hz = rate as f32 / FRAME as f32;
        let (mut bass, mut mid, mut high, mut flux) = (0.0, 0.0, 0.0, 0.0);
        for (i, (c, prev)) in self.buf[..FRAME / 2].iter().zip(self.prev.iter_mut()).enumerate() {
            let mag = c.norm() / FRAME as f32;
            let f = i as f32 * hz;
            match f {
                f if (20.0..250.0).contains(&f) => bass += mag * mag,
                f if (250.0..4000.0).contains(&f) => mid += mag * mag,
                f if (4000.0..20000.0).contains(&f) => high += mag * mag,
                _ => {}
            }
            let l = (1.0 + 1000.0 * mag).ln();
            flux += (l - *prev).max(0.0);
            *prev = l;
        }
        Measure { rms, bass: bass.sqrt(), mid: mid.sqrt(), high: high.sqrt(), flux }
    }
}

fn percentile(v: &[f32], p: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    s[((s.len() - 1) as f32 * p) as usize]
}

/// Courbe d'onsets : flux moins sa moyenne locale (~0,4 s), négatif ramené à 0.
fn onset_curve(flux: &[f32], hop_s: f32) -> Vec<f32> {
    let w = ((0.4 / hop_s) as usize).max(1);
    let mut sum = 0.0;
    let mut out = Vec::with_capacity(flux.len());
    for (i, &f) in flux.iter().enumerate() {
        sum += f;
        if i >= w {
            sum -= flux[i - w];
        }
        out.push((f - sum / (i + 1).min(w) as f32).max(0.0));
    }
    out
}

/// Tempo par autocorrélation de la courbe d'onsets, entre 40 et 200 BPM.
/// Un léger penchant vers 120 BPM évite de prendre le double ou la moitié du tempo.
pub fn tempo(env: &[f32], hop_s: f32) -> Option<f32> {
    let lag_min = (60.0 / BPM_MAX / hop_s).floor().max(1.0) as usize;
    let lag_max = (60.0 / BPM_MIN / hop_s).ceil() as usize;
    if env.len() < lag_max * 2 {
        return None;
    }
    let energy: f32 = env.iter().map(|e| e * e).sum::<f32>() / env.len() as f32;
    if energy <= 1e-9 {
        return None;
    }
    let ac = |lag: usize| env.iter().zip(&env[lag..]).map(|(a, b)| a * b).sum::<f32>() / (env.len() - lag) as f32;
    let scores: Vec<f32> = (lag_min..=lag_max)
        .map(|lag| {
            let bpm = 60.0 / (lag as f32 * hop_s);
            let prior = (-0.5 * ((bpm / 120.0).log2() / 1.2).powi(2)).exp();
            ac(lag) * prior
        })
        .collect();
    let (i, &best) = scores.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    if best < energy * 0.05 {
        return None; // rien de périodique
    }
    // Interpolation parabolique autour du maximum : précision sous le saut d'analyse.
    let lag = lag_min + i;
    let (l, c, r) = (ac(lag.saturating_sub(1)), ac(lag), ac(lag + 1));
    let den = l - 2.0 * c + r;
    let shift = if den.abs() > 1e-12 { (0.5 * (l - r) / den).clamp(-0.5, 0.5) } else { 0.0 };
    Some((60.0 / ((lag as f32 + shift) * hop_s)).clamp(BPM_MIN, BPM_MAX))
}

/// Grille de temps : phase qui colle le mieux aux onsets, puis chaque temps recalé sur l'onset voisin.
fn beat_grid(env: &[f32], hop_s: f32, bpm: f32) -> Vec<f64> {
    let period = 60.0 / bpm as f64 / hop_s as f64; // en sauts
    let n = env.len();
    let at = |x: f64| env.get(x.round() as usize).copied().unwrap_or(0.0);
    let best = (0..period.ceil() as usize)
        .map(|o| {
            let mut s = 0.0;
            let mut x = o as f64;
            while x < n as f64 {
                s += at(x);
                x += period;
            }
            (o, s)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |b| b.0);
    let mut beats = vec![];
    let mut x = best as f64;
    let w = (period * 0.1).max(1.0) as isize;
    while x < n as f64 {
        let c = x.round() as isize;
        let snapped = (c - w..=c + w).filter(|&k| k >= 0 && (k as usize) < n).max_by(|a, b| env[*a as usize].total_cmp(&env[*b as usize])).unwrap_or(c);
        beats.push(snapped as f64);
        x = snapped as f64 + period; // la grille suit les petites variations de tempo
    }
    beats
}

/// Règles d'état musical, communes à la pré-analyse et au Live.
/// `now` : niveau moyen sur 1 s (0..=1), `ago4` : il y a 4 s, `min4` : minimum des 4 dernières secondes.
pub fn classify(now: f32, ago4: f32, min4: f32, prev: MusicState) -> MusicState {
    if now - min4 > 0.4 && matches!(prev, MusicState::Calm | MusicState::Rise | MusicState::Beat) && now > 0.6 {
        MusicState::Drop
    } else if now > 0.8 {
        MusicState::Peak
    } else if now - ago4 > 0.12 && now > 0.12 {
        MusicState::Rise
    } else if now < 0.3 {
        MusicState::Calm
    } else {
        MusicState::Beat
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Section {
    pub start_ms: u64,
    pub state: MusicState,
}

/// Analyse complète d'un morceau.
#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    pub duration_ms: u64,
    pub hop_ms: f64,
    /// Durée d'une fenêtre d'analyse : la mesure n° i porte sur [i × saut, i × saut + fenêtre].
    pub frame_ms: f64,
    pub bpm: Option<f32>,
    pub beats_ms: Vec<u64>,
    pub sections: Vec<Section>,
    /// (min, max) par tranche de 10 ms.
    pub waveform: Vec<(f32, f32)>,
    /// Par saut d'analyse : niveau, graves, médiums, aigus, normalisés 0..=1.
    pub frames: Vec<[f32; 4]>,
}

/// Une section plus courte est rattachée à la précédente (sauf un drop).
const MIN_SECTION_S: usize = 3;

pub fn analyze(track: &crate::Track) -> Analysis {
    let rate = track.rate.max(1);
    let ch = track.channels.max(1);
    let mono: Vec<f32> = track.samples.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
    let hop_s = HOP as f32 / rate as f32;

    // Une colonne par tranche de 10 ms, bornes calculées sans cumul d'arrondi.
    let cols = (track.duration_ms().div_ceil(WAVE_MS)) as usize;
    let edge = |k: usize| ((k as u64 * WAVE_MS * rate as u64 / 1000) as usize).min(mono.len());
    let waveform = (0..cols).map(|k| mono[edge(k)..edge(k + 1)].iter().fold((0f32, 0f32), |(lo, hi), &s| (lo.min(s), hi.max(s)))).collect();

    let mut spec = Spectrum::new();
    let mut measures = vec![];
    let mut frame = vec![0.0; FRAME];
    let mut start = 0;
    while start < mono.len() {
        let end = (start + FRAME).min(mono.len());
        frame[..end - start].copy_from_slice(&mono[start..end]);
        frame[end - start..].fill(0.0);
        measures.push(spec.measure(&frame, rate));
        start += HOP;
    }
    let col = |f: fn(&Measure) -> f32| measures.iter().map(f).collect::<Vec<f32>>();
    let norm = |v: Vec<f32>| {
        let top = percentile(&v, 0.95).max(1e-6);
        v.iter().map(|x| (x / top).min(1.0)).collect::<Vec<f32>>()
    };
    let (nr, nb, nm, nh) = (norm(col(|m| m.rms)), norm(col(|m| m.bass)), norm(col(|m| m.mid)), norm(col(|m| m.high)));
    let frames = (0..measures.len()).map(|i| [nr[i], nb[i], nm[i], nh[i]]).collect();

    let env = onset_curve(&col(|m| m.flux), hop_s);
    let bpm = tempo(&env, hop_s);
    // Un onset ressort quand l'attaque atteint le dernier quart de la fenêtre de Hann (le log écrase la suite) :
    // la date réelle est donc ~3/4 de trame après le début de la fenêtre qui le détecte.
    let lag_ms = (FRAME * 3 / 4) as f64 * 1000.0 / rate as f64;
    let beats_ms = bpm.map_or_else(Vec::new, |b| beat_grid(&env, hop_s, b).into_iter().map(|x| (x * hop_s as f64 * 1000.0 + lag_ms) as u64).collect());

    // Sections : niveau moyen par seconde, puis règles d'état.
    let per_s = (1.0 / hop_s).round().max(1.0) as usize;
    let secs: Vec<f32> = nr.chunks(per_s).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
    let top = percentile(&secs, 0.95).max(1e-6);
    let secs: Vec<f32> = secs.iter().map(|s| (s / top).min(1.0)).collect();
    let mut states = Vec::with_capacity(secs.len());
    let mut prev = MusicState::Calm;
    let mut drop_left = 0;
    for i in 0..secs.len() {
        let ago4 = secs[i.saturating_sub(4)];
        let min4 = secs[i.saturating_sub(4)..=i].iter().copied().fold(f32::MAX, f32::min);
        let mut s = classify(secs[i], ago4, min4, prev);
        if drop_left > 0 {
            s = MusicState::Drop; // un drop dure 4 s
            drop_left -= 1;
        } else if s == MusicState::Drop {
            drop_left = 3;
        }
        states.push(s);
        prev = s;
    }
    let mut runs: Vec<(usize, MusicState)> = vec![];
    for (i, &s) in states.iter().enumerate() {
        if runs.last().is_none_or(|l| l.1 != s) {
            runs.push((i, s));
        }
    }
    // Sections trop courtes : rattachées à la précédente.
    let mut merged: Vec<(usize, MusicState)> = vec![];
    for (k, &(i, s)) in runs.iter().enumerate() {
        let len = runs.get(k + 1).map_or(secs.len(), |n| n.0) - i;
        match merged.last() {
            Some(_) if len < MIN_SECTION_S && s != MusicState::Drop => {}
            Some(l) if l.1 == s => {}
            _ => merged.push((i, s)),
        }
    }
    let sec_ms = per_s as f64 * hop_s as f64 * 1000.0;
    let sections = merged.into_iter().map(|(i, state)| Section { start_ms: (i as f64 * sec_ms) as u64, state }).collect();

    Analysis { duration_ms: track.duration_ms(), hop_ms: hop_s as f64 * 1000.0, frame_ms: FRAME as f64 * 1000.0 / rate as f64, bpm, beats_ms, sections, waveform, frames }
}

impl Analysis {
    pub fn state_at(&self, ms: u64) -> MusicState {
        self.sections.iter().take_while(|s| s.start_ms <= ms).last().map_or(MusicState::Calm, |s| s.state)
    }

    /// Mesures à la position `ms` du lecteur ; `beat` si un temps est tombé dans ]prev_ms, ms].
    pub fn features_at(&self, ms: u64, prev_ms: u64) -> AudioFeatures {
        // Fenêtre centrée sur la position du lecteur.
        let i = (((ms as f64 - self.frame_ms / 2.0).max(0.0) / self.hop_ms) as usize).min(self.frames.len().saturating_sub(1));
        let f = self.frames.get(i).copied().unwrap_or_default();
        let beat = ms > prev_ms && self.beats_ms.iter().any(|&b| b > prev_ms && b <= ms);
        AudioFeatures { level: f[0], bass: f[1], mid: f[2], high: f[3], beat, bpm: self.bpm.unwrap_or(0.0), state: self.state_at(ms) }
    }
}

/// Analyse en continu d'une source Live (échantillons mono, dans l'ordre d'arrivée).
pub struct LiveAnalyzer {
    rate: u32,
    spec: Spectrum,
    ring: VecDeque<f32>,
    since_hop: usize,
    flux: VecDeque<f32>,
    /// Maxima récents qui redescendent lentement : normalisation sans connaître le morceau.
    peak: [f32; 4],
    secs: VecDeque<f32>,
    sec_acc: (f32, usize),
    state: MusicState,
    drop_left: u32,
    bpm: f32,
    candidate: f32,
    hops: usize,
    last_onset: usize,
    beat: bool,
    last: AudioFeatures,
}

impl LiveAnalyzer {
    pub fn new(rate: u32) -> Self {
        Self {
            rate: rate.max(1),
            spec: Spectrum::new(),
            ring: VecDeque::from(vec![0.0; FRAME]),
            since_hop: 0,
            flux: VecDeque::new(),
            peak: [1e-3; 4],
            secs: VecDeque::new(),
            sec_acc: (0.0, 0),
            state: MusicState::Calm,
            drop_left: 0,
            bpm: 0.0,
            candidate: 0.0,
            hops: 0,
            last_onset: 0,
            beat: false,
            last: AudioFeatures::default(),
        }
    }

    pub fn push(&mut self, mono: &[f32]) {
        for &s in mono {
            self.ring.pop_front();
            self.ring.push_back(s);
            self.since_hop += 1;
            if self.since_hop == HOP {
                self.since_hop = 0;
                self.hop();
            }
        }
    }

    fn hop(&mut self) {
        let frame: Vec<f32> = self.ring.iter().copied().collect();
        let m = self.spec.measure(&frame, self.rate);
        self.hops += 1;
        let hop_s = HOP as f32 / self.rate as f32;
        let per_s = (1.0 / hop_s).round() as usize;
        // Normalisation : maximum récent, qui redescend de moitié en ~20 s.
        let decay = 0.5f32.powf(hop_s / 20.0);
        let vals = [m.rms, m.bass, m.mid, m.high];
        let mut n = [0.0; 4];
        for k in 0..4 {
            self.peak[k] = (self.peak[k] * decay).max(vals[k]).max(1e-4);
            n[k] = (vals[k] / self.peak[k]).min(1.0);
        }
        // Onset : flux nettement au-dessus de sa moyenne récente, avec une période réfractaire.
        self.flux.push_back(m.flux);
        if self.flux.len() > 8 * per_s {
            self.flux.pop_front();
        }
        let recent: Vec<f32> = self.flux.iter().rev().take(per_s).copied().collect();
        let mean = recent.iter().sum::<f32>() / recent.len() as f32;
        let sd = (recent.iter().map(|f| (f - mean).powi(2)).sum::<f32>() / recent.len() as f32).sqrt();
        let refractory = if self.bpm > 0.0 { (0.5 * 60.0 / self.bpm / hop_s) as usize } else { (0.25 / hop_s) as usize };
        if m.flux > mean + 1.5 * sd && m.flux > 1e-3 && self.hops - self.last_onset > refractory && n[0] > 0.05 {
            self.last_onset = self.hops;
            self.beat = true;
        }
        // Tempo : recalculé chaque seconde sur les 8 dernières ; adopté s'il se confirme.
        if self.hops.is_multiple_of(per_s) && self.flux.len() >= 6 * per_s {
            let env = onset_curve(&self.flux.iter().copied().collect::<Vec<_>>(), hop_s);
            if let Some(b) = tempo(&env, hop_s) {
                if self.bpm > 0.0 && (b - self.bpm).abs() / self.bpm < 0.04 {
                    self.bpm = 0.8 * self.bpm + 0.2 * b;
                } else if self.candidate > 0.0 && (b - self.candidate).abs() / self.candidate < 0.04 {
                    self.bpm = b;
                } else {
                    self.candidate = b;
                }
            }
        }
        // État musical : niveau moyen par seconde, mêmes règles que la pré-analyse.
        self.sec_acc.0 += n[0];
        self.sec_acc.1 += 1;
        if self.sec_acc.1 >= per_s {
            self.secs.push_back(self.sec_acc.0 / self.sec_acc.1 as f32);
            self.sec_acc = (0.0, 0);
            if self.secs.len() > 5 {
                self.secs.pop_front();
            }
            let now = *self.secs.back().unwrap_or(&0.0);
            let ago4 = *self.secs.front().unwrap_or(&0.0);
            let min4 = self.secs.iter().copied().fold(f32::MAX, f32::min);
            let s = classify(now, ago4, min4, self.state);
            self.state = if self.drop_left > 0 {
                self.drop_left -= 1;
                MusicState::Drop
            } else {
                if s == MusicState::Drop {
                    self.drop_left = 3;
                }
                s
            };
        }
        self.last = AudioFeatures { level: n[0], bass: n[1], mid: n[2], high: n[3], beat: false, bpm: self.bpm, state: self.state };
    }

    /// Dernières mesures ; `beat` si un temps est tombé depuis l'appel précédent.
    pub fn take(&mut self) -> AudioFeatures {
        let f = AudioFeatures { beat: self.beat, ..self.last };
        self.beat = false;
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;

    const RATE: u32 = 22_050;

    /// Clics (éclats de 10 ms) à `bpm`, avec un léger bruit de fond.
    fn clicks(bpm: f32, secs: f32, amp: f32) -> Vec<f32> {
        let n = (RATE as f32 * secs) as usize;
        let period = (60.0 / bpm * RATE as f32) as usize;
        let mut seed = 1u32;
        (0..n)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5;
                let click = if i % period < RATE as usize / 100 { amp * noise * 2.0 } else { 0.0 };
                click + 0.01 * noise
            })
            .collect()
    }

    fn track(samples: Vec<f32>) -> Track {
        Track { rate: RATE, channels: 1, samples }
    }

    #[test]
    fn bpm_and_beats_of_a_click_track() {
        for bpm in [72.0, 120.0, 174.0] {
            let a = analyze(&track(clicks(bpm, 20.0, 0.8)));
            let got = a.bpm.unwrap_or(0.0);
            assert!((got - bpm).abs() <= 1.0, "attendu {bpm} BPM, trouvé {got}");
            let expected = (20.0 * bpm / 60.0) as usize;
            assert!(a.beats_ms.len().abs_diff(expected) <= 1, "{} temps pour {expected} attendus", a.beats_ms.len());
            let period = 60_000.0 / bpm;
            // Chaque temps tombe sur un clic (à un saut d'analyse près).
            assert!(
                a.beats_ms.iter().all(|&b| {
                    let r = b as f32 % period;
                    r < 30.0 || period - r < 30.0
                }),
                "temps décalés : {:?}",
                &a.beats_ms[..4]
            );
        }
        assert_eq!(analyze(&track(vec![0.0; RATE as usize * 10])).bpm, None, "silence : pas de tempo");
    }

    #[test]
    fn waveform_bands_and_duration() {
        let n = RATE as usize * 2;
        let sine = |f: f32| (0..n).map(move |i| (std::f32::consts::TAU * f * i as f32 / RATE as f32).sin() * 0.5);
        let a = analyze(&track(sine(80.0).collect()));
        assert_eq!(a.duration_ms, 2000);
        assert_eq!(a.waveform.len(), 200, "une colonne par 10 ms");
        assert!((a.waveform[50].1 - 0.5).abs() < 0.01 && (a.waveform[50].0 + 0.5).abs() < 0.01);
        let bass: Vec<f32> = sine(80.0).take(FRAME).collect();
        let m = Spectrum::new().measure(&bass, RATE);
        assert!(m.bass > 10.0 * m.mid && m.bass > 10.0 * m.high, "80 Hz = graves : {m:?}");
        let hi: Vec<f32> = sine(8000.0).take(FRAME).collect();
        let m = Spectrum::new().measure(&hi, RATE);
        assert!(m.high > 10.0 * m.bass, "8 kHz = aigus : {m:?}");
    }

    #[test]
    fn sections_calm_rise_then_drop() {
        // 12 s calmes, 12 s de montée, puis 12 s fortes d'un coup.
        let mut s = clicks(120.0, 12.0, 0.05);
        let rise = clicks(120.0, 12.0, 1.0);
        let len = rise.len();
        s.extend(rise.iter().enumerate().map(|(i, x)| x * (0.05 + 0.55 * i as f32 / len as f32)));
        s.extend(clicks(120.0, 12.0, 1.0));
        let a = analyze(&track(s));
        let states: Vec<MusicState> = a.sections.iter().map(|s| s.state).collect();
        let pos = |st| states.iter().position(|&s| s == st);
        assert_eq!(states[0], MusicState::Calm, "{:?}", a.sections);
        let (rise, drop) = (pos(MusicState::Rise).unwrap_or_else(|| panic!("montée : {:?}", a.sections)), pos(MusicState::Drop).unwrap_or_else(|| panic!("drop : {:?}", a.sections)));
        assert!(rise < drop, "{:?}", a.sections);
        let drop_at = a.sections[drop].start_ms;
        assert!((23_000..=26_000).contains(&drop_at), "drop au début de la partie forte : {drop_at} ms");
        assert_eq!(a.features_at(drop_at + 100, drop_at).state, MusicState::Drop);
    }

    #[test]
    fn live_analyzer_finds_beats_tempo_and_level() {
        let mut live = LiveAnalyzer::new(RATE);
        let s = clicks(128.0, 12.0, 0.8);
        let mut beats = 0usize;
        for chunk in s.chunks(RATE as usize / 40) {
            live.push(chunk);
            if live.take().beat {
                beats += 1;
            }
        }
        let f = live.take();
        assert!((f.bpm - 128.0).abs() <= 2.0, "BPM en direct : {}", f.bpm);
        let expected = 12 * 128 / 60;
        assert!(beats.abs_diff(expected) <= 3, "{beats} temps pour {expected} attendus");
        let mut quiet = LiveAnalyzer::new(RATE);
        quiet.push(&vec![0.0; RATE as usize * 3]);
        let q = quiet.take();
        assert!(!q.beat && q.level < 0.01, "{q:?}");
    }
}
