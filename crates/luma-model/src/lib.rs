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
    /// Canal non interprété : reste à sa valeur par défaut.
    Special,
}

/// Plage DMX interprétée d'un canal (bornes inclusives).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ChannelRange {
    pub from: u8,
    pub to: u8,
    pub name: String,
}

/// Entrée d'une roue indexée (couleur, gobo, prisme, etc.).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct WheelSlot {
    pub name: String,
    #[serde(default)]
    pub color: Option<Rgb>,
    pub from: u8,
    pub to: u8,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct ChannelDef {
    pub attr: Attr,
    pub name: String,
    #[serde(default)]
    pub default: u8,
    /// Plages fonctionnelles DMX, bornes inclusives.
    #[serde(default)]
    pub ranges: Vec<ChannelRange>,
    /// Nom du canal grossier associé à ce canal fin 16 bits.
    #[serde(default)]
    pub fine_of: Option<String>,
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
    /// Roues indexées, par type ("color", "gobo", "prism", …).
    #[serde(default)]
    pub wheels: std::collections::BTreeMap<String, Vec<WheelSlot>>,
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
    /// Par projecteur (id) ; les projecteurs absents ne sont pas touchés.
    pub values: std::collections::BTreeMap<String, MemValue>,
}

impl Memory {
    /// Couleur du pad : la couleur la plus lumineuse contenue, ou blanc si la mémoire n'a pas de couleur.
    pub fn pad_color(&self) -> Rgb {
        self.values
            .values()
            .filter_map(|v| v.color)
            .max_by_key(|c| c.r as u16 + c.g as u16 + c.b as u16)
            .unwrap_or(Rgb::WHITE)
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
    ChannelDef { attr, name: name.into(), default: 0, ranges: vec![], fine_of: None }
}

/// Profils génériques écrits pour Luma (pas issus d'une bibliothèque tierce).
pub fn builtin_profiles() -> Vec<Profile> {
    let p = |id: &str, model: &str, kind: &str, modes: Vec<Mode>| Profile {
        id: id.into(),
        manufacturer: "Générique".into(),
        model: model.into(),
        kind: kind.into(),
        modes,
        wheels: std::collections::BTreeMap::new(),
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
    fn legacy_channel_json_gets_empty_advanced_metadata() {
        let channel: ChannelDef = serde_json::from_str(r#"{"attr":"dimmer","name":"Intensité","default":0}"#).unwrap();
        assert!(channel.ranges.is_empty());
        assert_eq!(channel.fine_of, None);
    }

    #[test]
    fn channel_ranges_and_wheel_slots_are_serializable() {
        let channel = ChannelDef {
            attr: Attr::Strobe,
            name: "Strobe".into(),
            default: 0,
            ranges: vec![ChannelRange { from: 0, to: 15, name: "Ouvert".into() }],
            fine_of: None,
        };
        let encoded = serde_json::to_string(&channel).unwrap();
        let decoded: ChannelDef = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, channel);
        let slot = WheelSlot { name: "Rouge".into(), color: Some(Rgb::new(255, 0, 0)), from: 16, to: 31 };
        let encoded = serde_json::to_string(&slot).unwrap();
        assert_eq!(serde_json::from_str::<WheelSlot>(&encoded).unwrap(), slot);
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
}
