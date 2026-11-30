//! Couche 3 : IA lumière. Des règles, pas d'apprentissage : couleurs, intensités et mouvements
//! calculés à partir des mesures audio (niveau, bandes, temps, BPM, état musical).
//! Déterministe : mêmes mesures dans le même ordre ⇒ même lumière.

use crate::timeline::mix;
use luma_model::{AiSettings, AudioFeatures, DropFx, LiveMode, MusicState, PanTilt, Rgb, StrobeMode};
use serde::Serialize;

/// Sans mesure depuis ce délai, l'IA considère la source muette.
const SILENCE_MS: u64 = 2000;
/// Durée de l'effet DROP, en temps.
const DROP_BEATS: u64 = 4;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LiveView {
    pub mode: LiveMode,
    pub state: MusicState,
    pub bpm: f32,
    pub level: f32,
    pub bass: f32,
    pub beats: u64,
    /// Aucune mesure reçue depuis 2 s.
    pub silent: bool,
}

#[derive(Clone, Debug)]
pub struct Ai {
    pub mode: LiveMode,
    pub settings: AiSettings,
    feat: AudioFeatures,
    last_feat_ms: Option<u64>,
    beats: u64,
    /// Index de couleur courant et précédent (fondu entre les deux).
    step: u64,
    prev_step: u64,
    changed_ms: u64,
    /// Ordre LTP du dernier changement (couleur ou état) : une action manuelle plus récente l'emporte.
    pub seq: u64,
    pub pos_seq: u64,
    pulse: f32,
    drop_at: Option<u64>,
    phase: f64,
    smooth: f32,
}

/// Ce que l'IA impose à un groupe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AiLook {
    pub level: f32,
    pub color: Rgb,
}

impl Default for Ai {
    fn default() -> Self {
        Self {
            mode: LiveMode::Manual,
            settings: AiSettings::default(),
            feat: AudioFeatures::default(),
            last_feat_ms: None,
            beats: 0,
            step: 0,
            prev_step: 0,
            changed_ms: 0,
            seq: 0,
            pos_seq: 0,
            pulse: 0.0,
            drop_at: None,
            phase: 0.0,
            smooth: 0.0,
        }
    }
}

impl Ai {
    pub fn on(&self) -> bool {
        self.mode != LiveMode::Manual
    }

    pub fn view(&self, now: u64) -> LiveView {
        LiveView {
            mode: self.mode,
            state: self.feat.state,
            bpm: self.feat.bpm,
            level: self.feat.level,
            bass: self.feat.bass,
            beats: self.beats,
            silent: self.last_feat_ms.is_none_or(|t| now.saturating_sub(t) > SILENCE_MS),
        }
    }

    pub fn set_mode(&mut self, mode: LiveMode, settings: AiSettings, seq: &mut u64) {
        if mode != self.mode && mode != LiveMode::Manual {
            *seq += 1;
            self.seq = *seq; // l'IA reprend la main en s'allumant
            self.pos_seq = *seq;
        }
        self.mode = mode;
        self.settings = settings;
    }

    /// Temps entre deux changements de couleur : 64 temps (nervosité 0) à 1 temps (100).
    fn change_every(&self) -> u64 {
        let n = self.settings.nervousness.min(100) as f64 / 100.0;
        let every = 2f64.powf(6.0 - 6.0 * n).round() as u64;
        if self.mode == LiveMode::Ambiance { every.max(32) } else { every.max(1) }
    }

    fn advance(&mut self, now: u64, seq: &mut u64) {
        self.prev_step = self.step;
        self.step += 1;
        self.changed_ms = now;
        *seq += 1;
        self.seq = *seq;
    }

    pub fn features(&mut self, f: AudioFeatures, now: u64, seq: &mut u64) {
        let prev = self.feat.state;
        self.last_feat_ms = Some(now);
        if f.beat {
            self.beats += 1;
            self.pulse = 1.0;
            if self.beats.is_multiple_of(self.change_every()) {
                self.advance(now, seq);
            }
        }
        if f.state != prev {
            if f.state == MusicState::Drop {
                self.drop_at = Some(self.beats);
            }
            // Changement d'état musical : nouvelle couleur tout de suite (sauf en ambiance, qui reste lente).
            if self.mode == LiveMode::Musical {
                self.advance(now, seq);
            }
        }
        self.feat = f;
    }

    /// Avance l'horloge propre de l'IA (pulsation, mouvements, ambiance sans temps).
    pub fn tick(&mut self, dt_ms: u32, now: u64, seq: &mut u64) {
        let dt = dt_ms as f32;
        self.pulse *= (-dt / 180.0).exp();
        self.smooth += (self.feat.level - self.smooth) * (dt / 400.0).min(1.0);
        if self.last_feat_ms.is_none_or(|t| now.saturating_sub(t) > SILENCE_MS) {
            self.feat = AudioFeatures::default(); // source muette : retour au calme
        }
        let bpm = if self.feat.bpm > 0.0 { self.feat.bpm } else { 100.0 };
        // Une figure complète en 8 temps à vitesse 50 (×4 à 100, ÷4 à 0).
        let speed = 2f64.powf((self.settings.move_speed as f64 - 50.0) / 25.0);
        self.phase += dt_ms as f64 / 60_000.0 * bpm as f64 / 8.0 * speed * std::f64::consts::TAU;
        // Ambiance : changement de couleur au temps qui passe (40 s à nervosité 0, 10 s à 100).
        if self.mode == LiveMode::Ambiance {
            let every = 40_000 - 300 * self.settings.nervousness.min(100) as u64;
            if now.saturating_sub(self.changed_ms) >= every {
                self.advance(now, seq);
            }
        }
    }

    fn color_at(&self, step: u64, group: usize) -> Rgb {
        let p = &self.settings.palette;
        if p.is_empty() {
            return Rgb::WHITE;
        }
        let k = self.settings.colors_at_once.clamp(1, 3) as u64;
        p[((step + group as u64 % k) % p.len() as u64) as usize]
    }

    /// Lumière d'un groupe (`group` = rang parmi `n` groupes), avant plafond.
    pub fn look(&self, group: usize, n: usize, now: u64) -> AiLook {
        let fade = if self.mode == LiveMode::Ambiance { 3000.0 } else { 150.0 };
        let k = (now.saturating_sub(self.changed_ms) as f32 / fade).min(1.0);
        let mut color = mix(self.color_at(self.prev_step, group), self.color_at(self.step, group), k);
        let f = &self.feat;
        let mut level = match self.mode {
            LiveMode::Manual => 0.0,
            LiveMode::Ambiance => 0.45 + 0.35 * self.smooth,
            LiveMode::Musical => match f.state {
                MusicState::Calm => 0.3 + 0.3 * self.smooth,
                MusicState::Beat => 0.55 + 0.45 * self.pulse * if self.beats % 2 == group as u64 % 2 { 1.0 } else { 0.6 },
                MusicState::Rise => 0.4 + 0.6 * self.smooth,
                MusicState::Drop | MusicState::Peak => 0.75 + 0.25 * self.pulse,
            },
        };
        // Phase de l'horloge musicale : 16 éclats par temps au plus (strobe).
        let flick = |per_beat: f64| ((self.phase / std::f64::consts::TAU * 8.0 * per_beat).fract() < 0.5) as u8 as f32;
        if self.mode == LiveMode::Musical {
            if let Some(d) = self.drop_at.filter(|d| self.beats < d + DROP_BEATS) {
                let since = self.beats - d;
                match self.settings.drop {
                    DropFx::WhiteFlash => {
                        color = Rgb::WHITE;
                        level = 0.4 + 0.6 * self.pulse;
                    }
                    DropFx::Strobe => {
                        color = Rgb::WHITE;
                        level = flick(4.0);
                    }
                    DropFx::BlackThenFull => level = if since == 0 { 0.0 } else { 1.0 },
                    DropFx::Chase => level = if self.beats % n.max(1) as u64 == group as u64 { 1.0 } else { 0.1 },
                    DropFx::Complement => color = Rgb::new(255 - color.r, 255 - color.g, 255 - color.b),
                    DropFx::Rainbow => color = self.color_at(self.beats + group as u64, 0),
                }
            } else {
                let strobe = match self.settings.strobe {
                    StrobeMode::Off => false,
                    StrobeMode::Auto => f.state == MusicState::Peak && f.high > 0.6,
                    StrobeMode::Continuous => f.state != MusicState::Calm,
                };
                if strobe {
                    level *= flick(2.0);
                }
            }
        }
        AiLook { level: level.clamp(0.0, 1.0), color }
    }

    /// Position des lyres (rang `i`), ou rien si les lyres ne bougent pas.
    pub fn position(&self, i: usize) -> Option<PanTilt> {
        if self.mode == LiveMode::Manual || self.settings.move_amp == 0 {
            return None;
        }
        let amp = self.settings.move_amp as f64 / 100.0;
        let a = self.phase + i as f64 * 0.7;
        Some(PanTilt { pan: (0.5 + 0.4 * amp * a.sin()) as f32, tilt: (0.5 + 0.25 * amp * (2.0 * a).sin()) as f32 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feat(beat: bool, state: MusicState) -> AudioFeatures {
        AudioFeatures { level: 0.8, bass: 0.8, mid: 0.5, high: 0.2, beat, bpm: 120.0, state }
    }

    #[test]
    fn colors_change_on_beats_by_nervousness_and_groups_differ() {
        let mut seq = 0;
        let mut ai = Ai::default();
        ai.set_mode(LiveMode::Musical, AiSettings { nervousness: 100, colors_at_once: 2, ..Default::default() }, &mut seq);
        let before = ai.look(0, 2, 0).color;
        assert_ne!(before, ai.look(1, 2, 0).color, "deux couleurs simultanées");
        ai.features(feat(true, MusicState::Calm), 0, &mut seq);
        assert_ne!(ai.look(0, 2, 1000).color, before, "nervosité 100 : nouvelle couleur à chaque temps");
        assert_eq!(ai.seq, seq);
    }

    #[test]
    fn drop_plays_its_effect_then_returns() {
        let mut seq = 0;
        let mut ai = Ai::default();
        ai.set_mode(LiveMode::Musical, AiSettings { drop: DropFx::BlackThenFull, ..Default::default() }, &mut seq);
        ai.features(feat(true, MusicState::Rise), 0, &mut seq);
        ai.features(feat(false, MusicState::Drop), 10, &mut seq);
        assert_eq!(ai.look(0, 1, 20).level, 0.0, "premier temps du drop : noir");
        ai.features(feat(true, MusicState::Drop), 500, &mut seq);
        assert_eq!(ai.look(0, 1, 510).level, 1.0, "puis plein feu");
        for i in 0..4 {
            ai.features(feat(true, MusicState::Peak), 1000 + i * 500, &mut seq);
        }
        let after = ai.look(0, 1, 3000).level;
        assert!(after >= 0.75, "drop fini : pic, sans strobe (aigus faibles) : {after}");
    }

    #[test]
    fn silence_falls_back_to_calm_and_manual_mode_is_dark() {
        let mut seq = 0;
        let mut ai = Ai::default();
        assert_eq!(ai.look(0, 1, 0).level, 0.0);
        ai.set_mode(LiveMode::Ambiance, AiSettings::default(), &mut seq);
        ai.features(feat(true, MusicState::Peak), 0, &mut seq);
        ai.tick(25, 5000, &mut seq);
        assert!(ai.view(5000).silent);
        assert_eq!(ai.view(5000).state, MusicState::Calm);
    }
}
