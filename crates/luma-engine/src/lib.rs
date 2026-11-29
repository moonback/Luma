//! Moteur de Luma : file de commandes, état de la surface, fusion des sources, trame DMX.
//! Déterministe : même patch + même suite de commandes ⇒ mêmes trames. Aucune dépendance UI.
//!
//! Couverture des règles d'architecture.md § 5 :
//! couches 1 (défauts), 4 (pads/faders de groupe : couleur LTP, intensité HTP),
//! 5 (mémoires partielles : interrupteur, flash, flash solo, fondus, fader de colonne), 8 (mute, master, noir).
//! Couches 2, 3, 6, 7 (timeline, IA, effets, flash global) : lots suivants.

pub mod runtime;

use luma_model::{Attr, DmxFrame, MemBehavior, Memory, Patch, Rgb};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const PAGES: u8 = 20;
pub const COLUMNS: u8 = 8;
pub const ROWS: u8 = 8;
/// Niveau initial d'une colonne de mémoires.
/// shortcut: 100 (et non 0 comme les groupes) pour qu'une mémoire rappelée s'allume tout de suite.
pub const MEM_LEVEL_DEFAULT: u8 = 100;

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
    SetMemories { memories: Vec<Memory> },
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

fn slot_ok(page: u8, col: u8, row: u8) -> bool {
    (1..=PAGES).contains(&page) && (1..=COLUMNS).contains(&col) && (1..=ROWS).contains(&row)
}

impl Command {
    /// Validation des bornes, faite avant la mise en file (erreur renvoyée à l'appelant).
    pub fn check(&self) -> Result<(), CommandError> {
        let col_ok = |c: u8| (1..=COLUMNS).contains(&c);
        let err = |m: &str| Err(CommandError(m.into()));
        match self {
            Command::SetPatch { patch } => patch.validate().map_err(|e| CommandError(e.to_string())),
            Command::SetMemories { memories } => {
                let mut seen = HashSet::new();
                for m in memories {
                    if !slot_ok(m.page, m.col, m.row) {
                        return err("mémoire hors de la grille (page 1–20, 8×8)");
                    }
                    if !seen.insert((m.page, m.col, m.row)) {
                        return err("deux mémoires sur le même pad");
                    }
                    if m.values.values().any(|v| v.level.is_some_and(|l| l > 100)) {
                        return err("niveau de mémoire hors de 0 à 100");
                    }
                }
                Ok(())
            }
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

/// Rôle d'une colonne de la surface.
/// shortcut: disposition fixe — page 1 : un groupe par colonne (ordre du patch), colonnes restantes = mémoires ;
/// pages 2 à 20 : 8 colonnes de mémoires. La disposition éditable (S23) viendra plus tard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnRole {
    Group(usize),
    Memory,
}

pub fn column_role(patch: &Patch, page: u8, col: u8) -> ColumnRole {
    let n = patch.groups.len().min(COLUMNS as usize);
    if page == 1 && (col as usize) <= n {
        ColumnRole::Group(col as usize - 1)
    } else {
        ColumnRole::Memory
    }
}

fn sorted_groups(patch: &Patch) -> Vec<&luma_model::Group> {
    let mut gs: Vec<_> = patch.groups.iter().collect();
    gs.sort_by_key(|g| g.sort_order);
    gs
}

#[derive(Clone, Debug)]
struct GroupState {
    level: u8,
    muted: bool,
    color: Rgb,
    /// Ordre de la dernière pose de couleur (LTP entre sources).
    color_seq: u64,
}

impl Default for GroupState {
    fn default() -> Self {
        Self { level: 0, muted: false, color: Rgb::WHITE, color_seq: 0 }
    }
}

type Slot = (u8, u8, u8);

/// Une mémoire en cours (ou en train de s'éteindre).
#[derive(Clone, Debug)]
struct Active {
    slot: Slot,
    seq: u64,
    /// 0..=1, suit `target` à la vitesse du fondu.
    weight: f32,
    target: f32,
    solo: bool,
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
    /// Case mémoire vide.
    pub empty: bool,
    /// Mémoire en flash : bordure en pointillés.
    pub momentary: bool,
    pub label: Option<String>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RoleView {
    Group,
    Memory,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ColumnView {
    pub col: u8,
    pub role: RoleView,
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
    memories: HashMap<Slot, Memory>,
    active: Vec<Active>,
    /// Niveau et mute des colonnes de mémoires, par (page, colonne).
    mem_levels: HashMap<(u8, u8), u8>,
    mem_mutes: HashSet<(u8, u8)>,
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
        Self {
            patch: Patch::default(),
            groups: HashMap::new(),
            memories: HashMap::new(),
            active: Vec::new(),
            mem_levels: HashMap::new(),
            mem_mutes: HashSet::new(),
            page: 1,
            master: 100,
            blackout: false,
            seq: 0,
        }
    }

    fn role(&self, col: u8) -> ColumnRole {
        column_role(&self.patch, self.page, col)
    }

    fn group_id(&self, idx: usize) -> Option<String> {
        sorted_groups(&self.patch).get(idx).map(|g| g.id.clone())
    }

    fn mem_level(&self, page: u8, col: u8) -> f32 {
        if self.mem_mutes.contains(&(page, col)) {
            return 0.0;
        }
        *self.mem_levels.get(&(page, col)).unwrap_or(&MEM_LEVEL_DEFAULT) as f32 / 100.0
    }

    fn is_on(&self, slot: Slot) -> bool {
        self.active.iter().any(|a| a.slot == slot && a.target > 0.0)
    }

    fn activate(&mut self, slot: Slot, solo: bool) {
        self.seq += 1;
        let seq = self.seq;
        match self.active.iter_mut().find(|a| a.slot == slot) {
            Some(a) => {
                a.target = 1.0;
                a.seq = seq;
                a.solo = solo;
            }
            None => self.active.push(Active { slot, seq, weight: 0.0, target: 1.0, solo }),
        }
    }

    fn release(&mut self, slot: Slot) {
        for a in self.active.iter_mut().filter(|a| a.slot == slot) {
            a.target = 0.0;
        }
    }

    fn press_memory(&mut self, slot: Slot) {
        let Some(m) = self.memories.get(&slot) else { return }; // case vide : rien
        match m.behavior {
            MemBehavior::Toggle => {
                if self.is_on(slot) {
                    self.release(slot);
                } else {
                    // Un autre pad interrupteur de la même colonne est remplacé.
                    let (p, c, _) = slot;
                    let others: Vec<Slot> = self
                        .active
                        .iter()
                        .filter(|a| a.slot.0 == p && a.slot.1 == c && a.slot != slot)
                        .filter(|a| self.memories.get(&a.slot).is_some_and(|m| m.behavior == MemBehavior::Toggle))
                        .map(|a| a.slot)
                        .collect();
                    for o in others {
                        self.release(o);
                    }
                    self.activate(slot, false);
                }
            }
            MemBehavior::Flash => self.activate(slot, false),
            MemBehavior::FlashSolo => self.activate(slot, true),
        }
    }

    pub fn apply(&mut self, cmd: Command) -> Result<(), CommandError> {
        cmd.check()?;
        match cmd {
            Command::SetPatch { patch } => {
                // Les niveaux des groupes encore présents sont conservés : éditer le patch ne coupe pas la lumière.
                self.groups.retain(|id, _| patch.groups.iter().any(|g| &g.id == id));
                self.patch = patch;
            }
            Command::SetMemories { memories } => {
                self.memories = memories.into_iter().map(|m| ((m.page, m.col, m.row), m)).collect();
                // Une mémoire effacée s'éteint ; une mémoire modifiée garde son état allumé.
                let known: HashSet<Slot> = self.memories.keys().copied().collect();
                self.active.retain(|a| known.contains(&a.slot));
            }
            Command::PadPress { col, row } => match self.role(col) {
                ColumnRole::Group(i) => {
                    if let Some(id) = self.group_id(i) {
                        self.seq += 1;
                        let st = self.groups.entry(id).or_default();
                        st.color = PALETTE[(row - 1) as usize];
                        st.color_seq = self.seq;
                    }
                }
                ColumnRole::Memory => self.press_memory((self.page, col, row)),
            },
            Command::PadRelease { col, row } => {
                let slot = (self.page, col, row);
                if self.role(col) == ColumnRole::Memory
                    && self.memories.get(&slot).is_some_and(|m| m.behavior != MemBehavior::Toggle)
                {
                    self.release(slot);
                }
            }
            Command::Fader { col, value } => match self.role(col) {
                ColumnRole::Group(i) => {
                    if let Some(id) = self.group_id(i) {
                        self.groups.entry(id).or_default().level = value;
                    }
                }
                ColumnRole::Memory => {
                    self.mem_levels.insert((self.page, col), value);
                }
            },
            Command::Mute { col, on } => match self.role(col) {
                ColumnRole::Group(i) => {
                    if let Some(id) = self.group_id(i) {
                        self.groups.entry(id).or_default().muted = on;
                    }
                }
                ColumnRole::Memory => {
                    if on {
                        self.mem_mutes.insert((self.page, col));
                    } else {
                        self.mem_mutes.remove(&(self.page, col));
                    }
                }
            },
            Command::Master { value } => self.master = value,
            Command::Blackout { on } => self.blackout = on,
            Command::Clear => {
                for st in self.groups.values_mut() {
                    st.level = 0;
                    st.color = Rgb::WHITE;
                    st.color_seq = 0;
                }
                self.active.clear();
            }
            Command::PageSet { page } => self.page = page,
        }
        Ok(())
    }

    /// Avance les fondus de `dt_ms`, puis calcule l'état de chaque projecteur et la trame DMX.
    pub fn tick(&mut self, dt_ms: u32) -> Output {
        for a in &mut self.active {
            let fade = self.memories.get(&a.slot).map_or(0, |m| m.fade_ms);
            let step = if fade == 0 { 1.0 } else { dt_ms as f32 / fade as f32 };
            a.weight = if a.target > a.weight { (a.weight + step).min(a.target) } else { (a.weight - step).max(a.target) };
        }
        self.active.retain(|a| a.target > 0.0 || a.weight > 0.0);

        let mut frame = DmxFrame::default();
        let mut views = Vec::with_capacity(self.patch.fixtures.len());
        let global = if self.blackout { 0.0 } else { self.master as f32 / 100.0 };
        let solo = self.active.iter().any(|a| a.solo && a.target > 0.0);

        for fx in &self.patch.fixtures {
            // Couche 4 : intensité HTP entre groupes, couleur LTP (dernière posée).
            let mut level = 0.0_f32;
            let mut color = Rgb::WHITE;
            let mut best_seq = 0u64;
            for g in self.patch.groups.iter().filter(|g| g.members.contains(&fx.id)) {
                let st = self.groups.get(&g.id).cloned().unwrap_or_default();
                let eff = if st.muted { 0 } else { st.level };
                level = level.max(eff as f32 / 100.0);
                if st.color_seq >= best_seq {
                    best_seq = st.color_seq;
                    color = st.color;
                }
            }
            // Couche 5 : mémoires actives. Partielles : seuls les attributs enregistrés sont imposés.
            for a in &self.active {
                if solo && !a.solo {
                    continue; // flash solo : les autres mémoires sont masquées pendant l'appui
                }
                let Some(v) = self.memories.get(&a.slot).and_then(|m| m.values.get(&fx.id)) else { continue };
                let k = a.weight * self.mem_level(a.slot.0, a.slot.1);
                if let Some(l) = v.level {
                    level = level.max(l as f32 / 100.0 * k); // HTP
                }
                if let Some(c) = v.color {
                    if a.weight > 0.0 && a.seq >= best_seq {
                        best_seq = a.seq; // LTP
                        color = c;
                    }
                }
            }
            // Couche 8 : master et noir.
            let intensity = level * global;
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
        let groups = sorted_groups(&self.patch);
        let columns = (1..=COLUMNS)
            .map(|col| match self.role(col) {
                ColumnRole::Group(i) => {
                    let g = groups[i];
                    let st = self.groups.get(&g.id).cloned().unwrap_or_default();
                    ColumnView {
                        col,
                        role: RoleView::Group,
                        group_id: Some(g.id.clone()),
                        label: g.name.clone(),
                        level: st.level,
                        muted: st.muted,
                        pads: PALETTE
                            .iter()
                            .map(|&c| PadView { color: c, active: st.color_seq > 0 && st.color == c, empty: false, momentary: false, label: None })
                            .collect(),
                    }
                }
                ColumnRole::Memory => ColumnView {
                    col,
                    role: RoleView::Memory,
                    group_id: None,
                    label: "Mémoires".into(),
                    level: *self.mem_levels.get(&(self.page, col)).unwrap_or(&MEM_LEVEL_DEFAULT),
                    muted: self.mem_mutes.contains(&(self.page, col)),
                    pads: (1..=ROWS)
                        .map(|row| match self.memories.get(&(self.page, col, row)) {
                            Some(m) => PadView {
                                color: m.pad_color(),
                                active: self.is_on((self.page, col, row)),
                                empty: false,
                                momentary: m.behavior != MemBehavior::Toggle,
                                label: Some(m.name.clone()),
                            },
                            None => PadView { color: Rgb::BLACK, active: false, empty: true, momentary: false, label: None },
                        })
                        .collect(),
                },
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
    use luma_model::{builtin_profiles, default_groups, Fixture, MemValue};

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
    /// Six groupes ⇒ colonnes 7 et 8 de la page 1 = mémoires.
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
        o.fixtures.iter().all(|v| v.intensity == 0.0) && [1, 2, 3, 4, 8, 9, 10, 11].iter().all(|&c| f.get(1, c) == 0)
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
        // Sur la page 2 (mémoires vides), un fader ne touche aucun groupe.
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

    // ---------- Mémoires (architecture.md § 5.3) ----------

    fn mem(page: u8, col: u8, row: u8, behavior: MemBehavior, fade_ms: u32, values: &[(&str, Option<Rgb>, Option<u8>)]) -> Memory {
        Memory {
            id: format!("m{page}{col}{row}"),
            page,
            col,
            row,
            name: format!("M {col}.{row}"),
            fade_ms,
            behavior,
            values: values.iter().map(|(f, c, l)| (f.to_string(), MemValue { color: *c, level: *l })).collect(),
        }
    }

    const BLUE: Rgb = Rgb::new(0, 0, 255);
    const GREEN: Rgb = Rgb::new(0, 255, 0);

    fn with_mems(mems: Vec<Memory>) -> Engine {
        let mut e = engine();
        e.apply(Command::SetMemories { memories: mems }).unwrap();
        e
    }

    #[test]
    fn layout_page1_groups_then_memories() {
        let e = engine();
        let s = e.surface();
        assert_eq!(s.columns[5].role, RoleView::Group);
        assert_eq!(s.columns[6].role, RoleView::Memory);
        assert!(s.columns[6].pads.iter().all(|p| p.empty));
    }

    #[test]
    fn memory_toggle_recalls_and_replaces_within_column() {
        let mut e = with_mems(vec![
            mem(1, 7, 1, MemBehavior::Toggle, 0, &[("f3", Some(BLUE), Some(100))]),
            mem(1, 7, 2, MemBehavior::Toggle, 0, &[("f3", Some(GREEN), Some(50))]),
        ]);
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap();
        let o = e.tick(25);
        assert_eq!([o.frame.get(1, 8), o.frame.get(1, 9), o.frame.get(1, 10)], [0, 0, 255]); // f3 bleu plein
        assert!(e.surface().columns[6].pads[0].active);
        e.apply(Command::PadPress { col: 7, row: 2 }).unwrap(); // remplace la 1 dans la même colonne
        let o = e.tick(25);
        assert_eq!(o.frame.get(1, 9), 128); // vert à 50 %
        let s = e.surface();
        assert!(!s.columns[6].pads[0].active && s.columns[6].pads[1].active);
        e.apply(Command::PadPress { col: 7, row: 2 }).unwrap(); // réappuyer éteint
        assert!(dark(&e.tick(25)));
    }

    #[test]
    fn partial_memory_only_touches_its_attrs() {
        let mut e = with_mems(vec![mem(1, 7, 1, MemBehavior::Toggle, 0, &[("f1", Some(BLUE), None)])]);
        e.apply(Command::PadPress { col: 1, row: 2 }).unwrap(); // Face rouge
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap();
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap(); // mémoire « couleur seule » sur f1
        let o = e.tick(25);
        assert_eq!((o.frame.get(1, 1), o.frame.get(1, 3)), (0, 255), "f1 passe en bleu, intensité inchangée");
        assert_eq!(o.frame.get(1, 5), 255, "f2 (absent de la mémoire) reste rouge");
        assert_eq!(o.frame.get(1, 4), 255, "le dimmer de f2 n'est pas touché");
    }

    #[test]
    fn group_color_pressed_after_memory_wins_back() {
        let mut e = with_mems(vec![mem(1, 7, 1, MemBehavior::Toggle, 0, &[("f1", Some(BLUE), Some(100))])]);
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap();
        e.apply(Command::PadPress { col: 1, row: 2 }).unwrap(); // rouge sur Face, posé après
        let o = e.tick(25);
        assert_eq!((o.frame.get(1, 1), o.frame.get(1, 3)), (255, 0)); // LTP : le rouge gagne
    }

    #[test]
    fn memory_and_group_intensity_are_htp() {
        let mut e = with_mems(vec![mem(1, 7, 1, MemBehavior::Toggle, 0, &[("f2", None, Some(40))])]);
        e.apply(Command::Fader { col: 1, value: 70 }).unwrap();
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap();
        assert_eq!(ch(&mut e, 4), 179); // max(70 %, 40 %)
        e.apply(Command::Fader { col: 1, value: 10 }).unwrap();
        assert_eq!(ch(&mut e, 4), 102); // max(10 %, 40 %)
    }

    #[test]
    fn flash_is_held_only_and_solo_masks_other_memories() {
        let mut e = with_mems(vec![
            mem(1, 7, 1, MemBehavior::Toggle, 0, &[("f3", None, Some(100))]),
            mem(1, 8, 1, MemBehavior::Flash, 0, &[("f1", None, Some(100))]),
            mem(1, 8, 2, MemBehavior::FlashSolo, 0, &[("f2", None, Some(100))]),
        ]);
        e.apply(Command::PadPress { col: 8, row: 1 }).unwrap();
        assert_eq!(ch(&mut e, 1), 255);
        assert!(e.surface().columns[7].pads[0].momentary);
        e.apply(Command::PadRelease { col: 8, row: 1 }).unwrap();
        assert_eq!(ch(&mut e, 1), 0, "flash relâché = éteint");

        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap(); // f3 allumé par une mémoire
        assert_eq!(ch(&mut e, 11), 255);
        e.apply(Command::PadPress { col: 8, row: 2 }).unwrap(); // flash solo
        let o = e.tick(25);
        assert_eq!((o.frame.get(1, 4), o.frame.get(1, 11)), (255, 0), "solo : seule sa mémoire reste");
        e.apply(Command::PadRelease { col: 8, row: 2 }).unwrap();
        assert_eq!(ch(&mut e, 11), 255, "relâché : l'autre mémoire revient");
    }

    #[test]
    fn fade_restarts_from_reached_state() {
        let mut e = with_mems(vec![mem(1, 7, 1, MemBehavior::Toggle, 1000, &[("f2", None, Some(100))])]);
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap();
        e.tick(0);
        let half = e.tick(500).frame.get(1, 4);
        assert!((120..=135).contains(&half), "mi-fondu ≈ 50 % : {half}");
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap(); // éteindre en plein fondu
        let back = e.tick(250).frame.get(1, 4);
        assert!((58..=70).contains(&back), "repart de l'état atteint (≈25 %) : {back}");
        e.tick(300);
        assert!(e.active.is_empty(), "une mémoire éteinte disparaît une fois à 0");
    }

    #[test]
    fn memory_column_fader_and_mute_scale_its_memories() {
        let mut e = with_mems(vec![mem(1, 7, 1, MemBehavior::Toggle, 0, &[("f2", None, Some(100))])]);
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap();
        assert_eq!(ch(&mut e, 4), 255);
        e.apply(Command::Fader { col: 7, value: 50 }).unwrap();
        assert_eq!(ch(&mut e, 4), 128);
        e.apply(Command::Mute { col: 7, on: true }).unwrap();
        assert_eq!(ch(&mut e, 4), 0);
    }

    #[test]
    fn empty_slot_does_nothing_and_clear_turns_memories_off() {
        let mut e = with_mems(vec![mem(1, 7, 1, MemBehavior::Toggle, 0, &[("f1", Some(BLUE), Some(100))])]);
        e.apply(Command::PadPress { col: 7, row: 5 }).unwrap();
        assert!(dark(&e.tick(25)));
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap();
        assert!(!dark(&e.tick(25)));
        e.apply(Command::Clear).unwrap();
        assert!(dark(&e.tick(25)));
    }

    #[test]
    fn page_change_keeps_memories_and_deleting_one_turns_it_off() {
        let mut e = with_mems(vec![mem(1, 7, 1, MemBehavior::Toggle, 0, &[("f1", Some(BLUE), Some(100))])]);
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap();
        let before = e.tick(25).frame;
        e.apply(Command::PageSet { page: 5 }).unwrap();
        assert_eq!(e.tick(25).frame, before);
        e.apply(Command::SetMemories { memories: vec![] }).unwrap();
        assert!(dark(&e.tick(25)));
    }

    #[test]
    fn memories_on_same_pad_are_rejected() {
        let a = mem(1, 7, 1, MemBehavior::Toggle, 0, &[]);
        let b = Memory { id: "autre".into(), ..a.clone() };
        assert!(Command::SetMemories { memories: vec![a.clone(), b] }.check().is_err());
        let bad = Memory { page: 21, ..a };
        assert!(Command::SetMemories { memories: vec![bad] }.check().is_err());
    }
}
