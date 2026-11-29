//! Profil AKAI APC mini mk2 : messages entrants → commandes moteur, état moteur → LED.
//! Fonctions pures, testables sans contrôleur.
//!
//! Valeurs issues de la description publique du protocole de l'APC mini mk2 :
//! À VÉRIFIER sur le contrôleur et dans le document de protocole d'Akai (architecture.md § 12, V4).
//! - pads : notes 0x00–0x3F, 0x00 = en bas à gauche, 0x3F = en haut à droite ;
//! - boutons sous les pads (« track ») : notes 0x64–0x6B ; boutons de droite (« scene ») : 0x70–0x77 ;
//! - faders : CC 0x30–0x37, master CC 0x38 ;
//! - LED RGB des pads : SysEx F0 47 7F 4F 24 <len MSB> <len LSB> <pad début> <pad fin> R G B (7 bits ×2) F7 ;
//! - LED des boutons : Note On, vélocité 0 = éteint, 1 = allumé.

use luma_engine::{Command, SurfaceView, COLUMNS, PAGES};
use luma_model::Rgb;

pub const TRACK_FIRST: u8 = 0x64;
pub const SCENE_FIRST: u8 = 0x70;
pub const FADER_FIRST_CC: u8 = 0x30;
pub const MASTER_CC: u8 = 0x38;
/// Boutons de droite utilisés par Luma (les autres sont libres).
pub const SCENE_PAGE_PREV: u8 = SCENE_FIRST;
pub const SCENE_PAGE_NEXT: u8 = SCENE_FIRST + 1;
pub const SCENE_CLEAR: u8 = SCENE_FIRST + 6;
pub const SCENE_BLACKOUT: u8 = SCENE_FIRST + 7;

/// Requête d'identité MIDI universelle ; seul un appareil présent y répond.
pub const IDENTITY_REQUEST: [u8; 6] = [0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7];

/// Réponse d'identité d'un appareil Akai (fabricant 0x47) ?
pub fn is_akai_identity_reply(msg: &[u8]) -> bool {
    msg.len() >= 6 && msg[0] == 0xF0 && msg[1] == 0x7E && msg[3] == 0x06 && msg[4] == 0x02 && msg[5] == 0x47
}

/// Note d'un pad pour (colonne 1..8, rangée 1..8, rangée 1 = en haut comme à l'écran).
pub fn pad_note(col: u8, row: u8) -> u8 {
    (8 - row) * 8 + (col - 1)
}

fn pad_of_note(note: u8) -> (u8, u8) {
    (note % 8 + 1, 8 - note / 8)
}

fn level(v: u8) -> u8 {
    ((v.min(127) as u32 * 100 + 63) / 127) as u8
}

/// Traduit un message entrant. `surface` sert aux bascules (mute, noir, pages).
pub fn map_input(msg: &[u8], surface: &SurfaceView) -> Option<Command> {
    let (&status, rest) = msg.split_first()?;
    let kind = status & 0xF0;
    match (kind, rest) {
        (0x90, [note, vel]) if *vel > 0 => {
            let note = *note;
            match note {
                0x00..=0x3F => {
                    let (col, row) = pad_of_note(note);
                    Some(Command::PadPress { col, row })
                }
                n if (TRACK_FIRST..TRACK_FIRST + COLUMNS).contains(&n) => {
                    let col = n - TRACK_FIRST + 1;
                    let muted = surface.columns.get((col - 1) as usize).is_some_and(|c| c.muted);
                    Some(Command::Mute { col, on: !muted })
                }
                SCENE_PAGE_PREV => Some(Command::PageSet { page: surface.page.saturating_sub(1).max(1) }),
                SCENE_PAGE_NEXT => Some(Command::PageSet { page: (surface.page + 1).min(PAGES) }),
                SCENE_CLEAR => Some(Command::Clear),
                SCENE_BLACKOUT => Some(Command::Blackout { on: !surface.blackout }),
                _ => None,
            }
        }
        // Note Off, ou Note On de vélocité 0 : relâchement d'un pad (sert aux flash).
        (0x80, [note, _]) | (0x90, [note, 0]) if *note <= 0x3F => {
            let (col, row) = pad_of_note(*note);
            Some(Command::PadRelease { col, row })
        }
        (0xB0, [cc, v]) => match *cc {
            c if (FADER_FIRST_CC..FADER_FIRST_CC + COLUMNS).contains(&c) => {
                Some(Command::Fader { col: c - FADER_FIRST_CC + 1, value: level(*v) })
            }
            MASTER_CC => Some(Command::Master { value: level(*v) }),
            _ => None,
        },
        _ => None,
    }
}

/// SysEx couleur RGB pour un pad (composantes 0..255 découpées en deux octets de 7 bits).
pub fn pad_rgb_sysex(note: u8, c: Rgb) -> Vec<u8> {
    let split = |v: u8| [v >> 7, v & 0x7F];
    let mut m = vec![0xF0, 0x47, 0x7F, 0x4F, 0x24, 0x00, 0x08, note, note];
    m.extend(split(c.r));
    m.extend(split(c.g));
    m.extend(split(c.b));
    m.push(0xF7);
    m
}

/// État des LED que Luma pilote : 64 pads RGB, 8 boutons « track », bouton Noir.
#[derive(Clone, PartialEq, Debug)]
pub struct Leds {
    pads: [Rgb; 64],
    track: [bool; 8],
    blackout: bool,
}

impl Leds {
    /// Ce que le contrôleur doit afficher pour cet état de surface.
    /// Pad actif = couleur pleine ; couleur disponible = même couleur à 15 % ; case mémoire vide = éteint.
    pub fn from_surface(s: &SurfaceView) -> Self {
        let mut pads = [Rgb::BLACK; 64];
        for c in &s.columns {
            for (r, p) in c.pads.iter().enumerate().filter(|(_, p)| !p.empty) {
                let k = if p.active { 1.0 } else { 0.15 };
                pads[pad_note(c.col, r as u8 + 1) as usize] = p.color.scaled(k);
            }
        }
        let mut track = [false; 8];
        for c in &s.columns {
            track[(c.col - 1) as usize] = c.muted;
        }
        Self { pads, track, blackout: s.blackout }
    }

    /// Messages à envoyer pour passer de `prev` (None = tout) à `self`. Seuls les changements partent.
    pub fn diff(&self, prev: Option<&Leds>) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for (i, c) in self.pads.iter().enumerate() {
            if prev.is_none_or(|p| p.pads[i] != *c) {
                out.push(pad_rgb_sysex(i as u8, *c));
            }
        }
        for (i, on) in self.track.iter().enumerate() {
            if prev.is_none_or(|p| p.track[i] != *on) {
                out.push(vec![0x90, TRACK_FIRST + i as u8, *on as u8]);
            }
        }
        if prev.is_none_or(|p| p.blackout != self.blackout) {
            out.push(vec![0x90, SCENE_BLACKOUT, self.blackout as u8]);
        }
        out
    }

    /// Tout éteindre (à la déconnexion).
    pub fn off() -> Self {
        Self { pads: [Rgb::BLACK; 64], track: [false; 8], blackout: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use luma_engine::{ColumnView, PadView, RoleView, PALETTE};

    fn surface() -> SurfaceView {
        SurfaceView {
            page: 1,
            master: 100,
            blackout: false,
            fx: luma_engine::Engine::new().surface().fx,
            columns: (1..=8)
                .map(|col| ColumnView {
                    col,
                    role: if col <= 6 { RoleView::Group } else { RoleView::Memory },
                    group_id: (col <= 6).then(|| format!("grp-{col}")),
                    label: String::new(),
                    level: 0,
                    muted: col == 2,
                    pads: PALETTE
                        .iter()
                        .enumerate()
                        .map(|(i, &c)| PadView { color: c, active: col == 1 && i == 1, empty: col > 6, momentary: false, label: None })
                        .collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn pads_map_to_screen_grid() {
        let s = surface();
        // En bas à gauche = colonne 1, rangée 8 ; en haut à droite = colonne 8, rangée 1.
        assert_eq!(map_input(&[0x90, 0x00, 127], &s), Some(Command::PadPress { col: 1, row: 8 }));
        assert_eq!(map_input(&[0x90, 0x3F, 127], &s), Some(Command::PadPress { col: 8, row: 1 }));
        assert_eq!(map_input(&[0x90, 0x38, 127], &s), Some(Command::PadPress { col: 1, row: 1 }));
        assert_eq!(map_input(&[0x80, 0x38, 0], &s), Some(Command::PadRelease { col: 1, row: 1 }));
        assert_eq!(map_input(&[0x90, 0x38, 0], &s), Some(Command::PadRelease { col: 1, row: 1 }));
        // Le canal MIDI est ignoré.
        assert_eq!(map_input(&[0x95, 0x00, 1], &s), Some(Command::PadPress { col: 1, row: 8 }));
        for col in 1..=8 {
            for row in 1..=8 {
                assert_eq!(map_input(&[0x90, pad_note(col, row), 100], &s), Some(Command::PadPress { col, row }));
            }
        }
    }

    #[test]
    fn faders_scale_to_percent() {
        let s = surface();
        assert_eq!(map_input(&[0xB0, 0x30, 0], &s), Some(Command::Fader { col: 1, value: 0 }));
        assert_eq!(map_input(&[0xB0, 0x37, 127], &s), Some(Command::Fader { col: 8, value: 100 }));
        assert_eq!(map_input(&[0xB0, 0x31, 64], &s), Some(Command::Fader { col: 2, value: 50 }));
        assert_eq!(map_input(&[0xB0, MASTER_CC, 127], &s), Some(Command::Master { value: 100 }));
        assert_eq!(map_input(&[0xB0, 0x10, 64], &s), None);
    }

    #[test]
    fn buttons_toggle_from_current_state() {
        let s = surface();
        assert_eq!(map_input(&[0x90, TRACK_FIRST, 127], &s), Some(Command::Mute { col: 1, on: true }));
        assert_eq!(map_input(&[0x90, TRACK_FIRST + 1, 127], &s), Some(Command::Mute { col: 2, on: false })); // déjà coupée
        assert_eq!(map_input(&[0x90, SCENE_BLACKOUT, 127], &s), Some(Command::Blackout { on: true }));
        assert_eq!(map_input(&[0x90, SCENE_CLEAR, 127], &s), Some(Command::Clear));
        assert_eq!(map_input(&[0x90, SCENE_PAGE_PREV, 127], &s), Some(Command::PageSet { page: 1 })); // borne basse
        assert_eq!(map_input(&[0x90, SCENE_PAGE_NEXT, 127], &s), Some(Command::PageSet { page: 2 }));
        assert_eq!(map_input(&[0x90, TRACK_FIRST, 0], &s), None, "relâcher un bouton ne fait rien");
        assert_eq!(map_input(&[0xF8], &s), None, "horloge MIDI ignorée ici");
    }

    #[test]
    fn every_mapped_command_passes_engine_validation() {
        let s = surface();
        for status in [0x80u8, 0x90, 0xB0] {
            for d1 in 0..=127u8 {
                for d2 in [0u8, 1, 64, 127] {
                    if let Some(cmd) = map_input(&[status, d1, d2], &s) {
                        assert!(cmd.check().is_ok(), "{cmd:?} refusée par le moteur");
                    }
                }
            }
        }
    }

    #[test]
    fn rgb_sysex_layout() {
        assert_eq!(
            pad_rgb_sysex(5, Rgb::new(255, 128, 0)),
            vec![0xF0, 0x47, 0x7F, 0x4F, 0x24, 0x00, 0x08, 5, 5, 0x01, 0x7F, 0x01, 0x00, 0x00, 0x00, 0xF7]
        );
    }

    #[test]
    fn leds_reflect_surface_and_only_changes_are_sent() {
        let s = surface();
        let leds = Leds::from_surface(&s);
        assert_eq!(leds.pads[pad_note(1, 2) as usize], Rgb::new(255, 0, 0)); // pad actif : rouge plein
        assert_eq!(leds.pads[pad_note(1, 1) as usize], Rgb::WHITE.scaled(0.15)); // disponible : atténué
        assert_eq!(leds.pads[pad_note(7, 1) as usize], Rgb::BLACK); // case mémoire vide
        assert!(leds.track[1] && !leds.track[0]);

        let full = leds.diff(None);
        assert_eq!(full.len(), 64 + 8 + 1);
        assert!(leds.diff(Some(&leds)).is_empty());

        let mut s2 = s.clone();
        s2.blackout = true;
        let d = Leds::from_surface(&s2).diff(Some(&leds));
        assert_eq!(d, vec![vec![0x90, SCENE_BLACKOUT, 1]]);
        assert_eq!(Leds::off().diff(None).len(), 73);
    }

    #[test]
    fn identity_reply_detection() {
        assert!(is_akai_identity_reply(&[0xF0, 0x7E, 0x00, 0x06, 0x02, 0x47, 0x4F, 0x00, 0xF7]));
        assert!(!is_akai_identity_reply(&[0xF0, 0x7E, 0x00, 0x06, 0x02, 0x00, 0x20, 0x29, 0xF7]));
        assert!(!is_akai_identity_reply(&[0x90, 0x00, 0x7F]));
    }
}
