//! Bibliothèque de projecteurs : profils génériques de Luma + « Mes projecteurs »
//! (fichiers JSON dans %APPDATA%\Luma\library), et import des définitions QLC+ (.qxf).
//! La bibliothèque vit hors du show : le show ne garde que la copie des profils patchés.
//! shortcut: un fichier JSON par profil au lieu de `user-library.db` (architecture.md § 6) ; suffisant pour
//! quelques centaines de profils. Passer à SQLite + FTS5 quand OFL et QLC+ seront embarqués.

use luma_model::{builtin_profiles, Attr, ChannelDef, Mode, Profile, Rgb, WheelSlot};
use std::path::{Path, PathBuf};

const KINDS: [&str; 12] = ["par", "wash", "spot", "beam", "moving_head", "bar", "matrix", "strobe", "laser", "smoke", "dimmer", "other"];

pub struct Library {
    dir: Option<PathBuf>,
    user: Vec<Profile>,
}

/// Contrôles d'un profil avant de l'accepter (mêmes bornes que le schéma du show).
pub fn check_profile(p: &Profile) -> Result<(), String> {
    if p.manufacturer.trim().is_empty() || p.model.trim().is_empty() {
        return Err("fabricant et modèle sont obligatoires".into());
    }
    if !KINDS.contains(&p.kind.as_str()) {
        return Err(format!("type de projecteur inconnu : {}", p.kind));
    }
    if p.modes.is_empty() {
        return Err(format!("« {} » n'a aucun mode", p.model));
    }
    for m in &p.modes {
        if m.name.trim().is_empty() {
            return Err(format!("« {} » : un mode n'a pas de nom", p.model));
        }
        if m.channels.is_empty() || m.channels.len() > 512 {
            return Err(format!("« {} », mode « {} » : de 1 à 512 canaux", p.model, m.name));
        }
        if m.channels.iter().any(|c| c.range.is_some_and(|[lo, hi]| lo >= hi)) {
            return Err(format!("« {} », mode « {} » : plage utile invalide (bas < haut)", p.model, m.name));
        }
    }
    let mut names: Vec<&str> = p.modes.iter().map(|m| m.name.as_str()).collect();
    names.sort_unstable();
    if names.windows(2).any(|w| w[0] == w[1]) {
        return Err(format!("« {} » : deux modes portent le même nom", p.model));
    }
    Ok(())
}

fn sort(v: &mut [Profile]) {
    v.sort_by(|a, b| (&a.manufacturer, &a.model).cmp(&(&b.manufacturer, &b.model)));
}

impl Library {
    /// Charge « Mes projecteurs ». Un fichier illisible est signalé et ignoré, jamais bloquant.
    pub fn open(dir: Option<PathBuf>) -> Self {
        let mut user = Vec::new();
        if let Some(d) = &dir {
            for entry in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "json") {
                    let read = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<Profile>(&b).map_err(|e| e.to_string()));
                    match read {
                        Ok(p) if check_profile(&p).is_ok() => user.push(p),
                        Ok(_) => eprintln!("[luma] profil ignoré (incohérent) : {}", path.display()),
                        Err(e) => eprintln!("[luma] profil illisible {} : {e}", path.display()),
                    }
                }
            }
        }
        sort(&mut user);
        Self { dir, user }
    }

    pub fn all(&self) -> Vec<Profile> {
        builtin_profiles().into_iter().chain(self.user.iter().cloned()).collect()
    }

    pub fn find(&self, id: &str) -> Option<Profile> {
        self.all().into_iter().find(|p| p.id == id)
    }

    /// Ajoute ou remplace un profil (même id) et l'écrit sur disque de façon atomique.
    pub fn add(&mut self, p: Profile) -> Result<(), String> {
        check_profile(&p)?;
        if builtin_profiles().iter().any(|b| b.id == p.id) {
            return Err("ce profil générique de Luma ne peut pas être remplacé".into());
        }
        if let Some(d) = &self.dir {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            let file = d.join(format!("{}.json", p.id));
            let tmp = file.with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &file).map_err(|e| e.to_string())?;
        }
        self.user.retain(|x| x.id != p.id);
        self.user.push(p);
        sort(&mut self.user);
        Ok(())
    }

    /// Retire un profil de « Mes projecteurs ». Les shows qui l'utilisent gardent leur copie.
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        if !self.user.iter().any(|p| p.id == id) {
            return Err("seuls les profils de « Mes projecteurs » se suppriment".into());
        }
        if let Some(d) = &self.dir {
            let file = d.join(format!("{id}.json"));
            if file.exists() {
                std::fs::remove_file(&file).map_err(|e| e.to_string())?;
            }
        }
        self.user.retain(|p| p.id != id);
        Ok(())
    }

    /// Profil créé ou modifié à la main : id dérivé du fabricant et du modèle s'il est neuf.
    pub fn save_user(&mut self, mut p: Profile) -> Result<Profile, String> {
        p.manufacturer = p.manufacturer.trim().to_string();
        p.model = p.model.trim().to_string();
        if p.id.is_empty() {
            p.id = format!("user-{}-{}", slug(&p.manufacturer), slug(&p.model));
        }
        if p.source.is_empty() {
            p.source = "user".into();
        }
        self.add(p.clone())?;
        Ok(p)
    }

    pub fn import_qxf(&mut self, path: &Path) -> Result<Profile, String> {
        let xml = std::fs::read_to_string(path).map_err(|e| format!("{} : {e}", path.display()))?;
        let p = parse_qxf(&xml)?;
        self.add(p.clone())?;
        Ok(p)
    }
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

fn kind_of(qlc_type: &str) -> &'static str {
    match qlc_type {
        "Moving Head" | "Scanner" => "moving_head",
        "Color Changer" => "par",
        "Dimmer" => "dimmer",
        "Strobe" => "strobe",
        "Laser" => "laser",
        "Smoke" | "Hazer" => "smoke",
        t if t.starts_with("LED Bar") => "bar",
        _ => "other",
    }
}

/// Attribut Luma d'un canal QLC+ : forme récente (`Preset=`), sinon ancienne (`<Group Byte>` + `<Colour>`).
/// shortcut: noms de presets QLC+ repris de mémoire (pas vérifiés contre les sources QLC+ cette fois-ci) ;
/// un preset inconnu donne « Spécial » à sa valeur par défaut, jamais une erreur.
fn attr_of(preset: Option<&str>, group: Option<&str>, byte: u8, colour: Option<&str>) -> Attr {
    if let Some(p) = preset {
        return match p {
            "IntensityMasterDimmer" | "IntensityDimmer" => Attr::Dimmer,
            "IntensityRed" => Attr::Red,
            "IntensityGreen" => Attr::Green,
            "IntensityBlue" => Attr::Blue,
            "IntensityWhite" => Attr::White,
            "IntensityAmber" => Attr::Amber,
            "IntensityUV" => Attr::Uv,
            "PositionPan" => Attr::Pan,
            "PositionPanFine" => Attr::PanFine,
            "PositionTilt" => Attr::Tilt,
            "PositionTiltFine" => Attr::TiltFine,
            p if p.starts_with("ColorWheel") => Attr::ColorWheel,
            p if p.starts_with("Gobo") => Attr::Gobo,
            p if p.starts_with("Shutter") => Attr::Shutter,
            _ => Attr::Special,
        };
    }
    match (group.unwrap_or(""), colour.unwrap_or("")) {
        ("Intensity", "Red") => Attr::Red,
        ("Intensity", "Green") => Attr::Green,
        ("Intensity", "Blue") => Attr::Blue,
        ("Intensity", "White") => Attr::White,
        ("Intensity", "Amber") => Attr::Amber,
        ("Intensity", "UV") => Attr::Uv,
        ("Intensity", "") | ("Intensity", "Generic") => Attr::Dimmer,
        ("Pan", _) if byte == 1 => Attr::PanFine,
        ("Pan", _) => Attr::Pan,
        ("Tilt", _) if byte == 1 => Attr::TiltFine,
        ("Tilt", _) => Attr::Tilt,
        ("Colour", _) => Attr::ColorWheel,
        ("Gobo", _) => Attr::Gobo,
        ("Shutter", _) => Attr::Shutter,
        _ => Attr::Special,
    }
}

fn child<'a, 'i>(n: roxmltree::Node<'a, 'i>, name: &str) -> Option<roxmltree::Node<'a, 'i>> {
    n.children().find(|c| c.tag_name().name() == name)
}

fn text<'a>(n: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(n, name).and_then(|c| c.text()).map(str::trim)
}

/// Convertit une définition QLC+ en profil Luma. Les canaux non reconnus restent « Spécial »
/// à leur valeur par défaut ; pan/tilt partent du centre et l'obturateur de sa plage « ouvert ».
pub fn parse_qxf(xml: &str) -> Result<Profile, String> {
    let doc = roxmltree::Document::parse_with_options(xml, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() })
        .map_err(|e| format!("fichier XML illisible : {e}"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "FixtureDefinition" {
        return Err("ce fichier n'est pas une définition de projecteur QLC+".into());
    }
    let manufacturer = text(root, "Manufacturer").filter(|s| !s.is_empty()).ok_or("fabricant manquant")?.to_string();
    let model = text(root, "Model").filter(|s| !s.is_empty()).ok_or("modèle manquant")?.to_string();
    let kind = kind_of(text(root, "Type").unwrap_or("")).to_string();

    let mut channels: Vec<ChannelDef> = Vec::new();
    for c in root.children().filter(|c| c.tag_name().name() == "Channel") {
        let name = c.attribute("Name").ok_or("canal sans nom")?.to_string();
        let group = child(c, "Group");
        let byte = group.and_then(|g| g.attribute("Byte")).and_then(|b| b.parse().ok()).unwrap_or(0);
        let attr = attr_of(c.attribute("Preset"), group.and_then(|g| g.text()).map(str::trim), byte, text(c, "Colour"));
        let caps: Vec<_> = c.children().filter(|x| x.tag_name().name() == "Capability").collect();
        let range = |cap: &roxmltree::Node| -> (u8, u8) {
            let v = |k| cap.attribute(k).and_then(|s: &str| s.parse::<u8>().ok()).unwrap_or(0);
            let (lo, hi) = (v("Min"), v("Max"));
            (lo.min(hi), lo.max(hi))
        };
        let label = |cap: &roxmltree::Node| cap.text().unwrap_or("").trim().to_string();
        let mut slots = Vec::new();
        if attr == Attr::ColorWheel {
            for cap in &caps {
                let (lo, hi) = range(cap);
                let name = label(cap);
                let color = ["Res1", "Color", "Res"].iter().find_map(|k| cap.attribute(*k)).and_then(Rgb::parse).or_else(|| {
                    let l = name.to_lowercase();
                    (l.contains("white") || l.contains("open") || l.contains("blanc")).then_some(Rgb::WHITE)
                });
                if let Some(color) = color {
                    slots.push(WheelSlot { value: lo + (hi - lo) / 2, color, name });
                }
            }
        }
        let default = match c.attribute("Default").and_then(|d| d.parse::<u8>().ok()) {
            Some(d) => d,
            None => match attr {
                Attr::Pan | Attr::Tilt => 128,
                Attr::Shutter => caps
                    .iter()
                    .find(|cap| cap.attribute("Preset") == Some("ShutterOpen") || label(cap).to_lowercase().contains("open"))
                    .map_or(0, |cap| range(cap).0),
                _ => 0,
            },
        };
        channels.push(ChannelDef { attr, name, default, slots, range: None });
    }

    let mut modes = Vec::new();
    for m in root.children().filter(|c| c.tag_name().name() == "Mode") {
        let mname = m.attribute("Name").unwrap_or("Mode").to_string();
        let mut list: Vec<(u32, ChannelDef)> = Vec::new();
        for c in m.children().filter(|c| c.tag_name().name() == "Channel") {
            let n: u32 = c.attribute("Number").and_then(|s| s.parse().ok()).ok_or_else(|| format!("mode « {mname} » : canal sans numéro"))?;
            let cname = c.text().unwrap_or("").trim();
            let def = channels.iter().find(|d| d.name == cname).ok_or_else(|| format!("mode « {mname} » : canal inconnu « {cname} »"))?;
            list.push((n, def.clone()));
        }
        list.sort_by_key(|(n, _)| *n);
        modes.push(Mode { name: mname, channels: list.into_iter().map(|(_, c)| c).collect() });
    }
    let p = Profile {
        id: format!("qlc-{}-{}", slug(&manufacturer), slug(&model)),
        manufacturer,
        model,
        kind,
        modes,
        source: "qlcplus".into(),
        // Fichier fourni par l'utilisateur : sa licence n'est pas connue ici.
        source_license: None,
    };
    check_profile(&p)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Forme récente : attributs Preset, Default, couleurs de roue en Res1. Fichier écrit pour ce test.
    const NEW_STYLE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE FixtureDefinition>
<FixtureDefinition xmlns="http://www.qlcplus.org/FixtureDefinition">
 <Creator><Name>Q Light Controller Plus</Name><Version>4.12.0</Version><Author>Essai</Author></Creator>
 <Manufacturer>Atelier Test</Manufacturer>
 <Model>Spot 7</Model>
 <Type>Moving Head</Type>
 <Channel Name="Pan" Preset="PositionPan"/>
 <Channel Name="Pan fine" Preset="PositionPanFine"/>
 <Channel Name="Tilt" Preset="PositionTilt"/>
 <Channel Name="Dimmer" Preset="IntensityMasterDimmer"/>
 <Channel Name="Shutter">
  <Group Byte="0">Shutter</Group>
  <Capability Min="0" Max="7" Preset="ShutterClose">Closed</Capability>
  <Capability Min="8" Max="15" Preset="ShutterOpen">Open</Capability>
  <Capability Min="16" Max="255" Preset="StrobeSlowToFast">Strobe</Capability>
 </Channel>
 <Channel Name="Color" Preset="ColorWheel">
  <Capability Min="0" Max="9" Preset="ColorMacro" Res1="#ffffff">White</Capability>
  <Capability Min="10" Max="19" Preset="ColorMacro" Res1="#ff0000">Red</Capability>
  <Capability Min="20" Max="29" Preset="ColorMacro" Res1="#0000ff">Blue</Capability>
 </Channel>
 <Channel Name="Effect" Default="42"><Group Byte="0">Effect</Group></Channel>
 <Mode Name="Standard">
  <Channel Number="0">Pan</Channel>
  <Channel Number="1">Tilt</Channel>
  <Channel Number="2">Dimmer</Channel>
  <Channel Number="3">Shutter</Channel>
  <Channel Number="4">Color</Channel>
 </Mode>
 <Mode Name="Extended">
  <Channel Number="1">Pan fine</Channel>
  <Channel Number="0">Pan</Channel>
  <Channel Number="2">Tilt</Channel>
  <Channel Number="3">Dimmer</Channel>
  <Channel Number="4">Effect</Channel>
 </Mode>
</FixtureDefinition>"##;

    /// Forme ancienne : <Group Byte> et <Colour>, sans espace de noms.
    const OLD_STYLE: &str = r#"<FixtureDefinition>
 <Manufacturer>Generic</Manufacturer>
 <Model>Old RGB</Model>
 <Type>Color Changer</Type>
 <Channel Name="Red"><Group Byte="0">Intensity</Group><Colour>Red</Colour></Channel>
 <Channel Name="Green"><Group Byte="0">Intensity</Group><Colour>Green</Colour></Channel>
 <Channel Name="Blue"><Group Byte="0">Intensity</Group><Colour>Blue</Colour></Channel>
 <Channel Name="Master"><Group Byte="0">Intensity</Group></Channel>
 <Mode Name="4 Channel">
  <Channel Number="0">Master</Channel>
  <Channel Number="1">Red</Channel>
  <Channel Number="2">Green</Channel>
  <Channel Number="3">Blue</Channel>
 </Mode>
</FixtureDefinition>"#;

    #[test]
    fn new_style_qxf_maps_attrs_defaults_and_wheel() {
        let p = parse_qxf(NEW_STYLE).unwrap();
        assert_eq!((p.id.as_str(), p.kind.as_str(), p.source.as_str()), ("qlc-atelier-test-spot-7", "moving_head", "qlcplus"));
        let std = p.mode("Standard").unwrap();
        let attrs: Vec<Attr> = std.channels.iter().map(|c| c.attr).collect();
        assert_eq!(attrs, [Attr::Pan, Attr::Tilt, Attr::Dimmer, Attr::Shutter, Attr::ColorWheel]);
        assert_eq!(std.channels[0].default, 128, "pan au centre");
        assert_eq!(std.channels[3].default, 8, "obturateur sur sa plage « ouvert »");
        let wheel: Vec<(u8, String)> = std.channels[4].slots.iter().map(|s| (s.value, s.color.hex())).collect();
        assert_eq!(wheel, [(4, "#ffffff".to_string()), (14, "#ff0000".into()), (24, "#0000ff".into())]);
        let ext = p.mode("Extended").unwrap();
        assert_eq!(ext.channels[0].attr, Attr::Pan, "les canaux suivent leur numéro, pas l'ordre du fichier");
        assert_eq!(ext.channels[1].attr, Attr::PanFine);
        assert_eq!(ext.channels[4].default, 42, "attribut Default respecté");
    }

    #[test]
    fn old_style_qxf_uses_group_and_colour() {
        let p = parse_qxf(OLD_STYLE).unwrap();
        assert_eq!(p.kind, "par");
        let attrs: Vec<Attr> = p.modes[0].channels.iter().map(|c| c.attr).collect();
        assert_eq!(attrs, [Attr::Dimmer, Attr::Red, Attr::Green, Attr::Blue]);
        assert_eq!(attr_of(None, Some("Tilt"), 1, None), Attr::TiltFine);
        assert_eq!(attr_of(None, Some("Pan"), 0, None), Attr::Pan);
    }

    #[test]
    fn bad_files_are_refused_with_a_reason() {
        assert!(parse_qxf("pas du xml").unwrap_err().contains("illisible"));
        assert!(parse_qxf("<Autre/>").unwrap_err().contains("QLC+"));
        let no_mode = OLD_STYLE.replace("<Mode Name", "<Rien Name").replace("</Mode>", "</Rien>");
        assert!(parse_qxf(&no_mode).unwrap_err().contains("aucun mode"));
        let bad_ref = OLD_STYLE.replace("\">Blue</Channel>\n </Mode>", "\">Bleu</Channel>\n </Mode>");
        assert!(parse_qxf(&bad_ref).unwrap_err().contains("canal inconnu"));
    }

    #[test]
    fn library_persists_and_replaces_by_id() {
        let dir = tempfile::tempdir().unwrap();
        let lib_dir = dir.path().join("library");
        let file = dir.path().join("spot.qxf");
        std::fs::write(&file, NEW_STYLE).unwrap();
        let mut lib = Library::open(Some(lib_dir.clone()));
        let n = lib.all().len();
        let p = lib.import_qxf(&file).unwrap();
        lib.import_qxf(&file).unwrap(); // réimport : remplace, ne duplique pas
        assert_eq!(lib.all().len(), n + 1);
        std::fs::write(lib_dir.join("casse.json"), b"{").unwrap();
        let back = Library::open(Some(lib_dir));
        assert_eq!(back.find(&p.id), Some(p), "relu au redémarrage ; le fichier cassé est ignoré");
        let mut generic = back.find("generic-rgb").unwrap();
        generic.model = "X".into();
        assert!(Library::open(None).add(generic).is_err(), "les génériques sont protégés");
    }

    #[test]
    fn hand_made_profile_is_saved_edited_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let mut lib = Library::open(Some(dir.path().to_path_buf()));
        let ch = |attr, range| ChannelDef { attr, name: "c".into(), default: 0, slots: vec![], range };
        let mut p = Profile {
            id: String::new(),
            manufacturer: " Atelier ".into(),
            model: "Barre 4".into(),
            kind: "bar".into(),
            modes: vec![Mode { name: "3 can.".into(), channels: vec![ch(Attr::Red, None), ch(Attr::Green, None), ch(Attr::Blue, None)] }],
            source: String::new(),
            source_license: None,
        };
        let saved = lib.save_user(p.clone()).unwrap();
        assert_eq!((saved.id.as_str(), saved.source.as_str(), saved.manufacturer.as_str()), ("user-atelier-barre-4", "user", "Atelier"));
        p.id = saved.id.clone();
        p.modes[0].channels[0].range = Some([200, 100]);
        assert!(lib.save_user(p.clone()).unwrap_err().contains("plage utile"));
        p.modes[0].channels[0].range = Some([10, 250]);
        lib.save_user(p).unwrap();
        assert_eq!(Library::open(Some(dir.path().to_path_buf())).find(&saved.id).unwrap().modes[0].channels[0].range, Some([10, 250]));
        lib.remove(&saved.id).unwrap();
        assert!(Library::open(Some(dir.path().to_path_buf())).find(&saved.id).is_none());
        assert!(lib.remove("generic-rgb").is_err());
    }
}
