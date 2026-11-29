//! Logique de l'application, indépendante de Tauri (testable) : show ouvert + moteur.
//! Chaque modification du patch passe par : validation → enregistrement dans le show → moteur.

use luma_dmx::Simulation;
use luma_engine::runtime::{self, EngineHandle};
#[cfg(test)]
use luma_engine::runtime::Snapshot;
use luma_engine::{Command, Engine};
use luma_model::{builtin_profiles, Fixture, Patch, Profile};
use luma_store::{new_id, ShowStore};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Arc;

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
}

impl App {
    /// Démarre avec un show vide et la sortie Simulation (la seule disponible en phase build).
    pub fn start() -> Result<Self, String> {
        let store = ShowStore::new("Nouveau show").map_err(|e| e.to_string())?;
        let mut engine = Engine::new();
        engine.apply(Command::SetPatch { patch: store.load_patch().map_err(|e| e.to_string())? }).map_err(|e| e.0)?;
        let (sim, _probe) = Simulation::new();
        Ok(Self { store, engine: Arc::new(runtime::spawn(engine, Box::new(sim), FPS)) })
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
        let mut app = App::start().unwrap();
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
        let mut app = App::start().unwrap();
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
        let mut app = App::start().unwrap();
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
        let mut app = App::start().unwrap();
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
        let mut app = App::start().unwrap();
        add(&mut app, 3, "grp-C");
        let v = add(&mut app, 3, "grp-C");
        let mut xs: Vec<f32> = v.patch.fixtures.iter().map(|f| f.pos2d_x).collect();
        xs.sort_by(f32::total_cmp);
        assert!(xs.windows(2).all(|w| w[1] - w[0] > 0.05), "positions trop proches : {xs:?}");
        assert!(xs.iter().all(|&x| (0.0..=0.98).contains(&x)));
    }

    #[test]
    fn save_without_path_asks_for_one() {
        let mut app = App::start().unwrap();
        assert!(app.save_show(None).is_err());
    }

    #[test]
    fn opening_a_bad_file_keeps_current_show() {
        let mut app = App::start().unwrap();
        add(&mut app, 2, "grp-A");
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("x.lumashow");
        std::fs::write(&bad, b"rien").unwrap();
        assert!(app.open_show(&bad).is_err());
        assert_eq!(app.patch().unwrap().patch.fixtures.len(), 2);
    }
}
