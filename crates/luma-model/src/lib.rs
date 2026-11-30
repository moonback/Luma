//! Types partagés de Luma : projecteurs, profils, groupes, patch, couleurs.
//! Aucune dépendance temps réel ni UI : utilisé par le moteur, le stockage et l'app.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

pub const UNIVERSES: u8 = 4;
pub const CHANNELS: u16 = 512;

/// Attribut logique d'un canal DMX.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Attr {
    Dimmer,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Uv,
    Strobe,
    Pan,
    PanFine,
    Tilt,
    TiltFine,
    /// Roue de couleurs indexée : la couleur demandée est remplacée par le créneau le plus proche.
    ColorWheel,
    Gobo,
    /// Obturateur : reste sur sa valeur par défaut (« ouvert » pour les profils importés).
    Shutter,
    /// Canal non interprété : reste à sa valeur par défaut.
    Special,
}

/// Créneau d'une roue de couleurs : valeur DMX à envoyer pour obtenir cette couleur.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct WheelSlot {
    pub value: u8,
    pub color: Rgb,
    pub name: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ChannelDef {
    pub attr: Attr,
    pub name: String,
    #[serde(default)]
    pub default: u8,
    /// Créneaux de roue de couleurs (vide pour les autres attributs).
    /// shortcut: rangés dans le canal (colonne `modes`) et non dans `profiles.wheels` ; à déplacer si les gobos s'y ajoutent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<WheelSlot>,
    /// Plage utile [bas, haut] des canaux d'intensité et de couleur : 0..=255 logique y est ramené.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<[u8; 2]>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Mode {
    pub name: String,
    pub channels: Vec<ChannelDef>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Profile {
    pub id: String,
    pub manufacturer: String,
    pub model: String,
    pub kind: String,
    pub modes: Vec<Mode>,
    pub source: String,
    pub source_license: Option<String>,
}

impl Profile {
    pub fn mode(&self, name: &str) -> Option<&Mode> {
        self.modes.iter().find(|m| m.name == name)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Fixture {
    pub id: String,
    pub profile_id: String,
    pub mode_name: String,
    pub name: String,
    pub patch_order: i64,
    /// 1..=4
    pub universe: u8,
    /// 1..=512
    pub address: u16,
    pub footprint: u16,
    pub pos2d_x: f32,
    pub pos2d_y: f32,
    #[serde(default)]
    pub settings: FixtureSettings,
}

/// Réglages lyre d'un projecteur (colonne `fixtures.settings`). Limites en % de la course totale.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct FixtureSettings {
    pub invert_pan: bool,
    pub invert_tilt: bool,
    /// Pan et tilt échangés (lyre montée de côté).
    pub swap: bool,
    pub pan_min: u8,
    pub pan_max: u8,
    pub tilt_min: u8,
    pub tilt_max: u8,
}

impl Default for FixtureSettings {
    fn default() -> Self {
        Self { invert_pan: false, invert_tilt: false, swap: false, pan_min: 0, pan_max: 100, tilt_min: 0, tilt_max: 100 }
    }
}

impl FixtureSettings {
    pub fn is_valid(&self) -> bool {
        self.pan_min < self.pan_max && self.pan_max <= 100 && self.tilt_min < self.tilt_max && self.tilt_max <= 100
    }

    /// Position logique (0..=1, 0,5 = centre) → position machine : swap, inversions, puis limites.
    pub fn map(&self, pan: f32, tilt: f32) -> (f32, f32) {
        let (mut p, mut t) = if self.swap { (tilt, pan) } else { (pan, tilt) };
        if self.invert_pan {
            p = 1.0 - p;
        }
        if self.invert_tilt {
            t = 1.0 - t;
        }
        let lim = |x: f32, lo: u8, hi: u8| lo as f32 / 100.0 + x.clamp(0.0, 1.0) * (hi as f32 - lo as f32) / 100.0;
        (lim(p, self.pan_min, self.pan_max), lim(t, self.tilt_min, self.tilt_max))
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Group {
    pub id: String,
    /// "A".."H" ou "fam:…"
    pub code: String,
    pub name: String,
    pub sort_order: i64,
    pub max_level: u8,
    /// Ordre = ordre dans le groupe.
    pub members: Vec<String>,
}

/// Le patch complet tel que le moteur le consomme.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Patch {
    pub profiles: Vec<Profile>,
    pub fixtures: Vec<Fixture>,
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchError {
    Universe { fixture: String, universe: u8 },
    Address { fixture: String, address: u16 },
    Overflow { fixture: String, last: u32 },
    UnknownProfile { fixture: String, profile: String },
    UnknownMode { fixture: String, mode: String },
    FootprintMismatch { fixture: String, expected: u16, got: u16 },
    UnknownMember { group: String, fixture: String },
    Settings { fixture: String },
    GroupCode { code: String },
}

impl fmt::Display for PatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Universe { fixture, universe } => write!(f, "« {fixture} » : univers {universe} hors de 1 à 4"),
            Self::Address { fixture, address } => write!(f, "« {fixture} » : adresse {address} hors de 1 à 512"),
            Self::Overflow { fixture, last } => write!(f, "« {fixture} » dépasse la fin de l'univers (dernier canal {last} > 512)"),
            Self::UnknownProfile { fixture, profile } => write!(f, "« {fixture} » : profil inconnu {profile}"),
            Self::UnknownMode { fixture, mode } => write!(f, "« {fixture} » : mode inconnu {mode}"),
            Self::FootprintMismatch { fixture, expected, got } => {
                write!(f, "« {fixture} » : le mode a {expected} canaux, le patch en déclare {got}")
            }
            Self::UnknownMember { group, fixture } => write!(f, "groupe {group} : projecteur inconnu {fixture}"),
            Self::Settings { fixture } => write!(f, "« {fixture} » : limites pan/tilt invalides (min < max ≤ 100)"),
            Self::GroupCode { code } => write!(f, "groupe {code} : code invalide ou en double (A à H)"),
        }
    }
}
impl std::error::Error for PatchError {}

impl Patch {
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    /// Vérifie les bornes DMX et la cohérence profil/mode/groupes.
    pub fn validate(&self) -> Result<(), PatchError> {
        for fx in &self.fixtures {
            let name = fx.name.clone();
            if !(1..=UNIVERSES).contains(&fx.universe) {
                return Err(PatchError::Universe { fixture: name, universe: fx.universe });
            }
            if !(1..=CHANNELS).contains(&fx.address) {
                return Err(PatchError::Address { fixture: name, address: fx.address });
            }
            let last = fx.address as u32 + fx.footprint as u32 - 1;
            if last > CHANNELS as u32 {
                return Err(PatchError::Overflow { fixture: name, last });
            }
            let p = self
                .profile(&fx.profile_id)
                .ok_or_else(|| PatchError::UnknownProfile { fixture: name.clone(), profile: fx.profile_id.clone() })?;
            let m = p
                .mode(&fx.mode_name)
                .ok_or_else(|| PatchError::UnknownMode { fixture: name.clone(), mode: fx.mode_name.clone() })?;
            if m.channels.len() as u16 != fx.footprint {
                return Err(PatchError::FootprintMismatch { fixture: name, expected: m.channels.len() as u16, got: fx.footprint });
            }
            if !fx.settings.is_valid() {
                return Err(PatchError::Settings { fixture: name });
            }
        }
        let mut codes = std::collections::HashSet::new();
        for g in &self.groups {
            let letter = g.code.len() == 1 && ("A"..="H").contains(&g.code.as_str());
            if !(letter || g.code.starts_with("fam:")) || !codes.insert(g.code.as_str()) {
                return Err(PatchError::GroupCode { code: g.code.clone() });
            }
        }
        for g in &self.groups {
            for id in &g.members {
                if !self.fixtures.iter().any(|f| &f.id == id) {
                    return Err(PatchError::UnknownMember { group: g.code.clone(), fixture: id.clone() });
                }
            }
        }
        Ok(())
    }

    /// Paires de projecteurs dont les canaux se chevauchent (alerte, pas erreur).
    /// Deux machines identiques à la même adresse ne sont pas signalées (usage voulu).
    pub fn overlaps(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (i, a) in self.fixtures.iter().enumerate() {
            for b in &self.fixtures[i + 1..] {
                let same_machine = a.address == b.address && a.profile_id == b.profile_id && a.mode_name == b.mode_name;
                if a.universe == b.universe
                    && !same_machine
                    && a.address <= b.address + b.footprint - 1
                    && b.address <= a.address + a.footprint - 1
                {
                    out.push((a.id.clone(), b.id.clone()));
                }
            }
        }
        out
    }

    /// Prochaine adresse libre après le dernier canal utilisé de l'univers.
    pub fn next_free_address(&self, universe: u8) -> u16 {
        self.fixtures
            .iter()
            .filter(|f| f.universe == universe)
            .map(|f| f.address + f.footprint)
            .max()
            .unwrap_or(1)
    }
}

/// Comportement d'un pad mémoire.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum MemBehavior {
    /// L'appui pose la mémoire ; un autre pad de la même colonne la remplace ; réappuyer l'éteint.
    #[default]
    Toggle,
    /// Active seulement tant que le pad est tenu.
    Flash,
    /// Comme Flash, en masquant les autres mémoires pendant l'appui.
    FlashSolo,
}

/// Ce qu'une mémoire impose à un projecteur. `None` = ne touche pas cet attribut (mémoire partielle).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MemValue {
    #[serde(default)]
    pub color: Option<Rgb>,
    /// 0..=100
    #[serde(default)]
    pub level: Option<u8>,
}

/// Une mémoire : un état partiel de la scène, rappelé par un pad (page, colonne, rangée).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Memory {
    pub id: String,
    pub page: u8,
    pub col: u8,
    pub row: u8,
    pub name: String,
    pub fade_ms: u32,
    pub behavior: MemBehavior,
    /// Couleur du pad choisie à la main (sinon déduite du contenu).
    #[serde(default)]
    pub pad_color: Option<Rgb>,
    /// Par projecteur (id) ; les projecteurs absents ne sont pas touchés.
    pub values: std::collections::BTreeMap<String, MemValue>,
}

impl Memory {
    /// Couleur du pad : la couleur la plus lumineuse contenue, ou blanc si la mémoire n'a pas de couleur.
    pub fn pad_color(&self) -> Rgb {
        if let Some(c) = self.pad_color {
            return c;
        }
        self.values
            .values()
            .filter_map(|v| v.color)
            .max_by_key(|c| c.r as u16 + c.g as u16 + c.b as u16)
            .unwrap_or(Rgb::WHITE)
    }
}

/// Forme d'une couche d'effet. Les quatre dernières sont des figures pan/tilt.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Sine,
    Flash,
    Triangle,
    RampUp,
    RampDown,
    /// Un par un : un seul projecteur allumé à la fois.
    Chase,
    Random,
    Fixed,
    Circle,
    Eight,
    PanSwing,
    TiltSwing,
    /// Balancier pan dont le tilt remonte aux deux extrémités.
    Pendulum,
    /// Tour d'un carré à vitesse constante.
    Square,
}

/// Ce que module une couche.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum FxAttr {
    Dimmer,
    Color,
    Position,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    All,
    /// Rang pair dans l'ordre du patch (2e, 4e…).
    Even,
    Odd,
    Group { id: String },
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct EffectLayer {
    pub attr: FxAttr,
    pub shape: Shape,
    pub target: Target,
    /// Cycles par temps : 1 = un cycle par battement du tempo.
    pub rate: f32,
    /// Amplitude 0..=100 (pour la position : 100 = demi-course).
    pub amp: u8,
    /// Décalage de phase réparti sur les projecteurs ciblés, 0..=100 % d'un cycle.
    pub spread: u8,
    #[serde(default)]
    pub reverse: bool,
    /// Grouper : les projecteurs vont par paquets de N qui partagent la même phase (0 ou 1 = aucun).
    #[serde(default)]
    pub group: u8,
    /// Départ : décalage de phase de toute la couche, 0..=100 % d'un cycle.
    #[serde(default)]
    pub start: u8,
    /// Bornes de l'intensité modulée, 0..=100.
    pub min: u8,
    pub max: u8,
    pub color1: Rgb,
    pub color2: Rgb,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Effect {
    pub id: String,
    pub name: String,
    pub layers: Vec<EffectLayer>,
    #[serde(default)]
    pub factory: bool,
}

impl Effect {
    pub fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("un effet doit avoir un nom".into());
        }
        if self.layers.is_empty() || self.layers.len() > 8 {
            return Err(format!("« {} » : de 1 à 8 couches", self.name));
        }
        for l in &self.layers {
            if !(l.rate.is_finite() && (0.0625..=16.0).contains(&l.rate)) {
                return Err(format!("« {} » : vitesse hors de 1/16 à 16 cycles par temps", self.name));
            }
            if l.amp > 100 || l.spread > 100 || l.start > 100 || l.min > l.max || l.max > 100 {
                return Err(format!("« {} » : amplitude, décalage ou min/max hors de 0 à 100", self.name));
            }
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct PanTilt {
    /// 0..=1, 0,5 = centre.
    pub pan: f32,
    pub tilt: f32,
}

impl PanTilt {
    pub const CENTER: PanTilt = PanTilt { pan: 0.5, tilt: 0.5 };
    pub fn is_valid(&self) -> bool {
        (0.0..=1.0).contains(&self.pan) && (0.0..=1.0).contains(&self.tilt)
    }
}

/// Preset de position des lyres (table `positions`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Position {
    pub id: String,
    pub name: String,
    pub values: std::collections::BTreeMap<String, PanTilt>,
}

/// Effets d'usine écrits pour Luma, rangés sur E1 à E8 dans un show neuf.
pub fn factory_effects() -> Vec<Effect> {
    let layer = |attr, shape, rate: f32, spread: u8| EffectLayer {
        attr,
        shape,
        target: Target::All,
        rate,
        amp: 100,
        spread,
        reverse: false,
        group: 0,
        start: 0,
        min: 0,
        max: 100,
        color1: Rgb::new(255, 0, 0),
        color2: Rgb::new(0, 64, 255),
    };
    let fx = |slug: &str, name: &str, layers: Vec<EffectLayer>| Effect { id: format!("fx-usine-{slug}"), name: name.into(), layers, factory: true };
    vec![
        fx("respiration", "Respiration", vec![EffectLayer { min: 20, ..layer(FxAttr::Dimmer, Shape::Sine, 0.25, 0) }]),
        fx("vague", "Vague", vec![layer(FxAttr::Dimmer, Shape::Sine, 0.5, 100)]),
        fx("chenillard", "Chenillard", vec![layer(FxAttr::Dimmer, Shape::Chase, 1.0, 0)]),
        fx("stroboscope", "Stroboscope", vec![layer(FxAttr::Dimmer, Shape::Flash, 4.0, 0)]),
        fx("scintillement", "Scintillement", vec![EffectLayer { min: 30, ..layer(FxAttr::Dimmer, Shape::Random, 2.0, 0) }]),
        fx("bicolore", "Bicolore", vec![layer(FxAttr::Color, Shape::Flash, 0.5, 50)]),
        fx("cercle", "Cercle", vec![EffectLayer { amp: 40, ..layer(FxAttr::Position, Shape::Circle, 0.25, 0) }]),
        fx("balancier", "Balancier", vec![EffectLayer { amp: 50, ..layer(FxAttr::Position, Shape::PanSwing, 0.25, 50) }]),
    ]
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Audio,
    /// Pause entre deux médias : durée fixe, ou indéfinie (attend « Lecture »).
    Pause,
}

/// Une ligne de la playlist (table `playlist_items`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct PlaylistItem {
    pub id: String,
    pub kind: MediaKind,
    pub title: String,
    /// Chemin relatif au fichier de show (« / » comme séparateur), essayé en premier.
    pub path_rel: Option<String>,
    /// Chemin absolu de secours.
    pub path_abs: Option<String>,
    /// Audio : durée mesurée au chargement ; pause : durée fixe, ou `None` = indéfinie.
    pub duration_ms: Option<u64>,
    /// 0..=100
    pub volume: u8,
    #[serde(rename = "loop")]
    pub looped: bool,
    pub fade_in_ms: u32,
    pub fade_out_ms: u32,
    /// Lumière pendant ce média : manuelle, IA (analyse du morceau) ou séquence de la timeline.
    #[serde(default)]
    pub light_mode: LightMode,
    /// Réglages IA propres au média ; `None` = réglages généraux du show.
    #[serde(default)]
    pub ai_settings: Option<AiSettings>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum LightMode {
    #[default]
    Manual,
    Ai,
    Sequence,
}

// ---------- Timeline (lot 11) ----------

/// Forme des fondus d'un bloc.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Interp {
    /// Instantané : pas de fondu.
    Step,
    #[default]
    Linear,
    /// Lissé (smoothstep) : départ et arrivée en douceur.
    Smooth,
}

impl Interp {
    /// Courbe 0..=1 → 0..=1.
    pub fn shape(self, k: f32) -> f32 {
        let k = k.clamp(0.0, 1.0);
        match self {
            Interp::Step => 1.0,
            Interp::Linear => k,
            Interp::Smooth => k * k * (3.0 - 2.0 * k),
        }
    }
}

/// Contenu d'un bloc. Couleur, bicouleur, noir, enregistré, mémoire et position vont sur les pistes
/// de groupe ou de projecteur ; effet sur la piste d'effets.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BlockKind {
    Color { color: Rgb },
    /// Passe de `color1` à `color2` sur la durée du bloc.
    Bicolor { color1: Rgb, color2: Rgb },
    Memory { memory_id: String },
    Position { position_id: String },
    Effect { effect_id: String },
    /// Force le noir (dimmer 0), même si un fader manuel est levé avant le bloc.
    Black,
    /// Jeu en direct enregistré (REC Lumière) : couleur fixe, niveau 0..=100 par point (ms depuis le début du bloc).
    Recorded { color: Rgb, keyframes: Vec<(u32, u8)> },
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Block {
    pub id: String,
    pub start_ms: u64,
    pub duration_ms: u64,
    #[serde(flatten)]
    pub kind: BlockKind,
    /// 0..=100
    pub intensity: u8,
    pub fade_in_ms: u32,
    pub fade_out_ms: u32,
    pub interpolation: Interp,
    pub locked: bool,
}

impl Block {
    pub fn end_ms(&self) -> u64 {
        self.start_ms + self.duration_ms
    }

    pub fn covers(&self, t: u64) -> bool {
        self.start_ms <= t && t < self.end_ms()
    }
}

/// Cible d'une piste.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Hash)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TrackTarget {
    Group { group_id: String },
    Fixture { fixture_id: String },
    /// Effets lancés pendant le bloc (les cibles sont celles de l'effet).
    Effect,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct SeqTrack {
    pub id: String,
    #[serde(flatten)]
    pub target: TrackTarget,
    pub blocks: Vec<Block>,
}

/// Séquence lumière d'un média (tables `sequences`, `seq_tracks`, `seq_blocks`).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Sequence {
    pub id: String,
    pub item_id: String,
    pub default_block_ms: u32,
    /// Ordre = priorité : à instant égal, la dernière piste l'emporte.
    pub tracks: Vec<SeqTrack>,
}

pub const MAX_TRACKS: usize = 64;
pub const MAX_BLOCKS: usize = 20_000;
/// Une séquence ne dépasse pas 24 h.
pub const MAX_SEQ_MS: u64 = 86_400_000;

impl Sequence {
    /// Mêmes règles que le schéma SQL, avec un message lisible.
    pub fn check(&self) -> Result<(), String> {
        if self.tracks.len() > MAX_TRACKS {
            return Err(format!("au plus {MAX_TRACKS} pistes"));
        }
        if self.default_block_ms == 0 {
            return Err("durée de bloc par défaut nulle".into());
        }
        let mut targets = std::collections::HashSet::new();
        let mut ids = std::collections::HashSet::new();
        let mut n = 0;
        for t in &self.tracks {
            if !targets.insert(&t.target) {
                return Err("deux pistes visent la même cible".into());
            }
            for b in &t.blocks {
                n += 1;
                if !ids.insert(b.id.as_str()) {
                    return Err("deux blocs ont le même identifiant".into());
                }
                if b.duration_ms == 0 || b.end_ms() > MAX_SEQ_MS {
                    return Err("bloc de durée nulle ou au-delà de 24 h".into());
                }
                if b.intensity > 100 {
                    return Err("intensité de bloc hors de 0 à 100".into());
                }
                if b.fade_in_ms as u64 + b.fade_out_ms as u64 > b.duration_ms {
                    return Err("les fondus d'un bloc dépassent sa durée".into());
                }
                let fx_block = matches!(b.kind, BlockKind::Effect { .. });
                if fx_block != (t.target == TrackTarget::Effect) {
                    return Err("les effets vont sur la piste d'effets, le reste sur les pistes de groupe ou de projecteur".into());
                }
                if let BlockKind::Recorded { keyframes, .. } = &b.kind
                    && (keyframes.is_empty() || keyframes.windows(2).any(|w| w[0].0 > w[1].0) || keyframes.iter().any(|k| k.1 > 100 || k.0 as u64 > b.duration_ms))
                {
                    return Err("bloc enregistré illisible".into());
                }
            }
        }
        if n > MAX_BLOCKS {
            return Err(format!("au plus {MAX_BLOCKS} blocs"));
        }
        Ok(())
    }
}

// ---------- IA lumière et mode Live (lot 12) ----------

/// État musical, du plus calme au plus intense.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
#[serde(rename_all = "snake_case")]
pub enum MusicState {
    #[default]
    Calm,
    Beat,
    Rise,
    Drop,
    Peak,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum StrobeMode {
    Off,
    /// Seulement sur les pics et les drops.
    #[default]
    Auto,
    Continuous,
}

/// Effet joué par l'IA au moment d'un drop.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum DropFx {
    #[default]
    WhiteFlash,
    Strobe,
    /// Un temps de noir, puis plein feu.
    BlackThenFull,
    Chase,
    /// Couleur complémentaire de la couleur en cours.
    Complement,
    Rainbow,
}

/// Réglages des règles de l'IA lumière (pas d'apprentissage automatique).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct AiSettings {
    /// 1 à 8 couleurs.
    pub palette: Vec<Rgb>,
    /// Couleurs différentes en même temps sur les groupes (1 à 3).
    pub colors_at_once: u8,
    /// 0..=100 : à 0, la couleur change toutes les 16 mesures ; à 100, à chaque temps.
    pub nervousness: u8,
    /// Lyres : vitesse et amplitude 0..=100 (0 = immobiles).
    pub move_speed: u8,
    pub move_amp: u8,
    pub strobe: StrobeMode,
    pub drop: DropFx,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            palette: vec![Rgb::new(255, 0, 0), Rgb::new(0, 64, 255), Rgb::new(160, 0, 255), Rgb::new(255, 96, 0)],
            colors_at_once: 2,
            nervousness: 50,
            move_speed: 40,
            move_amp: 40,
            strobe: StrobeMode::Auto,
            drop: DropFx::WhiteFlash,
        }
    }
}

impl AiSettings {
    pub fn check(&self) -> Result<(), String> {
        if self.palette.is_empty() || self.palette.len() > 8 {
            return Err("la palette de l'IA compte 1 à 8 couleurs".into());
        }
        if !(1..=3).contains(&self.colors_at_once) {
            return Err("1 à 3 couleurs simultanées".into());
        }
        if self.nervousness > 100 || self.move_speed > 100 || self.move_amp > 100 {
            return Err("réglage IA hors de 0 à 100".into());
        }
        Ok(())
    }
}

/// Mesures audio envoyées au moteur (~20 à 40 fois par seconde), quelle que soit la source.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub struct AudioFeatures {
    /// Niveau global normalisé 0..=1 (RMS ramené à la dynamique récente).
    pub level: f32,
    /// Énergie des bandes 0..=1 : graves 20–250 Hz, médiums 250 Hz–4 kHz, aigus 4–20 kHz.
    pub bass: f32,
    pub mid: f32,
    pub high: f32,
    /// Un temps est tombé depuis l'envoi précédent.
    pub beat: bool,
    /// 0 = inconnu.
    pub bpm: f32,
    pub state: MusicState,
}

/// Mode Live : MUSICAL (IA sur le rythme), AMBIANCE (changements lents, sans strobe) ou MANUEL (IA coupée).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum LiveMode {
    Musical,
    Ambiance,
    #[default]
    Manual,
}

impl PlaylistItem {
    pub fn check(&self) -> Result<(), String> {
        if self.volume > 100 {
            return Err(format!("« {} » : volume hors de 0 à 100", self.title));
        }
        if self.fade_in_ms > 60_000 || self.fade_out_ms > 60_000 {
            return Err(format!("« {} » : fondus limités à 60 s", self.title));
        }
        match self.kind {
            MediaKind::Audio if self.path_rel.is_none() && self.path_abs.is_none() => Err(format!("« {} » : fichier manquant", self.title)),
            MediaKind::Pause if self.duration_ms.is_some_and(|d| d > 86_400_000) => Err("pause limitée à 24 h".into()),
            _ => self.ai_settings.as_ref().map_or(Ok(()), AiSettings::check),
        }
    }
}

/// Une trame complète : 4 univers × 512 canaux (index 0 = univers 1, canal 1).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DmxFrame(pub Box<[[u8; 512]; 4]>);

impl Default for DmxFrame {
    fn default() -> Self {
        Self(Box::new([[0; 512]; 4]))
    }
}

impl DmxFrame {
    /// universe 1..=4, channel 1..=512
    pub fn get(&self, universe: u8, channel: u16) -> u8 {
        self.0[(universe - 1) as usize][(channel - 1) as usize]
    }
}

/// Couleur RGB 8 bits, sérialisée en "#rrggbb".
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const BLACK: Rgb = Rgb { r: 0, g: 0, b: 0 };
    pub const WHITE: Rgb = Rgb { r: 255, g: 255, b: 255 };

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let h = s.strip_prefix('#')?;
        if h.len() != 6 {
            return None;
        }
        let n = u32::from_str_radix(h, 16).ok()?;
        Some(Self::new((n >> 16) as u8, (n >> 8) as u8, n as u8))
    }

    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Multiplie par une intensité 0..=1.
    pub fn scaled(&self, k: f32) -> Self {
        let k = k.clamp(0.0, 1.0);
        let s = |c: u8| (c as f32 * k).round() as u8;
        Self::new(s(self.r), s(self.g), s(self.b))
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}
impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Rgb::parse(&s).ok_or_else(|| serde::de::Error::custom(format!("couleur invalide : {s}")))
    }
}

fn ch(attr: Attr, name: &str) -> ChannelDef {
    ChannelDef { attr, name: name.into(), default: 0, slots: vec![], range: None }
}

fn chd(attr: Attr, name: &str, default: u8) -> ChannelDef {
    ChannelDef { default, ..ch(attr, name) }
}

/// Profils génériques écrits pour Luma (pas issus d'une bibliothèque tierce).
pub fn builtin_profiles() -> Vec<Profile> {
    let p = |id: &str, model: &str, kind: &str, modes: Vec<Mode>| Profile {
        id: id.into(),
        manufacturer: "Générique".into(),
        model: model.into(),
        kind: kind.into(),
        modes,
        source: "user".into(),
        source_license: None,
    };
    let m = |name: &str, channels: Vec<ChannelDef>| Mode { name: name.into(), channels };
    vec![
        p("generic-rgb", "PAR RGB", "par", vec![m("3 canaux", vec![ch(Attr::Red, "Rouge"), ch(Attr::Green, "Vert"), ch(Attr::Blue, "Bleu")])]),
        p(
            "generic-drgb",
            "PAR Dimmer + RGB",
            "par",
            vec![m("4 canaux", vec![ch(Attr::Dimmer, "Intensité"), ch(Attr::Red, "Rouge"), ch(Attr::Green, "Vert"), ch(Attr::Blue, "Bleu")])],
        ),
        p(
            "generic-rgbw",
            "PAR RGBW",
            "par",
            vec![m("4 canaux", vec![ch(Attr::Red, "Rouge"), ch(Attr::Green, "Vert"), ch(Attr::Blue, "Bleu"), ch(Attr::White, "Blanc")])],
        ),
        p("generic-dimmer", "Gradateur", "dimmer", vec![m("1 canal", vec![ch(Attr::Dimmer, "Intensité")])]),
        p(
            "generic-mover",
            "Lyre wash RGBW",
            "moving_head",
            vec![
                m(
                    "8 canaux",
                    vec![
                        chd(Attr::Pan, "Pan", 128),
                        chd(Attr::Tilt, "Tilt", 128),
                        ch(Attr::Dimmer, "Intensité"),
                        ch(Attr::Red, "Rouge"),
                        ch(Attr::Green, "Vert"),
                        ch(Attr::Blue, "Bleu"),
                        ch(Attr::White, "Blanc"),
                        chd(Attr::Shutter, "Obturateur", 255),
                    ],
                ),
                m(
                    "10 canaux (16 bits)",
                    vec![
                        chd(Attr::Pan, "Pan", 128),
                        ch(Attr::PanFine, "Pan fin"),
                        chd(Attr::Tilt, "Tilt", 128),
                        ch(Attr::TiltFine, "Tilt fin"),
                        ch(Attr::Dimmer, "Intensité"),
                        ch(Attr::Red, "Rouge"),
                        ch(Attr::Green, "Vert"),
                        ch(Attr::Blue, "Bleu"),
                        ch(Attr::White, "Blanc"),
                        chd(Attr::Shutter, "Obturateur", 255),
                    ],
                ),
            ],
        ),
    ]
}

/// Les 6 groupes de base (A–F) d'un show neuf.
pub fn default_groups() -> Vec<Group> {
    [("A", "Face"), ("B", "Latéraux"), ("C", "Contre"), ("D", "Douche 1"), ("E", "Douche 2"), ("F", "Douche 3")]
        .iter()
        .enumerate()
        .map(|(i, (code, name))| Group {
            id: format!("grp-{code}"),
            code: (*code).into(),
            name: (*name).into(),
            sort_order: i as i64,
            max_level: 100,
            members: vec![],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx(id: &str, profile: &str, mode: &str, universe: u8, address: u16, footprint: u16) -> Fixture {
        Fixture {
            id: id.into(),
            profile_id: profile.into(),
            mode_name: mode.into(),
            name: id.into(),
            patch_order: 0,
            universe,
            address,
            footprint,
            pos2d_x: 0.0,
            pos2d_y: 0.0,
            settings: FixtureSettings::default(),
        }
    }

    fn patch(fixtures: Vec<Fixture>) -> Patch {
        Patch { profiles: builtin_profiles(), fixtures, groups: default_groups() }
    }

    #[test]
    fn rgb_hex_roundtrip() {
        let c = Rgb::parse("#0a80ff").unwrap();
        assert_eq!(c, Rgb::new(10, 128, 255));
        assert_eq!(c.hex(), "#0a80ff");
        assert!(Rgb::parse("0a80ff").is_none());
        assert!(Rgb::parse("#zzzzzz").is_none());
    }

    #[test]
    fn validate_bounds() {
        assert!(patch(vec![fx("a", "generic-rgb", "3 canaux", 1, 1, 3)]).validate().is_ok());
        assert!(matches!(patch(vec![fx("a", "generic-rgb", "3 canaux", 5, 1, 3)]).validate(), Err(PatchError::Universe { .. })));
        assert!(matches!(patch(vec![fx("a", "generic-rgb", "3 canaux", 1, 0, 3)]).validate(), Err(PatchError::Address { .. })));
        assert!(matches!(patch(vec![fx("a", "generic-rgb", "3 canaux", 1, 511, 3)]).validate(), Err(PatchError::Overflow { .. })));
        assert!(matches!(patch(vec![fx("a", "generic-rgb", "3 canaux", 1, 1, 4)]).validate(), Err(PatchError::FootprintMismatch { .. })));
        assert!(matches!(patch(vec![fx("a", "nope", "3 canaux", 1, 1, 3)]).validate(), Err(PatchError::UnknownProfile { .. })));
    }

    #[test]
    fn overlaps_ignore_identical_machines() {
        let p = patch(vec![
            fx("a", "generic-rgb", "3 canaux", 1, 1, 3),
            fx("b", "generic-rgb", "3 canaux", 1, 1, 3), // même machine, même adresse : voulu
            fx("c", "generic-rgbw", "4 canaux", 1, 3, 4), // chevauche a et b
            fx("d", "generic-rgb", "3 canaux", 2, 1, 3), // autre univers
        ]);
        assert_eq!(p.overlaps(), vec![("a".into(), "c".into()), ("b".into(), "c".into())]);
        assert_eq!(p.next_free_address(1), 7);
        assert_eq!(p.next_free_address(3), 1);
    }

    #[test]
    fn mover_settings_swap_invert_then_limit() {
        let s = FixtureSettings::default();
        assert_eq!(s.map(0.25, 0.75), (0.25, 0.75));
        let s = FixtureSettings { swap: true, invert_pan: true, ..Default::default() };
        assert_eq!(s.map(0.25, 0.75), (0.25, 0.25), "swap puis inversion du pan machine");
        let s = FixtureSettings { pan_min: 20, pan_max: 60, ..Default::default() };
        let (p, _) = s.map(0.5, 0.5);
        assert!((p - 0.4).abs() < 1e-6, "centre logique = milieu de la plage utile : {p}");
        assert!((s.map(2.0, 0.0).0 - 0.6).abs() < 1e-6, "jamais au-delà de la limite");
        assert!(!FixtureSettings { tilt_min: 50, tilt_max: 50, ..Default::default() }.is_valid());
    }

    #[test]
    fn group_codes_must_be_a_to_h_and_unique() {
        let g = |id: &str, code: &str| Group { id: id.into(), code: code.into(), name: "X".into(), sort_order: 9, max_level: 100, members: vec![] };
        let mut p = patch(vec![]);
        p.groups.push(g("g", "G"));
        assert!(p.validate().is_ok());
        p.groups.push(g("g2", "G"));
        assert!(matches!(p.validate(), Err(PatchError::GroupCode { .. })));
        p.groups.pop();
        p.groups.push(g("i", "I"));
        assert!(matches!(p.validate(), Err(PatchError::GroupCode { .. })));
    }

    #[test]
    fn builtin_mover_is_centered_and_open_by_default() {
        let mover = builtin_profiles().into_iter().find(|p| p.id == "generic-mover").unwrap();
        for m in &mover.modes {
            assert_eq!(m.channels.iter().find(|c| c.attr == Attr::Pan).unwrap().default, 128, "pan au centre");
            assert_eq!(m.channels.iter().find(|c| c.attr == Attr::Shutter).unwrap().default, 255, "obturateur ouvert");
        }
    }

    #[test]
    fn factory_effects_are_valid_and_eight() {
        let fx = factory_effects();
        assert_eq!(fx.len(), 8);
        assert!(fx.iter().all(|e| e.check().is_ok() && e.factory));
        let bad = Effect { layers: vec![EffectLayer { rate: 0.0, ..fx[0].layers[0].clone() }], ..fx[0].clone() };
        assert!(bad.check().is_err());
    }
}
