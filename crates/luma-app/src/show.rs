//! Logique de l'application, indépendante de Tauri (testable) : show ouvert + moteur.
//! Chaque modification du patch passe par : validation → enregistrement dans le show → moteur.

use luma_dmx::artnet::{ArtNetConfig, ArtNetOutput, ArtNetService};
use luma_dmx::usb::{self, EnttecPro, OpenDmx, PortInfo, UsbKind};
use luma_dmx::{DmxOutput, Simulation};
use luma_midi::{ApcLink, MidiPorts, MidiStatus};
use luma_engine::runtime::{self, EngineHandle};
#[cfg(test)]
use luma_engine::runtime::Snapshot;
use luma_engine::{Command, Engine};
use luma_model::{builtin_profiles, Fixture, Patch, Profile};
use luma_store::{new_id, ShowStore};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Sortie choisie par l'utilisateur. Rien de physique n'est ouvert tant qu'il ne l'a pas demandé.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OutputChoice {
    Simulation,
    Artnet { config: ArtNetConfig },
    Usb { port: String, usb: UsbKind },
}

/// Réglages machine (%APPDATA%\…\settings.json) : la dernière sortie et la config Art-Net mémorisée.
/// shortcut: l'aiguillage vit ici (machine) et pas encore dans la table output_routes du show.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Settings {
    #[serde(default)]
    pub artnet: ArtNetConfig,
    #[serde(default)]
    pub last_usb: Option<(String, UsbKind)>,
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct OutputState {
    pub current: OutputChoice,
    pub settings: Settings,
}

pub const FPS: u32 = 40;

#[derive(Serialize, Clone, Debug)]
pub struct ShowInfo {
    pub name: String,
    pub path: Option<String>,
    pub dirty: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct PatchView {
    pub patch: Patch,
    /// Paires de projecteurs dont les canaux se chevauchent (alerte).
    pub overlaps: Vec<(String, String)>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct AddFixtures {
    pub profile_id: String,
    pub mode_name: Option<String>,
    pub count: u16,
    pub universe: u8,
    /// None = première adresse libre de l'univers.
    pub address: Option<u16>,
    pub group_id: Option<String>,
    pub name: Option<String>,
}

pub struct App {
    store: ShowStore,
    engine: Arc<EngineHandle>,
    current: OutputChoice,
    settings: Settings,
    settings_path: Option<PathBuf>,
    artnet: Option<Arc<ArtNetService>>,
    midi: Option<ApcLink>,
}

impl App {
    /// Démarre avec un show vide, toujours sur la Simulation : aucune sortie physique n'est ouverte
    /// au lancement. Les réglages mémorisés pré-remplissent l'écran Sortie DMX.
    pub fn start(settings_path: Option<PathBuf>) -> Result<Self, String> {
        let store = ShowStore::new("Nouveau show").map_err(|e| e.to_string())?;
        let mut engine = Engine::new();
        engine.apply(Command::SetPatch { patch: store.load_patch().map_err(|e| e.to_string())? }).map_err(|e| e.0)?;
        let (sim, _probe) = Simulation::new();
        let settings = settings_path.as_deref().map(Settings::load).unwrap_or_default();
        Ok(Self {
            store,
            engine: Arc::new(runtime::spawn(engine, Box::new(sim), FPS)),
            current: OutputChoice::Simulation,
            settings,
            settings_path,
            artnet: None,
            midi: None,
        })
    }

    /// Branche automatiquement un APC mini mk2 s'il est présent (périphérique local, aucun réseau).
    pub fn midi_autoconnect(&mut self) -> Option<MidiStatus> {
        let (i, o) = luma_midi::find_apc(&luma_midi::list_ports().ok()?)?;
        self.midi_connect(&i, &o).ok()
    }

    pub fn midi_ports(&self) -> Result<MidiPorts, String> {
        luma_midi::list_ports()
    }

    /// Ouvre un contrôleur (profil APC mini mk2). L'éventuel contrôleur précédent est d'abord libéré.
    pub fn midi_connect(&mut self, input: &str, output: &str) -> Result<MidiStatus, String> {
        self.midi = None; // libère les ports avant de les rouvrir
        let link = ApcLink::connect(input, output, self.engine.clone())?;
        let st = link.status();
        self.midi = Some(link);
        Ok(st)
    }

    pub fn midi_disconnect(&mut self) {
        self.midi = None;
    }

    pub fn midi_status(&self) -> Option<MidiStatus> {
        self.midi.as_ref().map(|m| m.status())
    }

    pub fn output_state(&self) -> OutputState {
        OutputState { current: self.current.clone(), settings: self.settings.clone() }
    }

    pub fn output_ports(&self) -> Vec<PortInfo> {
        usb::list_ports()
    }

    /// Service Art-Net (socket UDP 6454), créé à la première demande explicite.
    pub fn artnet_service(&mut self) -> Result<Arc<ArtNetService>, String> {
        if let Some(s) = &self.artnet {
            return Ok(s.clone());
        }
        let s = ArtNetService::start()?;
        self.artnet = Some(s.clone());
        Ok(s)
    }

    /// Bascule la sortie. Valide tout avant d'ouvrir quoi que ce soit ; en cas d'échec, la sortie
    /// en cours reste active.
    pub fn connect_output(&mut self, choice: OutputChoice) -> Result<OutputState, String> {
        let out: Box<dyn DmxOutput> = match &choice {
            OutputChoice::Simulation => Box::new(Simulation::new().0),
            OutputChoice::Artnet { config } => {
                config.validate()?;
                let svc = self.artnet_service()?;
                Box::new(ArtNetOutput::new(svc, config.clone())?)
            }
            OutputChoice::Usb { port, usb: kind } => {
                let info = usb::list_ports().into_iter().find(|p| &p.name == port).ok_or_else(|| format!("{port} : port introuvable"))?;
                // Jamais de DMX sur un port qui n'est pas une puce FTDI (ex. port série Intel AMT).
                if !info.ftdi {
                    return Err(format!("{port} ({}) n'est pas une interface USB-DMX reconnue : envoi refusé", info.description));
                }
                match kind {
                    UsbKind::EnttecPro => Box::new(EnttecPro::open(port)?),
                    UsbKind::OpenDmx => Box::new(OpenDmx::open(port)?),
                }
            }
        };
        self.engine.set_output(out).map_err(|e| e.0)?;
        match &choice {
            OutputChoice::Artnet { config } => self.settings.artnet = config.clone(),
            OutputChoice::Usb { port, usb } => self.settings.last_usb = Some((port.clone(), *usb)),
            OutputChoice::Simulation => {}
        }
        if let Some(p) = &self.settings_path {
            self.settings.save(p)?;
        }
        self.current = choice;
        Ok(self.output_state())
    }

    pub fn engine(&self) -> Arc<EngineHandle> {
        self.engine.clone()
    }

    #[cfg(test)]
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.engine.snapshot()
    }

    pub fn command(&self, cmd: Command) -> Result<(), String> {
        if matches!(cmd, Command::SetPatch { .. }) {
            return Err("le patch se modifie par les commandes de patch".into());
        }
        self.engine.send(cmd).map_err(|e| e.0)
    }

    pub fn info(&self) -> ShowInfo {
        ShowInfo {
            name: self.store.name().unwrap_or_default(),
            path: self.store.path().map(|p| p.display().to_string()),
            dirty: self.store.is_dirty(),
        }
    }

    fn reload_engine(&self) -> Result<(), String> {
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        self.engine.send(Command::Clear).map_err(|e| e.0)?;
        self.engine.send(Command::SetPatch { patch }).map_err(|e| e.0)
    }

    pub fn new_show(&mut self) -> Result<ShowInfo, String> {
        self.store = ShowStore::new("Nouveau show").map_err(|e| e.to_string())?;
        self.reload_engine()?;
        Ok(self.info())
    }

    pub fn open_show(&mut self, path: &Path) -> Result<ShowInfo, String> {
        // En cas d'échec, l'ancien show reste ouvert.
        self.store = ShowStore::open(path).map_err(|e| e.to_string())?;
        self.reload_engine()?;
        Ok(self.info())
    }

    pub fn save_show(&mut self, path: Option<&Path>) -> Result<ShowInfo, String> {
        let target = match path {
            Some(p) => p.to_path_buf(),
            None => self.store.path().ok_or("choisissez un emplacement pour enregistrer le show")?.to_path_buf(),
        };
        if let Some(stem) = target.file_stem() {
            self.store.set_name(&stem.to_string_lossy()).map_err(|e| e.to_string())?;
        }
        self.store.save_as(&target).map_err(|e| e.to_string())?;
        Ok(self.info())
    }

    pub fn patch(&self) -> Result<PatchView, String> {
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        Ok(PatchView { overlaps: patch.overlaps(), patch })
    }

    pub fn profiles(&self) -> Vec<Profile> {
        builtin_profiles()
    }

    /// Valide, enregistre dans le show, puis envoie au moteur. En cas d'erreur, rien ne change.
    fn commit(&mut self, patch: Patch) -> Result<PatchView, String> {
        patch.validate().map_err(|e| e.to_string())?;
        self.store.save_patch(&patch).map_err(|e| e.to_string())?;
        self.engine.send(Command::SetPatch { patch }).map_err(|e| e.0)?;
        self.patch()
    }

    pub fn add_fixtures(&mut self, req: AddFixtures) -> Result<PatchView, String> {
        if !(1..=64).contains(&req.count) {
            return Err("nombre de projecteurs entre 1 et 64".into());
        }
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let profile = patch
            .profile(&req.profile_id)
            .cloned()
            .or_else(|| builtin_profiles().into_iter().find(|p| p.id == req.profile_id))
            .ok_or_else(|| format!("profil inconnu : {}", req.profile_id))?;
        let mode = match &req.mode_name {
            Some(m) => profile.mode(m).ok_or_else(|| format!("mode inconnu : {m}"))?,
            None => profile.modes.first().ok_or("profil sans mode")?,
        }
        .clone();
        if patch.profile(&profile.id).is_none() {
            patch.profiles.push(profile.clone());
        }
        let footprint = mode.channels.len() as u16;
        let start = req.address.unwrap_or_else(|| patch.next_free_address(req.universe));
        let base = req.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| profile.model.clone());
        let existing = patch.fixtures.iter().filter(|f| f.name.starts_with(&base)).count();
        let mut order = patch.fixtures.iter().map(|f| f.patch_order).max().unwrap_or(-1);
        let y = group_row(req.group_id.as_deref());
        // Les nouveaux se placent à droite de ceux déjà sur la même rangée (pas de superposition).
        let row_end = patch
            .fixtures
            .iter()
            .filter(|f| (f.pos2d_y - y).abs() < 0.05)
            .map(|f| f.pos2d_x)
            .fold(0.0_f32, f32::max);
        let span = (0.98 - row_end).max(0.1);
        let mut ids = Vec::new();
        for i in 0..req.count {
            order += 1;
            let id = new_id("fx");
            ids.push(id.clone());
            patch.fixtures.push(Fixture {
                id,
                profile_id: profile.id.clone(),
                mode_name: mode.name.clone(),
                name: format!("{base} {}", existing + i as usize + 1),
                patch_order: order,
                universe: req.universe,
                // u32 pour ne pas déborder avant la validation (adresse finale > 512 refusée).
                address: (start as u32 + i as u32 * footprint as u32).min(u16::MAX as u32) as u16,
                footprint,
                pos2d_x: (row_end + span * (i + 1) as f32 / (req.count + 1) as f32).min(0.98),
                pos2d_y: y,
            });
        }
        if let Some(gid) = &req.group_id {
            let g = patch.groups.iter_mut().find(|g| &g.id == gid).ok_or_else(|| format!("groupe inconnu : {gid}"))?;
            g.members.extend(ids);
        }
        self.commit(patch)
    }

    /// Met à jour nom, univers, adresse, mode et position d'un projecteur.
    pub fn update_fixture(&mut self, f: Fixture) -> Result<PatchView, String> {
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let profile = patch.profile(&f.profile_id).ok_or("profil inconnu")?;
        let footprint = profile.mode(&f.mode_name).ok_or("mode inconnu")?.channels.len() as u16;
        let slot = patch.fixtures.iter_mut().find(|x| x.id == f.id).ok_or("projecteur inconnu")?;
        *slot = Fixture { footprint, patch_order: slot.patch_order, ..f };
        self.commit(patch)
    }

    pub fn set_fixture_groups(&mut self, fixture_id: &str, group_ids: &[String]) -> Result<PatchView, String> {
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        if !patch.fixtures.iter().any(|f| f.id == fixture_id) {
            return Err("projecteur inconnu".into());
        }
        for g in &mut patch.groups {
            let wanted = group_ids.contains(&g.id);
            let has = g.members.iter().any(|m| m == fixture_id);
            if wanted && !has {
                g.members.push(fixture_id.into());
            } else if !wanted && has {
                g.members.retain(|m| m != fixture_id);
            }
        }
        self.commit(patch)
    }

    pub fn delete_fixtures(&mut self, ids: &[String]) -> Result<PatchView, String> {
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        patch.fixtures.retain(|f| !ids.contains(&f.id));
        for g in &mut patch.groups {
            g.members.retain(|m| !ids.contains(m));
        }
        self.commit(patch)
    }
}

/// Hauteur par défaut sur le plan selon la position scénique (face en bas, contre en haut).
fn group_row(group_id: Option<&str>) -> f32 {
    match group_id {
        Some("grp-A") => 0.85,
        Some("grp-B") => 0.55,
        Some("grp-C") => 0.15,
        Some("grp-D") => 0.35,
        Some("grp-E") => 0.5,
        Some("grp-F") => 0.65,
        _ => 0.5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::sleep;
    use std::time::Duration;

    fn add(app: &mut App, count: u16, group: &str) -> PatchView {
        app.add_fixtures(AddFixtures {
            profile_id: "generic-rgb".into(),
            mode_name: None,
            count,
            universe: 1,
            address: None,
            group_id: Some(group.into()),
            name: Some("PAR face".into()),
        })
        .unwrap()
    }

    fn wait_frame() {
        sleep(Duration::from_millis(100)); // plusieurs ticks à 40 fps
    }

    #[test]
    fn vertical_slice_patch_play_save_reopen() {
        let mut app = App::start(None).unwrap();
        let v = add(&mut app, 4, "grp-A");
        assert_eq!(v.patch.fixtures.len(), 4);
        assert_eq!(v.patch.fixtures.iter().map(|f| f.address).collect::<Vec<_>>(), vec![1, 4, 7, 10]);
        assert_eq!(v.patch.fixtures[3].name, "PAR face 4");
        assert!(v.overlaps.is_empty());
        assert!(app.info().dirty);

        // Jouer : Face en bleu à 100 %.
        app.command(Command::PadPress { col: 1, row: 6 }).unwrap();
        app.command(Command::Fader { col: 1, value: 100 }).unwrap();
        wait_frame();
        let s = app.snapshot();
        assert_eq!(s.fixtures.len(), 4);
        assert!(s.fixtures.iter().all(|f| f.intensity == 1.0 && f.color.hex() == "#0040ff"));
        assert_eq!(s.output.status, luma_dmx::LinkStatus::Simulation);
        assert!(s.output.frames_sent > 0);

        // Noir.
        app.command(Command::Blackout { on: true }).unwrap();
        wait_frame();
        assert!(app.snapshot().fixtures.iter().all(|f| f.intensity == 0.0));

        // Enregistrer puis rouvrir.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Mon concert.lumashow");
        let info = app.save_show(Some(&file)).unwrap();
        assert_eq!(info.name, "Mon concert");
        assert!(!info.dirty);
        app.new_show().unwrap();
        assert!(app.patch().unwrap().patch.fixtures.is_empty());
        let info = app.open_show(&file).unwrap();
        assert_eq!(info.name, "Mon concert");
        assert_eq!(app.patch().unwrap().patch.fixtures.len(), 4);
    }

    #[test]
    fn invalid_edit_changes_nothing() {
        let mut app = App::start(None).unwrap();
        let v = add(&mut app, 2, "grp-A");
        let mut f = v.patch.fixtures[0].clone();
        f.address = 511; // 3 canaux : dépasse 512
        assert!(app.update_fixture(f).is_err());
        assert_eq!(app.patch().unwrap().patch.fixtures[0].address, 1);
        let r = app.add_fixtures(AddFixtures {
            profile_id: "generic-rgb".into(),
            mode_name: None,
            count: 1,
            universe: 1,
            address: Some(511),
            group_id: None,
            name: None,
        });
        assert!(r.is_err());
        assert_eq!(app.patch().unwrap().patch.fixtures.len(), 2);
    }

    #[test]
    fn groups_and_delete_keep_patch_consistent() {
        let mut app = App::start(None).unwrap();
        let v = add(&mut app, 3, "grp-A");
        let id = v.patch.fixtures[0].id.clone();
        let v = app.set_fixture_groups(&id, &["grp-B".into(), "grp-C".into()]).unwrap();
        let in_group = |v: &PatchView, g: &str| v.patch.groups.iter().find(|x| x.id == g).unwrap().members.contains(&id);
        assert!(!in_group(&v, "grp-A") && in_group(&v, "grp-B") && in_group(&v, "grp-C"));
        let v = app.delete_fixtures(&[id.clone()]).unwrap();
        assert_eq!(v.patch.fixtures.len(), 2);
        assert!(v.patch.groups.iter().all(|g| !g.members.contains(&id)));
    }

    #[test]
    fn overlap_is_reported_not_refused() {
        let mut app = App::start(None).unwrap();
        add(&mut app, 1, "grp-A");
        let v = app
            .add_fixtures(AddFixtures {
                profile_id: "generic-rgbw".into(),
                mode_name: None,
                count: 1,
                universe: 1,
                address: Some(2),
                group_id: None,
                name: None,
            })
            .unwrap();
        assert_eq!(v.overlaps.len(), 1);
    }

    #[test]
    fn second_batch_in_same_row_does_not_overlap_on_plan() {
        let mut app = App::start(None).unwrap();
        add(&mut app, 3, "grp-C");
        let v = add(&mut app, 3, "grp-C");
        let mut xs: Vec<f32> = v.patch.fixtures.iter().map(|f| f.pos2d_x).collect();
        xs.sort_by(f32::total_cmp);
        assert!(xs.windows(2).all(|w| w[1] - w[0] > 0.05), "positions trop proches : {xs:?}");
        assert!(xs.iter().all(|&x| (0.0..=0.98).contains(&x)));
    }

    #[test]
    fn save_without_path_asks_for_one() {
        let mut app = App::start(None).unwrap();
        assert!(app.save_show(None).is_err());
    }

    #[test]
    fn opening_a_bad_file_keeps_current_show() {
        let mut app = App::start(None).unwrap();
        add(&mut app, 2, "grp-A");
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("x.lumashow");
        std::fs::write(&bad, b"rien").unwrap();
        assert!(app.open_show(&bad).is_err());
        assert_eq!(app.patch().unwrap().patch.fixtures.len(), 2);
    }

    #[test]
    fn usb_refuses_unknown_or_non_dmx_ports_and_keeps_output() {
        let mut app = App::start(None).unwrap();
        let e = app.connect_output(OutputChoice::Usb { port: "COM250".into(), usb: UsbKind::OpenDmx }).unwrap_err();
        assert!(e.contains("introuvable"), "{e}");
        // Tout port non FTDI présent sur la machine (ici COM3 = Intel AMT) est refusé sans être ouvert.
        for p in usb::list_ports().into_iter().filter(|p| !p.ftdi) {
            let e = app.connect_output(OutputChoice::Usb { port: p.name.clone(), usb: UsbKind::OpenDmx }).unwrap_err();
            assert!(e.contains("envoi refusé"), "{e}");
        }
        assert_eq!(app.output_state().current, OutputChoice::Simulation);
    }

    #[test]
    fn invalid_artnet_config_is_refused_before_any_socket() {
        let mut app = App::start(None).unwrap();
        let mut config = ArtNetConfig::default();
        config.routes.iter_mut().for_each(|r| r.enabled = false);
        assert!(app.connect_output(OutputChoice::Artnet { config }).is_err());
        assert!(app.artnet.is_none(), "aucun socket réseau ne doit avoir été ouvert");
        assert_eq!(app.output_state().current, OutputChoice::Simulation);
    }

    #[test]
    fn settings_are_remembered_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Luma").join("settings.json");
        let mut app = App::start(Some(path.clone())).unwrap();
        app.settings.last_usb = Some(("COM7".into(), UsbKind::EnttecPro));
        app.connect_output(OutputChoice::Simulation).unwrap();
        let back = Settings::load(&path);
        assert_eq!(back.last_usb, Some(("COM7".into(), UsbKind::EnttecPro)));
        assert_eq!(App::start(Some(path)).unwrap().output_state().settings, back);
        assert_eq!(Settings::load(&dir.path().join("absent.json")), Settings::default());
    }

    #[test]
    fn midi_without_controller_is_honest() {
        let mut app = App::start(None).unwrap();
        // Ici aucun APC n'est branché : rien ne doit être ouvert ni annoncé.
        if luma_midi::find_apc(&app.midi_ports().unwrap()).is_none() {
            assert!(app.midi_autoconnect().is_none());
            assert!(app.midi_status().is_none());
        }
        let e = app.midi_connect("APC mini mk2", "APC mini mk2").err();
        if luma_midi::find_apc(&app.midi_ports().unwrap()).is_none() {
            assert!(e.unwrap().contains("introuvable"));
            assert!(app.midi_status().is_none());
        }
    }
}
