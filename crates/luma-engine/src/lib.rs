//! Moteur de Luma : file de commandes, état de la surface, fusion des sources, trame DMX.
//! Déterministe : même patch + même suite de commandes ⇒ mêmes trames. Aucune dépendance UI.
//!
//! Couverture actuelle des règles d'architecture.md § 5 (tranche verticale) :
//! couches 1 (défauts), 4 (pads/faders de groupe, couleur LTP, intensité HTP), 8 (mute, master, noir).
//! Couches 2, 3, 5, 6, 7 (timeline, IA, mémoires, effets, flash) : lots suivants.

pub mod runtime;

use luma_model::{Attr, DmxFrame, Patch, Rgb};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const PAGES: u8 = 20;
pub const COLUMNS: u8 = 8;
pub const ROWS: u8 = 8;

/// Palette des pads d'une colonne de groupe (contenu, rangée 1 → 8).
pub const PALETTE: [Rgb; 8] = [
    Rgb::new(255, 255, 255), // blanc
    Rgb::new(255, 0, 0),     // rouge
    Rgb::new(255, 96, 0),    // orange
    Rgb::new(255, 200, 0),   // jaune
    Rgb::new(0, 255, 0),     // vert
    Rgb::new(0, 64, 255),    // bleu
    Rgb::new(160, 0, 255),   // violet
    Rgb::new(255, 0, 140),   // rose
];

/// Une seule enum pour toutes les sources (souris, MIDI, API, télécommande…).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    SetPatch { patch: Patch },
    PadPress { col: u8, row: u8 },
    PadRelease { col: u8, row: u8 },
    Fader { col: u8, value: u8 },
    Mute { col: u8, on: bool },
    Master { value: u8 },
    Blackout { on: bool },
    Clear,
    PageSet { page: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandError(pub String);

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Command {
    /// Validation des bornes, faite avant la mise en file (erreur renvoyée à l'appelant).
    pub fn check(&self) -> Result<(), CommandError> {
        let col_ok = |c: u8| (1..=COLUMNS).contains(&c);
        let err = |m: &str| Err(CommandError(m.into()));
        match self {
            Command::SetPatch { patch } => patch.validate().map_err(|e| CommandError(e.to_string())),
            Command::PadPress { col, row } | Command::PadRelease { col, row } => {
                if !col_ok(*col) || !(1..=ROWS).contains(row) {
                    return err("pad hors de la grille 8×8");
                }
                Ok(())
            }
            Command::Fader { col, value } => {
                if !col_ok(*col) {
                    return err("colonne hors de 1 à 8");
                }
                if *value > 100 {
                    return err("niveau hors de 0 à 100");
                }
                Ok(())
            }
            Command::Mute { col, .. } => {
                if col_ok(*col) { Ok(()) } else { err("colonne hors de 1 à 8") }
            }
            Command::Master { value } => {
                if *value <= 100 { Ok(()) } else { err("master hors de 0 à 100") }
            }
            Command::PageSet { page } => {
                if (1..=PAGES).contains(page) { Ok(()) } else { err("page hors de 1 à 20") }
            }
            Command::Blackout { .. } | Command::Clear => Ok(()),
        }
    }
}

#[derive(Clone, Debug)]
struct GroupState {
    level: u8,
    muted: bool,
    color: Rgb,
    /// Ordre de la dernière pose de couleur (LTP entre groupes).
    color_seq: u64,
}

impl Default for GroupState {
    fn default() -> Self {
        Self { level: 0, muted: false, color: Rgb::WHITE, color_seq: 0 }
    }
}

/// Vue calculée d'un projecteur pour l'affichage (plan 2D).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FixtureView {
    pub id: String,
    pub color: Rgb,
    /// 0..=1 après master et noir.
    pub intensity: f32,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PadView {
    pub color: Rgb,
    pub active: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ColumnView {
    pub col: u8,
    pub group_id: Option<String>,
    pub label: String,
    pub level: u8,
    pub muted: bool,
    pub pads: Vec<PadView>,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct SurfaceView {
    pub page: u8,
    pub columns: Vec<ColumnView>,
    pub master: u8,
    pub blackout: bool,
}

pub struct Output {
    pub frame: DmxFrame,
    pub fixtures: Vec<FixtureView>,
}

pub struct Engine {
    patch: Patch,
    groups: HashMap<String, GroupState>,
    page: u8,
    master: u8,
    blackout: bool,
    seq: u64,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self { patch: Patch::default(), groups: HashMap::new(), page: 1, master: 100, blackout: false, seq: 0 }
    }

    /// Groupe affecté à une colonne de la page courante.
    /// shortcut: layout fixe (page 1 = groupes par ordre, autres pages vides) ; le layout éditable (S23) viendra avec les mémoires.
    fn column_group(&self, page: u8, col: u8) -> Option<&luma_model::Group> {
        if page != 1 {
            return None;
        }
        let mut gs: Vec<_> = self.patch.groups.iter().collect();
        gs.sort_by_key(|g| g.sort_order);
        gs.into_iter().nth((col - 1) as usize)
    }

    pub fn apply(&mut self, cmd: Command) -> Result<(), CommandError> {
        cmd.check()?;
        match cmd {
            Command::SetPatch { patch } => {
                // Les niveaux des groupes encore présents sont conservés : éditer le patch ne coupe pas la lumière.
                self.groups.retain(|id, _| patch.groups.iter().any(|g| &g.id == id));
                self.patch = patch;
            }
            Command::PadPress { col, row } => {
                if let Some(id) = self.column_group(self.page, col).map(|g| g.id.clone()) {
                    self.seq += 1;
                    let st = self.groups.entry(id).or_default();
                    st.color = PALETTE[(row - 1) as usize];
                    st.color_seq = self.seq;
                }
            }
            Command::PadRelease { .. } => {} // pads couleur = interrupteurs ; le relâchement sert aux flash (lot mémoires)
            Command::Fader { col, value } => {
                if let Some(id) = self.column_group(self.page, col).map(|g| g.id.clone()) {
                    self.groups.entry(id).or_default().level = value;
                }
            }
            Command::Mute { col, on } => {
                if let Some(id) = self.column_group(self.page, col).map(|g| g.id.clone()) {
                    self.groups.entry(id).or_default().muted = on;
                }
            }
            Command::Master { value } => self.master = value,
            Command::Blackout { on } => self.blackout = on,
            Command::Clear => {
                for st in self.groups.values_mut() {
                    st.level = 0;
                    st.color = Rgb::WHITE;
                    st.color_seq = 0;
                }
            }
            Command::PageSet { page } => self.page = page,
        }
        Ok(())
    }

    /// Calcule l'état logique de chaque projecteur puis la trame DMX.
    /// `dt_ms` servira aux fondus et effets ; la tranche verticale n'a pas encore d'état temporel.
    pub fn tick(&mut self, _dt_ms: u32) -> Output {
        let mut frame = DmxFrame::default();
        let mut views = Vec::with_capacity(self.patch.fixtures.len());
        let global = if self.blackout { 0.0 } else { self.master as f32 / 100.0 };

        for fx in &self.patch.fixtures {
            // Couche 4 : intensité HTP entre groupes, couleur LTP (dernière posée).
            let mut level = 0u8;
            let mut color = Rgb::WHITE;
            let mut best_seq = 0u64;
            for g in self.patch.groups.iter().filter(|g| g.members.contains(&fx.id)) {
                let st = self.groups.get(&g.id).cloned().unwrap_or_default();
                let eff = if st.muted { 0 } else { st.level };
                level = level.max(eff);
                if st.color_seq >= best_seq {
                    best_seq = st.color_seq;
                    color = st.color;
                }
            }
            // Couche 8 : master et noir.
            let intensity = level as f32 / 100.0 * global;
            views.push(FixtureView { id: fx.id.clone(), color, intensity });

            let Some(mode) = self.patch.profile(&fx.profile_id).and_then(|p| p.mode(&fx.mode_name)) else { continue };
            let has_dimmer = mode.channels.iter().any(|c| c.attr == Attr::Dimmer);
            let lit = if has_dimmer { color } else { color.scaled(intensity) };
            let has_white = mode.channels.iter().any(|c| c.attr == Attr::White);
            // RGB → RGBW : la part commune des trois primaires passe sur le blanc.
            let w = if has_white { lit.r.min(lit.g).min(lit.b) } else { 0 };
            let uni = &mut frame.0[(fx.universe - 1) as usize];
            for (i, ch) in mode.channels.iter().enumerate() {
                let v = match ch.attr {
                    Attr::Dimmer => (intensity * 255.0).round() as u8,
                    Attr::Red => lit.r - w,
                    Attr::Green => lit.g - w,
                    Attr::Blue => lit.b - w,
                    Attr::White => w,
                    _ => ch.default,
                };
                let slot = &mut uni[(fx.address - 1) as usize + i];
                *slot = (*slot).max(v); // canaux partagés (machines identiques) : HTP au canal
            }
        }
        Output { frame, fixtures: views }
    }

    pub fn surface(&self) -> SurfaceView {
        let columns = (1..=COLUMNS)
            .map(|col| {
                let g = self.column_group(self.page, col);
                let st = g.and_then(|g| self.groups.get(&g.id)).cloned().unwrap_or_default();
                ColumnView {
                    col,
                    group_id: g.map(|g| g.id.clone()),
                    label: g.map(|g| g.name.clone()).unwrap_or_default(),
                    level: if g.is_some() { st.level } else { 0 },
                    muted: g.is_some() && st.muted,
                    pads: PALETTE
                        .iter()
                        .map(|&c| PadView { color: c, active: g.is_some() && st.color_seq > 0 && st.color == c })
                        .collect(),
                }
            })
            .collect();
        SurfaceView { page: self.page, columns, master: self.master, blackout: self.blackout }
    }

    pub fn patch(&self) -> &Patch {
        &self.patch
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use luma_model::{builtin_profiles, default_groups, Fixture};

    fn fixture(id: &str, profile: &str, footprint: u16, address: u16) -> Fixture {
        let mode = builtin_profiles().into_iter().find(|p| p.id == profile).unwrap().modes[0].name.clone();
        Fixture {
            id: id.into(),
            profile_id: profile.into(),
            mode_name: mode,
            name: id.into(),
            patch_order: 0,
            universe: 1,
            address,
            footprint,
            pos2d_x: 0.0,
            pos2d_y: 0.0,
        }
    }

    /// Face (A) = f1 (RGB @1) + f2 (Dimmer+RGB @4) ; Contre (C) = f3 (RGBW @8) ; f1 aussi dans Latéraux (B).
    pub(crate) fn sample_patch() -> Patch {
        let mut groups = default_groups();
        groups[0].members = vec!["f1".into(), "f2".into()];
        groups[1].members = vec!["f1".into()];
        groups[2].members = vec!["f3".into()];
        Patch {
            profiles: builtin_profiles(),
            fixtures: vec![fixture("f1", "generic-rgb", 3, 1), fixture("f2", "generic-drgb", 4, 4), fixture("f3", "generic-rgbw", 4, 8)],
            groups,
        }
    }

    fn engine() -> Engine {
        let mut e = Engine::new();
        e.apply(Command::SetPatch { patch: sample_patch() }).unwrap();
        e
    }

    fn ch(e: &mut Engine, c: u16) -> u8 {
        e.tick(25).frame.get(1, c)
    }

    /// Aucune lumière ne sort : f1 (RGB) et f3 (RGBW) éteints, dimmer de f2 à 0.
    /// Les canaux couleur de f2 peuvent garder la couleur préparée : c'est voulu.
    fn dark(o: &Output) -> bool {
        let f = &o.frame;
        o.fixtures.iter().all(|v| v.intensity == 0.0)
            && [1, 2, 3, 4, 8, 9, 10, 11].iter().all(|&c| f.get(1, c) == 0)
    }

    #[test]
    fn faders_at_zero_on_start_nothing_lit() {
        let mut e = engine();
        let out = e.tick(25);
        assert!(dark(&out));
    }

    #[test]
    fn group_fader_scales_intensity_of_its_fixtures() {
        let mut e = engine();
        e.apply(Command::PadPress { col: 1, row: 2 }).unwrap(); // Face en rouge
        e.apply(Command::Fader { col: 1, value: 50 }).unwrap();
        assert_eq!(ch(&mut e, 1), 128); // f1 R = 255 × 0,5
        assert_eq!(ch(&mut e, 2), 0);
        assert_eq!(ch(&mut e, 4), 128); // f2 dimmer
        assert_eq!(ch(&mut e, 5), 255); // f2 R plein, l'intensité passe par le dimmer
        assert_eq!(ch(&mut e, 8), 0); // Contre non touché
    }

    #[test]
    fn pad_color_is_ltp_between_groups() {
        let mut e = engine();
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap();
        e.apply(Command::Fader { col: 2, value: 100 }).unwrap();
        e.apply(Command::PadPress { col: 1, row: 2 }).unwrap(); // Face rouge
        e.apply(Command::PadPress { col: 2, row: 6 }).unwrap(); // Latéraux bleu, posé après
        let o = e.tick(25);
        assert_eq!((o.frame.get(1, 1), o.frame.get(1, 2), o.frame.get(1, 3)), (0, 64, 255)); // f1 suit la dernière couleur
        assert_eq!(o.frame.get(1, 5), 255); // f2 (Face seule) reste rouge
    }

    #[test]
    fn intensity_is_htp_between_groups() {
        let mut e = engine();
        e.apply(Command::Fader { col: 1, value: 30 }).unwrap();
        e.apply(Command::Fader { col: 2, value: 80 }).unwrap();
        assert_eq!(ch(&mut e, 1), 204); // blanc × 0,8 : le plus haut gagne
    }

    #[test]
    fn rgbw_moves_common_part_to_white() {
        let mut e = engine();
        e.apply(Command::Fader { col: 3, value: 100 }).unwrap(); // Contre blanc par défaut
        let o = e.tick(25);
        assert_eq!([o.frame.get(1, 8), o.frame.get(1, 9), o.frame.get(1, 10), o.frame.get(1, 11)], [0, 0, 0, 255]);
    }

    #[test]
    fn master_scales_and_blackout_overrides_everything() {
        let mut e = engine();
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap();
        e.apply(Command::Master { value: 50 }).unwrap();
        assert_eq!(ch(&mut e, 1), 128);
        e.apply(Command::Blackout { on: true }).unwrap();
        assert!(dark(&e.tick(25)));
        e.apply(Command::Blackout { on: false }).unwrap();
        assert_eq!(ch(&mut e, 1), 128);
    }

    #[test]
    fn mute_zeroes_column_and_restores() {
        let mut e = engine();
        e.apply(Command::Fader { col: 3, value: 100 }).unwrap();
        e.apply(Command::Mute { col: 3, on: true }).unwrap();
        assert_eq!(ch(&mut e, 11), 0);
        assert!(e.surface().columns[2].muted);
        e.apply(Command::Mute { col: 3, on: false }).unwrap();
        assert_eq!(ch(&mut e, 11), 255);
    }

    #[test]
    fn page_change_is_lightless() {
        let mut e = engine();
        e.apply(Command::PadPress { col: 1, row: 4 }).unwrap();
        e.apply(Command::Fader { col: 1, value: 70 }).unwrap();
        let before = e.tick(25).frame;
        e.apply(Command::PageSet { page: 2 }).unwrap();
        assert_eq!(e.tick(25).frame, before);
        // Sur la page 2 vide, un fader ne touche aucun groupe.
        e.apply(Command::Fader { col: 1, value: 0 }).unwrap();
        assert_eq!(e.tick(25).frame, before);
        e.apply(Command::PageSet { page: 1 }).unwrap();
        assert_eq!(e.surface().columns[0].level, 70); // la surface se recale sur l'état réel
    }

    #[test]
    fn clear_resets_levels_and_colors() {
        let mut e = engine();
        e.apply(Command::PadPress { col: 1, row: 2 }).unwrap();
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap();
        e.apply(Command::Clear).unwrap();
        assert!(dark(&e.tick(25)));
        assert!(e.surface().columns[0].pads.iter().all(|p| !p.active));
    }

    #[test]
    fn identical_command_stream_gives_identical_frames() {
        let cmds = vec![
            Command::PadPress { col: 1, row: 3 },
            Command::Fader { col: 1, value: 42 },
            Command::Fader { col: 3, value: 90 },
            Command::Master { value: 77 },
            Command::Mute { col: 2, on: true },
        ];
        let run = || {
            let mut e = engine();
            cmds.iter()
                .map(|c| {
                    e.apply(c.clone()).unwrap();
                    e.tick(25).frame
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn out_of_range_commands_are_rejected() {
        let mut e = engine();
        assert!(e.apply(Command::Fader { col: 9, value: 10 }).is_err());
        assert!(e.apply(Command::Fader { col: 1, value: 101 }).is_err());
        assert!(e.apply(Command::PadPress { col: 1, row: 0 }).is_err());
        assert!(e.apply(Command::PageSet { page: 21 }).is_err());
    }

    #[test]
    fn editing_patch_keeps_group_levels() {
        let mut e = engine();
        e.apply(Command::Fader { col: 1, value: 60 }).unwrap();
        let p = e.patch().clone();
        e.apply(Command::SetPatch { patch: p }).unwrap();
        assert_eq!(e.surface().columns[0].level, 60);
    }

    #[test]
    fn command_json_shape_is_stable() {
        let c: Command = serde_json::from_str(r#"{"type":"fader","col":2,"value":55}"#).unwrap();
        assert_eq!(c, Command::Fader { col: 2, value: 55 });
    }
}
