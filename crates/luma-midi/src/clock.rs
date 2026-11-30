//! MIDI Clock depuis un logiciel DJ : 24 impulsions par noire (0xF8), Start (0xFA), Continue (0xFB),
//! Stop (0xFC). Le BPM est lissé sur 2 temps (48 impulsions), daté par l'horodatage µs de midir.

use luma_model::{AudioFeatures, MusicState};
use midir::{Ignore, MidiInput, MidiInputConnection};
use std::collections::VecDeque;

const PPQN: u64 = 24;

/// Suivi d'horloge, sans matériel (testable).
#[derive(Debug, Default)]
pub struct ClockTracker {
    stamps: VecDeque<u64>,
    ticks: u64,
    running: bool,
    bpm: f32,
}

impl ClockTracker {
    /// Un message (premier octet) à l'instant `us`. Renvoie des mesures à transmettre au moteur :
    /// à chaque temps, et toutes les 6 impulsions pour suivre le BPM.
    pub fn push(&mut self, us: u64, status: u8) -> Option<AudioFeatures> {
        match status {
            0xFA => {
                self.ticks = 0;
                self.stamps.clear();
                self.running = true;
                None
            }
            0xFB => {
                self.running = true;
                None
            }
            0xFC => {
                self.running = false;
                Some(self.features(false))
            }
            0xF8 => {
                // Une horloge qui arrive sans Start (logiciel déjà lancé) est suivie quand même.
                self.running = true;
                if self.stamps.back().is_some_and(|&t| us.saturating_sub(t) > 1_000_000) {
                    self.stamps.clear(); // plus d'une seconde sans impulsion : nouvelle mesure
                }
                self.stamps.push_back(us);
                if self.stamps.len() > 2 * PPQN as usize + 1 {
                    self.stamps.pop_front();
                }
                if let (Some(&a), Some(&b)) = (self.stamps.front(), self.stamps.back())
                    && self.stamps.len() > PPQN as usize / 2
                    && b > a
                {
                    let per_tick = (b - a) as f32 / (self.stamps.len() - 1) as f32;
                    self.bpm = (60_000_000.0 / (per_tick * PPQN as f32)).clamp(20.0, 300.0);
                }
                let beat = self.ticks.is_multiple_of(PPQN);
                self.ticks += 1;
                (beat || self.ticks.is_multiple_of(6)).then(|| self.features(beat))
            }
            _ => None,
        }
    }

    fn features(&self, beat: bool) -> AudioFeatures {
        // L'horloge ne dit rien du volume : en marche, niveau plein et état « beat ».
        let on = self.running as u8 as f32;
        AudioFeatures { level: on, bass: on, mid: 0.5 * on, high: 0.3 * on, beat: beat && self.running, bpm: self.bpm, state: if self.running { MusicState::Beat } else { MusicState::Calm } }
    }
}

/// Entrée MIDI Clock ouverte ; se ferme quand elle est libérée.
pub struct ClockLink {
    pub port: String,
    _conn: MidiInputConnection<()>,
}

impl ClockLink {
    pub fn connect(port: &str, mut sink: impl FnMut(AudioFeatures) + Send + 'static) -> Result<Self, String> {
        let mut mi = MidiInput::new(crate::CLIENT).map_err(|e| e.to_string())?;
        mi.ignore(Ignore::SysexAndActiveSense); // garder les messages d'horloge
        let p = mi.ports().into_iter().find(|p| mi.port_name(p).is_ok_and(|n| n == port)).ok_or_else(|| format!("{port} : port MIDI introuvable"))?;
        let mut tracker = ClockTracker::default();
        let conn = mi
            .connect(
                &p,
                "luma-clock",
                move |us, msg, _| {
                    if let Some(f) = msg.first().and_then(|&b| tracker.push(us, b)) {
                        sink(f);
                    }
                },
                (),
            )
            .map_err(|e| format!("{port} : {e}"))?;
        Ok(Self { port: port.into(), _conn: conn })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bpm_and_beats_from_clock_pulses() {
        let mut c = ClockTracker::default();
        assert!(c.push(0, 0xFA).is_none());
        let per_tick = 60_000_000 / (128 * 24); // 128 BPM
        let mut beats = 0;
        let mut last = None;
        for i in 0..(24 * 8) {
            if let Some(f) = c.push(i * per_tick, 0xF8) {
                beats += f.beat as u32;
                last = Some(f);
            }
        }
        assert_eq!(beats, 8, "un temps toutes les 24 impulsions");
        let f = last.unwrap();
        assert!((f.bpm - 128.0).abs() < 0.5, "{}", f.bpm);
        assert_eq!(f.state, MusicState::Beat);
        let stop = c.push(24 * 8 * per_tick, 0xFC).unwrap();
        assert!(!stop.beat && stop.state == MusicState::Calm && stop.level == 0.0);
    }
}
