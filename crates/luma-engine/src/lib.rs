//! Moteur de Luma : file de commandes, état de la surface, fusion des sources, trame DMX.
//! Déterministe : même patch + même suite de commandes ⇒ mêmes trames. Aucune dépendance UI.
//!
//! Couverture des règles d'architecture.md § 5 :
//! couches 1 (défauts, pan/tilt au centre), 4 (pads/faders de groupe : couleur LTP, intensité HTP ; position XY des lyres),
//! 5 (mémoires partielles : interrupteur, flash, flash solo, fondus, fader de colonne), 6 (effets E1–E8),
//! 8 (mute, master, noir). Couches 2, 3, 7 (timeline, IA, flash global) : lots suivants.

pub mod runtime;

use luma_model::{Attr, DmxFrame, Effect, FxAttr, MemBehavior, Memory, PanTilt, Patch, Position, Rgb, Shape, Target};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const PAGES: u8 = 20;
pub const COLUMNS: u8 = 8;
pub const ROWS: u8 = 8;
pub const FX_SLOTS: u8 = 8;
/// Groupes affichés sur la page 1 (A à F). G et H servent de cibles (effets, lyres) sans prendre
/// les colonnes 7 et 8, qui restent aux mémoires tant que la disposition n'est pas éditable.
pub const SURFACE_GROUPS: usize = 6;
pub const BPM_DEFAULT: f32 = 120.0;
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
    /// Effets du show et leur affectation aux boutons E1–E8 (8 entrées, id d'effet ou vide).
    SetEffects { effects: Vec<Effect>, slots: Vec<Option<String>> },
    EffectToggle { slot: u8 },
    EffectStopAll,
    /// Vitesse globale 0..=100 (50 = tempo, 0 = ÷4, 100 = ×4).
    EffectSpeed { value: u8 },
    /// Effets superposés (sinon exclusifs : lancer un effet arrête les autres).
    EffectStack { on: bool },
    Tap,
    SetPositions { positions: Vec<Position> },
    /// Position du pad XY pour ces projecteurs (0..=1, 0,5 = centre).
    /// `sym` : la seconde moitié de la liste reçoit le pan en miroir (symétrie jardin/cour).
    PositionXy {
        fixtures: Vec<String>,
        pan: f32,
        tilt: f32,
        #[serde(default)]
        sym: bool,
    },
    /// FLASH tenu : mémoires actives à 100 %.
    Flash { down: bool },
    /// FLASH KILL tenu : le prochain pad de groupe isole ce groupe (les autres projecteurs à 0).
    FlashKill { down: bool },
    PositionRecall { id: String },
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
            Command::SetEffects { effects, slots } => {
                let mut ids = HashSet::new();
                for e in effects {
                    e.check().map_err(CommandError)?;
                    if !ids.insert(e.id.as_str()) {
                        return err("deux effets ont le même identifiant");
                    }
                }
                if slots.len() != FX_SLOTS as usize {
                    return err("il faut exactement 8 boutons d'effet");
                }
                if slots.iter().flatten().any(|s| !ids.contains(s.as_str())) {
                    return err("un bouton d'effet vise un effet inconnu");
                }
                Ok(())
            }
            Command::EffectToggle { slot } => {
                if (1..=FX_SLOTS).contains(slot) { Ok(()) } else { err("bouton d'effet hors de E1 à E8") }
            }
            Command::EffectSpeed { value } => {
                if *value <= 100 { Ok(()) } else { err("vitesse hors de 0 à 100") }
            }
            Command::SetPositions { positions } => {
                if positions.iter().flat_map(|p| p.values.values()).all(PanTilt::is_valid) { Ok(()) } else { err("position hors de 0 à 1") }
            }
            Command::PositionXy { pan, tilt, .. } => {
                if (PanTilt { pan: *pan, tilt: *tilt }).is_valid() { Ok(()) } else { err("position hors de 0 à 1") }
            }
            Command::Blackout { .. }
            | Command::Flash { .. }
            | Command::FlashKill { .. }
            | Command::Clear
            | Command::EffectStopAll
            | Command::EffectStack { .. }
            | Command::Tap
            | Command::PositionRecall { .. } => Ok(()),
        }
    }
}

/// Valeur 0..=1 d'une forme à la phase `p` (0..1). Chenillard et aléatoire sont traités à part.
fn wave(shape: Shape, p: f64) -> f32 {
    use std::f64::consts::TAU;
    (match shape {
        Shape::Flash => {
            if p < 0.5 { 1.0 } else { 0.0 }
        }
        Shape::Triangle => 1.0 - (2.0 * p - 1.0).abs(),
        Shape::RampUp => p,
        Shape::RampDown => 1.0 - p,
        Shape::Fixed => 1.0,
        // Sinus, et figures pan/tilt appliquées à l'intensité ou à la couleur.
        _ => 0.5 - 0.5 * (TAU * p).cos(),
    }) as f32
}

/// Valeur pseudo-aléatoire déterministe dans 0..1 pour (cycle, projecteur).
fn noise(cycle: i64, i: usize) -> f32 {
    let mut z = (cycle as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k.clamp(0.0, 1.0)).round() as u8;
    Rgb::new(l(a.r, b.r), l(a.g, b.g), l(a.b, b.b))
}

/// Rôle d'une colonne de la surface.
/// shortcut: disposition fixe — page 1 : les 6 premiers groupes (ordre du patch), colonnes restantes = mémoires ;
/// pages 2 à 20 : 8 colonnes de mémoires. La disposition éditable (S23) viendra plus tard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnRole {
    Group(usize),
    Memory,
}

pub fn column_role(patch: &Patch, page: u8, col: u8) -> ColumnRole {
    let n = patch.groups.len().min(SURFACE_GROUPS);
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
    /// Position logique 0..=1 après effets (avant inversions et limites du patch).
    pub pan: f32,
    pub tilt: f32,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FxSlotView {
    pub effect_id: Option<String>,
    pub name: Option<String>,
    pub active: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct FxView {
    pub slots: Vec<FxSlotView>,
    pub speed: u8,
    pub bpm: f32,
    pub stack: bool,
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
    pub fx: FxView,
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
    flash: bool,
    kill: bool,
    kill_group: Option<String>,
    seq: u64,
    effects: HashMap<String, Effect>,
    fx_slots: Vec<Option<String>>,
    /// Boutons d'effet allumés, dans l'ordre d'activation.
    fx_on: Vec<u8>,
    fx_stack: bool,
    fx_speed: u8,
    bpm: f32,
    /// Temps musical écoulé (en battements), avancé par tick : la phase des effets ne saute pas quand la vitesse change.
    beats: f64,
    /// Horloge du moteur (somme des dt) : base déterministe du TAP.
    clock_ms: u64,
    taps: Vec<u64>,
    positions: HashMap<String, Position>,
    /// Position XY posée par projecteur (LTP) ; absent = centre.
    pos: HashMap<String, PanTilt>,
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
            flash: false,
            kill: false,
            kill_group: None,
            seq: 0,
            effects: HashMap::new(),
            fx_slots: vec![None; FX_SLOTS as usize],
            fx_on: Vec::new(),
            fx_stack: false,
            fx_speed: 50,
            bpm: BPM_DEFAULT,
            beats: 0.0,
            clock_ms: 0,
            taps: Vec::new(),
            positions: HashMap::new(),
            pos: HashMap::new(),
        }
    }

    fn toggle_effect(&mut self, slot: u8) {
        if let Some(i) = self.fx_on.iter().position(|&s| s == slot) {
            self.fx_on.remove(i);
        } else if self.fx_slots[(slot - 1) as usize].is_some() {
            if !self.fx_stack {
                self.fx_on.clear(); // exclusifs par défaut
            }
            self.fx_on.push(slot);
        }
    }

    /// shortcut: le TAP est daté au tick (pas de 25 ms) ; la moyenne sur 4 intervalles garde l'erreur
    /// sous ~2 % à 120 BPM. Passer un horodatage dans la commande si un écart se fait sentir.
    fn tap(&mut self) {
        let now = self.clock_ms;
        if self.taps.last().is_some_and(|&t| now.saturating_sub(t) > 2000) {
            self.taps.clear(); // pause de plus de 2 s : nouvelle mesure
        }
        self.taps.push(now);
        if self.taps.len() > 5 {
            self.taps.remove(0);
        }
        if let (Some(&a), Some(&b)) = (self.taps.first(), self.taps.last()) {
            let n = self.taps.len() as u64 - 1;
            if n > 0 && b > a {
                self.bpm = (60_000.0 * n as f32 / (b - a) as f32).clamp(40.0, 240.0);
            }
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
                self.pos.retain(|id, _| patch.fixtures.iter().any(|f| &f.id == id));
                self.patch = patch;
            }
            Command::SetEffects { effects, slots } => {
                self.effects = effects.into_iter().map(|e| (e.id.clone(), e)).collect();
                self.fx_slots = slots;
                let slots = &self.fx_slots;
                self.fx_on.retain(|&s| slots[(s - 1) as usize].is_some());
            }
            Command::EffectToggle { slot } => self.toggle_effect(slot),
            Command::EffectStopAll => self.fx_on.clear(),
            Command::EffectSpeed { value } => self.fx_speed = value,
            Command::EffectStack { on } => {
                self.fx_stack = on;
                if !on && self.fx_on.len() > 1 {
                    self.fx_on.drain(..self.fx_on.len() - 1); // repasser en exclusif garde le dernier lancé
                }
            }
            Command::Tap => self.tap(),
            Command::SetPositions { positions } => self.positions = positions.into_iter().map(|p| (p.id.clone(), p)).collect(),
            Command::PositionXy { fixtures, pan, tilt, sym } => {
                let half = fixtures.len().div_ceil(2);
                for (i, id) in fixtures.into_iter().enumerate() {
                    if self.patch.fixtures.iter().any(|f| f.id == id) {
                        let pan = if sym && i >= half { 1.0 - pan } else { pan };
                        self.pos.insert(id, PanTilt { pan, tilt });
                    }
                }
            }
            Command::Flash { down } => self.flash = down,
            Command::FlashKill { down } => {
                self.kill = down;
                if !down {
                    self.kill_group = None;
                }
            }
            Command::PositionRecall { id } => {
                if let Some(p) = self.positions.get(&id) {
                    self.pos.extend(p.values.iter().map(|(k, v)| (k.clone(), *v)));
                }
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
                        if self.kill {
                            self.kill_group = Some(id); // FLASH KILL tenu : le pad isole le groupe, sans changer sa couleur
                            return Ok(());
                        }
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
                self.fx_on.clear();
                self.pos.clear();
                self.kill_group = None;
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
        self.clock_ms += dt_ms as u64;
        let mult = 2f64.powf((self.fx_speed as f64 - 50.0) / 25.0);
        self.beats += dt_ms as f64 / 60_000.0 * self.bpm as f64 * mult;

        // Couche 6 : pour chaque couche d'effet active, rang et nombre de projecteurs ciblés.
        let order: Vec<&str> = self.patch.fixtures.iter().map(|f| f.id.as_str()).collect();
        type Ranks<'a> = HashMap<&'a str, (usize, usize)>;
        let layers: Vec<(&luma_model::EffectLayer, Ranks)> = self
            .fx_on
            .iter()
            .filter_map(|&s| self.fx_slots[(s - 1) as usize].as_ref().and_then(|id| self.effects.get(id)))
            .flat_map(|e| e.layers.iter())
            .map(|l| {
                let ids: Vec<&str> = match &l.target {
                    Target::All => order.clone(),
                    Target::Even => order.iter().skip(1).step_by(2).copied().collect(),
                    Target::Odd => order.iter().step_by(2).copied().collect(),
                    Target::Group { id } => {
                        self.patch.groups.iter().find(|g| &g.id == id).map(|g| g.members.iter().map(String::as_str).collect()).unwrap_or_default()
                    }
                };
                let n = ids.len();
                (l, ids.into_iter().enumerate().map(|(i, id)| (id, (i, n))).collect())
            })
            .collect();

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
                // Couche 7 : FLASH tenu = mémoires actives à 100 % (fader et mute de colonne ignorés).
                let k = if self.flash && a.target > 0.0 { 1.0 } else { a.weight * self.mem_level(a.slot.0, a.slot.1) };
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
            // Couche 4 : position XY posée (LTP), centre par défaut.
            let PanTilt { mut pan, mut tilt } = self.pos.get(&fx.id).copied().unwrap_or(PanTilt::CENTER);
            // Couche 6 : effets. Intensité multipliée, couleur et position remplacées ou décalées.
            for (l, targets) in &layers {
                let Some(&(i, n)) = targets.get(fx.id.as_str()) else { continue };
                // Grouper : des paquets de `group` projecteurs partagent rang et phase.
                let g = l.group.max(1) as usize;
                let (i, n) = (i / g, n.div_ceil(g));
                let dir = if l.reverse { -1.0 } else { 1.0 };
                let t = self.beats * l.rate as f64 + l.start as f64 / 100.0;
                let p = (t - dir * l.spread as f64 / 100.0 * i as f64 / n as f64).rem_euclid(1.0);
                let w = match l.shape {
                    Shape::Chase => {
                        let k = ((t.rem_euclid(1.0) * n as f64) as usize).min(n - 1);
                        let k = if l.reverse { n - 1 - k } else { k };
                        if k == i { 1.0 } else { 0.0 }
                    }
                    Shape::Random => noise(t.floor() as i64, i),
                    s => wave(s, p),
                };
                let amp = l.amp as f32 / 100.0;
                match l.attr {
                    FxAttr::Dimmer => {
                        let v = (l.min as f32 + (l.max - l.min) as f32 * w) / 100.0;
                        level *= 1.0 - amp * (1.0 - v);
                    }
                    FxAttr::Color => color = mix(color, mix(l.color1, l.color2, w), amp),
                    FxAttr::Position => {
                        let a = std::f64::consts::TAU * p;
                        let (dx, dy) = match l.shape {
                            Shape::Circle => (a.sin(), a.cos()),
                            Shape::Eight => (a.sin(), (2.0 * a).sin()),
                            Shape::TiltSwing => (0.0, a.sin()),
                            Shape::PanSwing => (a.sin(), 0.0),
                            // Le tilt remonte aux deux bouts de la course, comme un pendule.
                            Shape::Pendulum => (a.sin(), a.sin().powi(2) - 0.5),
                            Shape::Square => {
                                // Quatre côtés parcourus à vitesse constante, départ en haut à gauche.
                                let s = (p * 4.0).fract() * 2.0 - 1.0;
                                match (p * 4.0) as u8 {
                                    0 => (s, 1.0),
                                    1 => (1.0, -s),
                                    2 => (-s, -1.0),
                                    _ => (-1.0, s),
                                }
                            }
                            _ => (2.0 * w as f64 - 1.0, 0.0),
                        };
                        pan = (pan + amp * 0.5 * dx as f32).clamp(0.0, 1.0);
                        tilt = (tilt + amp * 0.5 * dy as f32).clamp(0.0, 1.0);
                    }
                }
            }
            // Couche 7 : FLASH KILL + pad de groupe = seul ce groupe garde son intensité.
            if let Some(g) = &self.kill_group
                && !self.patch.groups.iter().any(|x| &x.id == g && x.members.contains(&fx.id))
            {
                level = 0.0;
            }
            // Couche 8 : master et noir.
            let intensity = level * global;
            views.push(FixtureView { id: fx.id.clone(), color, intensity, pan, tilt });

            let Some(mode) = self.patch.profile(&fx.profile_id).and_then(|p| p.mode(&fx.mode_name)) else { continue };
            let has_dimmer = mode.channels.iter().any(|c| c.attr == Attr::Dimmer);
            let lit = if has_dimmer { color } else { color.scaled(intensity) };
            let has_white = mode.channels.iter().any(|c| c.attr == Attr::White);
            // RGB → RGBW : la part commune des trois primaires passe sur le blanc.
            let w = if has_white { lit.r.min(lit.g).min(lit.b) } else { 0 };
            // Puis → RGBA : l'ambre (≈ rouge plein + vert à moitié) prend ce qu'il peut du reste.
            // shortcut: proportion ambre fixe (2 R : 1 V) ; calibrer par profil si un ambre réel s'en écarte.
            let (mut r, mut g, b) = (lit.r - w, lit.g - w, lit.b - w);
            let a = if mode.channels.iter().any(|c| c.attr == Attr::Amber) { r.min(g.saturating_mul(2)) } else { 0 };
            r -= a;
            g -= a / 2;
            // Position machine (swap, inversions, limites) sur 16 bits : canal grossier + canal fin.
            let (mp, mt) = fx.settings.map(pan, tilt);
            let p16 = (mp * 65535.0).round() as u16;
            let t16 = (mt * 65535.0).round() as u16;
            let uni = &mut frame.0[(fx.universe - 1) as usize];
            for (i, ch) in mode.channels.iter().enumerate() {
                let v = match ch.attr {
                    Attr::Dimmer => (intensity * 255.0).round() as u8,
                    Attr::Red => r,
                    Attr::Green => g,
                    Attr::Blue => b,
                    Attr::White => w,
                    Attr::Amber => a,
                    Attr::Pan => (p16 >> 8) as u8,
                    Attr::PanFine => p16 as u8,
                    Attr::Tilt => (t16 >> 8) as u8,
                    Attr::TiltFine => t16 as u8,
                    // Roue : le créneau le plus proche de la couleur demandée.
                    Attr::ColorWheel => ch
                        .slots
                        .iter()
                        .min_by_key(|s| {
                            let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
                            d(s.color.r, color.r) + d(s.color.g, color.g) + d(s.color.b, color.b)
                        })
                        .map_or(ch.default, |s| s.value),
                    _ => ch.default,
                };
                // Plage utile (ex. dimmer qui ne s'allume qu'à partir de 10) : seulement intensité et couleur.
                let v = match (ch.range, ch.attr) {
                    (Some([lo, hi]), Attr::Dimmer | Attr::Red | Attr::Green | Attr::Blue | Attr::White | Attr::Amber | Attr::Uv) => {
                        (lo as f32 + v as f32 * (hi as f32 - lo as f32) / 255.0).round() as u8
                    }
                    _ => v,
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
        let fx = FxView {
            slots: (1..=FX_SLOTS)
                .map(|s| {
                    let id = self.fx_slots[(s - 1) as usize].clone();
                    FxSlotView { name: id.as_ref().and_then(|i| self.effects.get(i)).map(|e| e.name.clone()), effect_id: id, active: self.fx_on.contains(&s) }
                })
                .collect(),
            speed: self.fx_speed,
            bpm: self.bpm,
            stack: self.fx_stack,
        };
        SurfaceView { page: self.page, columns, master: self.master, blackout: self.blackout, fx }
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
            settings: Default::default(),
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
            pad_color: None,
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

    // ---------- Effets (couche 6) et lyres ----------

    use luma_model::{EffectLayer, FixtureSettings, Group, WheelSlot};

    fn layer(attr: FxAttr, shape: Shape) -> EffectLayer {
        EffectLayer {
            attr,
            shape,
            target: Target::All,
            rate: 1.0,
            amp: 100,
            spread: 0,
            reverse: false,
            group: 0,
            start: 0,
            min: 0,
            max: 100,
            color1: Rgb::new(255, 0, 0),
            color2: Rgb::new(0, 0, 255),
        }
    }

    /// E1 = l'effet donné, E2 = un second effet d'intensité fixe à 50 %.
    fn with_fx(e: &mut Engine, layers: Vec<EffectLayer>) {
        let a = Effect { id: "a".into(), name: "A".into(), layers, factory: false };
        let b = Effect { id: "b".into(), name: "B".into(), layers: vec![EffectLayer { min: 50, max: 50, ..layer(FxAttr::Dimmer, Shape::Fixed) }], factory: false };
        let mut slots = vec![None; 8];
        slots[0] = Some("a".into());
        slots[1] = Some("b".into());
        e.apply(Command::SetEffects { effects: vec![a, b], slots }).unwrap();
    }

    /// Face (f1 @1, f2 @4) à 100 % en blanc, E1 lancé à 120 BPM (1 temps = 500 ms).
    fn lit_with_fx(layers: Vec<EffectLayer>) -> Engine {
        let mut e = engine();
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap();
        with_fx(&mut e, layers);
        e.apply(Command::EffectToggle { slot: 1 }).unwrap();
        e
    }

    #[test]
    fn dimmer_effect_follows_its_shape_over_time() {
        let mut e = lit_with_fx(vec![layer(FxAttr::Dimmer, Shape::Sine)]);
        assert_eq!(e.tick(0).frame.get(1, 4), 0, "sinus au départ du cycle = minimum");
        assert_eq!(e.tick(250).frame.get(1, 4), 255, "mi-cycle = maximum");
        assert_eq!(e.tick(250).frame.get(1, 4), 0, "fin du cycle");
        e.apply(Command::EffectToggle { slot: 1 }).unwrap();
        assert_eq!(e.tick(100).frame.get(1, 4), 255, "effet arrêté : retour à l'état du dessous");
    }

    #[test]
    fn dim_effect_needs_color() {
        let mut e = engine(); // aucun groupe monté
        with_fx(&mut e, vec![layer(FxAttr::Dimmer, Shape::Fixed)]);
        e.apply(Command::EffectToggle { slot: 1 }).unwrap();
        assert!(dark(&e.tick(25)), "un effet d'intensité multiplie : rien sous lui, rien de visible");
    }

    #[test]
    fn spread_offsets_phase_across_fixtures() {
        let mut e = lit_with_fx(vec![EffectLayer { spread: 50, target: Target::Group { id: "grp-A".into() }, ..layer(FxAttr::Dimmer, Shape::Flash) }]);
        let o = e.tick(0);
        // f1 (rang 0) en phase 0 → allumé ; f2 (rang 1 sur 2) décalé d'un quart de cycle en arrière → phase 0,75 → éteint.
        assert_eq!((o.frame.get(1, 1), o.frame.get(1, 4)), (255, 0));
    }

    #[test]
    fn chase_lights_one_fixture_at_a_time_in_order() {
        let mut e = lit_with_fx(vec![EffectLayer { target: Target::Group { id: "grp-A".into() }, ..layer(FxAttr::Dimmer, Shape::Chase) }]);
        let o = e.tick(0);
        assert_eq!((o.frame.get(1, 1), o.frame.get(1, 4)), (255, 0));
        let o = e.tick(250);
        assert_eq!((o.frame.get(1, 1), o.frame.get(1, 4)), (0, 255));
    }

    #[test]
    fn targets_even_and_odd_follow_patch_order() {
        let mut e = engine();
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap(); // f1, f2
        e.apply(Command::Fader { col: 3, value: 100 }).unwrap(); // f3
        with_fx(&mut e, vec![EffectLayer { target: Target::Even, min: 0, max: 0, ..layer(FxAttr::Dimmer, Shape::Fixed) }]);
        e.apply(Command::EffectToggle { slot: 1 }).unwrap();
        let o = e.tick(25);
        assert!(o.fixtures[0].intensity == 1.0 && o.fixtures[1].intensity == 0.0 && o.fixtures[2].intensity == 1.0, "seul le 2e est visé");
    }

    #[test]
    fn effects_are_exclusive_unless_stacked() {
        let mut e = lit_with_fx(vec![layer(FxAttr::Dimmer, Shape::Fixed)]);
        e.apply(Command::EffectToggle { slot: 2 }).unwrap();
        let s = e.surface().fx;
        assert!(!s.slots[0].active && s.slots[1].active, "lancer E2 arrête E1");
        assert_eq!(e.tick(25).frame.get(1, 4), 128);
        e.apply(Command::EffectStack { on: true }).unwrap();
        e.apply(Command::EffectToggle { slot: 1 }).unwrap();
        assert!(e.surface().fx.slots.iter().take(2).all(|s| s.active), "superposés");
        e.apply(Command::EffectStopAll).unwrap();
        assert!(e.surface().fx.slots.iter().all(|s| !s.active));
        e.apply(Command::EffectToggle { slot: 5 }).unwrap(); // bouton vide : rien
        assert!(e.surface().fx.slots.iter().all(|s| !s.active));
    }

    #[test]
    fn global_speed_scales_effect_time() {
        let mut e = lit_with_fx(vec![layer(FxAttr::Dimmer, Shape::Sine)]);
        e.apply(Command::EffectSpeed { value: 75 }).unwrap(); // ×2 : un cycle en 250 ms
        e.tick(0);
        assert_eq!(e.tick(125).frame.get(1, 4), 255);
    }

    #[test]
    fn tap_tempo_averages_intervals() {
        let mut e = engine();
        for _ in 0..4 {
            e.apply(Command::Tap).unwrap();
            e.tick(400);
        }
        assert!((e.surface().fx.bpm - 150.0).abs() < 0.01, "{}", e.surface().fx.bpm);
        e.tick(3000); // longue pause : la mesure suivante repart de zéro
        e.apply(Command::Tap).unwrap();
        e.tick(500);
        e.apply(Command::Tap).unwrap();
        assert!((e.surface().fx.bpm - 120.0).abs() < 0.01);
    }

    #[test]
    fn color_effect_replaces_color_at_full_amp() {
        let mut e = lit_with_fx(vec![layer(FxAttr::Color, Shape::Flash)]);
        let o = e.tick(0);
        assert_eq!((o.frame.get(1, 1), o.frame.get(1, 3)), (0, 255), "phase 0 de Flash : couleur 2");
        let o = e.tick(250);
        assert_eq!((o.frame.get(1, 1), o.frame.get(1, 3)), (255, 0), "puis couleur 1");
    }

    /// Une lyre 16 bits (10 canaux) @20, groupe G.
    fn mover_engine(settings: FixtureSettings) -> Engine {
        let mut p = sample_patch();
        let mode = p.profiles.iter().find(|x| x.id == "generic-mover").unwrap().modes[1].name.clone();
        p.fixtures.push(Fixture { mode_name: mode, footprint: 10, settings, ..fixture("m1", "generic-mover", 10, 20) });
        p.groups.push(Group { id: "grp-G".into(), code: "G".into(), name: "Lyres".into(), sort_order: 6, max_level: 100, members: vec!["m1".into()] });
        let mut e = Engine::new();
        e.apply(Command::SetPatch { patch: p }).unwrap();
        e
    }

    #[test]
    fn mover_defaults_to_center_with_open_shutter() {
        let mut e = mover_engine(FixtureSettings::default());
        let o = e.tick(25);
        assert_eq!([o.frame.get(1, 20), o.frame.get(1, 21), o.frame.get(1, 22)], [128, 0, 128], "pan/tilt au centre");
        assert_eq!(o.frame.get(1, 29), 255, "obturateur ouvert");
    }

    #[test]
    fn position_xy_is_16_bit_and_respects_invert_and_limits() {
        let mut e = mover_engine(FixtureSettings { invert_tilt: true, pan_min: 0, pan_max: 50, ..Default::default() });
        e.apply(Command::PositionXy { fixtures: vec!["m1".into()], pan: 1.0, tilt: 0.25, sym: false }).unwrap();
        let o = e.tick(25);
        let pan = (o.frame.get(1, 20) as u16) << 8 | o.frame.get(1, 21) as u16;
        let tilt = (o.frame.get(1, 22) as u16) << 8 | o.frame.get(1, 23) as u16;
        assert_eq!(pan, 32768, "pan plein = limite haute (50 %)");
        assert_eq!(tilt, 49151, "tilt 25 % inversé = 75 %");
        assert!(e.apply(Command::PositionXy { fixtures: vec![], pan: 1.5, tilt: 0.0, sym: false }).is_err());
    }

    #[test]
    fn positions_recall_and_clear_recenters() {
        let mut e = mover_engine(FixtureSettings::default());
        let pos = Position { id: "p1".into(), name: "Public".into(), values: [("m1".to_string(), PanTilt { pan: 0.0, tilt: 1.0 })].into_iter().collect() };
        e.apply(Command::SetPositions { positions: vec![pos] }).unwrap();
        e.apply(Command::PositionRecall { id: "p1".into() }).unwrap();
        let o = e.tick(25);
        assert_eq!((o.frame.get(1, 20), o.frame.get(1, 22)), (0, 255));
        e.apply(Command::Clear).unwrap();
        assert_eq!(e.tick(25).frame.get(1, 20), 128);
    }

    #[test]
    fn circle_effect_moves_mover_around_its_position() {
        let mut e = mover_engine(FixtureSettings::default());
        with_fx(&mut e, vec![EffectLayer { target: Target::Group { id: "grp-G".into() }, amp: 50, ..layer(FxAttr::Position, Shape::Circle) }]);
        e.apply(Command::EffectToggle { slot: 1 }).unwrap();
        let v = e.tick(0).fixtures.into_iter().find(|f| f.id == "m1").unwrap();
        assert!((v.pan - 0.5).abs() < 1e-4 && (v.tilt - 0.75).abs() < 1e-4, "départ en haut du cercle : {v:?}");
        let v = e.tick(125).fixtures.into_iter().find(|f| f.id == "m1").unwrap();
        assert!((v.pan - 0.75).abs() < 1e-4 && (v.tilt - 0.5).abs() < 1e-4, "un quart de tour : {v:?}");
    }

    #[test]
    fn color_wheel_picks_nearest_slot() {
        let mut p = sample_patch();
        let slot = |value, color, name: &str| WheelSlot { value, color, name: name.into() };
        p.profiles.push(luma_model::Profile {
            id: "wheel".into(),
            manufacturer: "Test".into(),
            model: "Roue".into(),
            kind: "spot".into(),
            source: "user".into(),
            source_license: None,
            modes: vec![luma_model::Mode {
                name: "2".into(),
                channels: vec![
                    luma_model::ChannelDef { attr: Attr::Dimmer, name: "D".into(), default: 0, slots: vec![], range: None },
                    luma_model::ChannelDef {
                        attr: Attr::ColorWheel,
                        name: "Roue".into(),
                        default: 0,
                        range: None,
                        slots: vec![slot(0, Rgb::WHITE, "Blanc"), slot(20, Rgb::new(255, 0, 0), "Rouge"), slot(40, Rgb::new(0, 0, 255), "Bleu")],
                    },
                ],
            }],
        });
        p.fixtures.push(Fixture { mode_name: "2".into(), ..fixture("w", "generic-dimmer", 2, 30) });
        p.fixtures.last_mut().unwrap().profile_id = "wheel".into();
        p.groups[0].members.push("w".into());
        let mut e = Engine::new();
        e.apply(Command::SetPatch { patch: p }).unwrap();
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap();
        e.apply(Command::PadPress { col: 1, row: 7 }).unwrap(); // violet (160,0,255) → bleu le plus proche
        assert_eq!(e.tick(25).frame.get(1, 31), 40);
    }

    /// Un PAR « D A R G B » (5 canaux, dimmer à plage utile 10..=200) @40 dans la Face.
    fn rgba_engine() -> Engine {
        use luma_model::{ChannelDef, Mode, Profile};
        let c = |attr, range| ChannelDef { attr, name: "x".into(), default: 0, slots: vec![], range };
        let mut p = sample_patch();
        p.profiles.push(Profile {
            id: "rgba".into(),
            manufacturer: "Test".into(),
            model: "RGBA".into(),
            kind: "par".into(),
            source: "user".into(),
            source_license: None,
            modes: vec![Mode {
                name: "5".into(),
                channels: vec![c(Attr::Dimmer, Some([10, 200])), c(Attr::Amber, None), c(Attr::Red, None), c(Attr::Green, None), c(Attr::Blue, None)],
            }],
        });
        p.fixtures.push(Fixture { profile_id: "rgba".into(), mode_name: "5".into(), ..fixture("a1", "generic-rgb", 5, 40) });
        p.groups[0].members.push("a1".into());
        let mut e = Engine::new();
        e.apply(Command::SetPatch { patch: p }).unwrap();
        e
    }

    #[test]
    fn rgba_takes_amber_out_of_red_and_green() {
        let mut e = rgba_engine();
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap();
        e.apply(Command::PadPress { col: 1, row: 3 }).unwrap(); // orange (255, 96, 0)
        let o = e.tick(25);
        // ambre = min(255, 2 × 96) = 192 ; reste R 63, V 0.
        assert_eq!([o.frame.get(1, 41), o.frame.get(1, 42), o.frame.get(1, 43), o.frame.get(1, 44)], [192, 63, 0, 0]);
    }

    #[test]
    fn useful_range_rescales_intensity_channels_only() {
        let mut e = rgba_engine();
        assert_eq!(e.tick(25).frame.get(1, 40), 10, "dimmer à 0 = bas de la plage utile");
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap();
        assert_eq!(e.tick(25).frame.get(1, 40), 200, "dimmer plein = haut de la plage");
        e.apply(Command::Fader { col: 1, value: 50 }).unwrap();
        assert_eq!(e.tick(25).frame.get(1, 40), 105);
    }

    #[test]
    fn flash_all_memories_full() {
        let mut e = with_mems(vec![mem(1, 7, 1, MemBehavior::Toggle, 0, &[("f2", None, Some(100))])]);
        e.apply(Command::PadPress { col: 7, row: 1 }).unwrap();
        e.apply(Command::Fader { col: 7, value: 20 }).unwrap();
        assert_eq!(ch(&mut e, 4), 51);
        e.apply(Command::Flash { down: true }).unwrap();
        assert_eq!(ch(&mut e, 4), 255, "FLASH tenu : mémoire active à 100 %");
        e.apply(Command::Flash { down: false }).unwrap();
        assert_eq!(ch(&mut e, 4), 51);
    }

    #[test]
    fn flash_kill_isolates_group() {
        let mut e = engine();
        e.apply(Command::Fader { col: 1, value: 100 }).unwrap(); // Face : f1, f2
        e.apply(Command::Fader { col: 3, value: 100 }).unwrap(); // Contre : f3
        e.apply(Command::FlashKill { down: true }).unwrap();
        assert_eq!(ch(&mut e, 11), 255, "FLASH KILL seul ne coupe rien");
        e.apply(Command::PadPress { col: 3, row: 2 }).unwrap();
        let o = e.tick(25);
        assert_eq!((o.frame.get(1, 4), o.frame.get(1, 11)), (0, 255), "seul le Contre reste allumé");
        assert!(!e.surface().columns[2].pads[1].active, "le pad n'a pas changé la couleur");
        e.apply(Command::FlashKill { down: false }).unwrap();
        assert_eq!(ch(&mut e, 4), 255);
    }

    #[test]
    fn group_and_start_shift_effect_phase() {
        // Grouper par 2 : f1 et f2 forment un seul paquet et clignotent ensemble malgré le décalage.
        let mut e = lit_with_fx(vec![EffectLayer { spread: 50, group: 2, target: Target::Group { id: "grp-A".into() }, ..layer(FxAttr::Dimmer, Shape::Flash) }]);
        let o = e.tick(0);
        assert_eq!((o.frame.get(1, 1), o.frame.get(1, 4)), (255, 255));
        // Départ à 50 % : le flash commence dans sa moitié éteinte.
        let mut e = lit_with_fx(vec![EffectLayer { start: 50, ..layer(FxAttr::Dimmer, Shape::Flash) }]);
        assert_eq!(e.tick(0).frame.get(1, 4), 0);
    }

    #[test]
    fn symmetry_mirrors_second_half_and_square_walks_corners() {
        let mut p = sample_patch();
        let mode = p.profiles.iter().find(|x| x.id == "generic-mover").unwrap().modes[0].name.clone();
        for (id, addr) in [("m1", 20), ("m2", 30)] {
            p.fixtures.push(Fixture { mode_name: mode.clone(), footprint: 8, ..fixture(id, "generic-mover", 8, addr) });
        }
        let mut e = Engine::new();
        e.apply(Command::SetPatch { patch: p.clone() }).unwrap();
        e.apply(Command::PositionXy { fixtures: vec!["m1".into(), "m2".into()], pan: 0.2, tilt: 0.7, sym: true }).unwrap();
        let v = e.tick(25).fixtures;
        let get = |id: &str| v.iter().find(|f| f.id == id).unwrap().clone();
        assert!((get("m1").pan - 0.2).abs() < 1e-6 && (get("m2").pan - 0.8).abs() < 1e-6 && get("m2").tilt == 0.7);

        let mut e = Engine::new(); // temps musical à zéro
        e.apply(Command::SetPatch { patch: p }).unwrap();
        with_fx(&mut e, vec![EffectLayer { target: Target::All, amp: 100, ..layer(FxAttr::Position, Shape::Square) }]);
        e.apply(Command::EffectToggle { slot: 1 }).unwrap();
        let m1 = |e: &mut Engine, dt| e.tick(dt).fixtures.into_iter().find(|f| f.id == "m1").unwrap();
        let a = m1(&mut e, 0);
        assert!((a.pan - 0.0).abs() < 1e-4 && (a.tilt - 1.0).abs() < 1e-4, "coin haut-gauche : {a:?}");
        let b = m1(&mut e, 125); // un quart de cycle (1 temps = 500 ms)
        assert!((b.pan - 1.0).abs() < 1e-4 && (b.tilt - 1.0).abs() < 1e-4, "coin haut-droit : {b:?}");
    }

    #[test]
    fn groups_g_and_h_do_not_take_memory_columns() {
        let e = mover_engine(FixtureSettings::default());
        assert_eq!(e.surface().columns[6].role, RoleView::Memory, "G n'occupe pas la colonne 7");
    }

    #[test]
    fn invalid_effects_are_refused() {
        let mut e = engine();
        let good = Effect { id: "a".into(), name: "A".into(), layers: vec![layer(FxAttr::Dimmer, Shape::Sine)], factory: false };
        assert!(e.apply(Command::SetEffects { effects: vec![good.clone()], slots: vec![None; 7] }).is_err(), "8 boutons exigés");
        let mut slots = vec![None; 8];
        slots[0] = Some("inconnu".into());
        assert!(e.apply(Command::SetEffects { effects: vec![good], slots }).is_err());
        assert!(e.apply(Command::EffectToggle { slot: 9 }).is_err());
    }

    #[test]
    fn effect_stream_is_deterministic() {
        let run = || {
            let mut e = lit_with_fx(vec![EffectLayer { spread: 30, ..layer(FxAttr::Dimmer, Shape::Random) }]);
            (0..40).map(|_| e.tick(25).frame).collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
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
