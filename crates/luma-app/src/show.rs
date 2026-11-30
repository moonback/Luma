//! Logique de l'application, indépendante de Tauri (testable) : show ouvert + moteur.
//! Chaque modification du patch passe par : validation → enregistrement dans le show → moteur.

use luma_dmx::artnet::{ArtNetConfig, ArtNetOutput, ArtNetService};
use luma_dmx::usb::{self, EnttecPro, OpenDmx, PortInfo, UsbKind};
use luma_dmx::{DmxOutput, Simulation};
use luma_midi::{ApcLink, MidiPorts, MidiStatus};
use luma_engine::runtime::{self, EngineHandle};
#[cfg(test)]
use luma_engine::runtime::Snapshot;
use crate::library::Library;
use crate::media::{self, PendingLoad, PlaylistEntry, Transport, TransportView};
use crate::timeline::{self as tl, GenOptions, Imported};
use luma_audio::analysis::{Analysis, Section};
use luma_audio::capture::{Capture, CaptureSource};
use luma_engine::timeline::RecTake;
use luma_midi::clock::ClockLink;
use luma_model::{AiSettings, LightMode, LiveMode, MediaKind, PlaylistItem, Sequence};
use std::collections::{HashMap, HashSet};
use luma_engine::{Command, Engine};
use luma_model::{factory_effects, Attr, Effect, Fixture, Group, MemBehavior, MemValue, Memory, PanTilt, Patch, Position, Profile};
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

/// Copie de récupération trouvée au démarrage (show non enregistré lors d'un arrêt brutal).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecoveryInfo {
    pub name: String,
    pub origin: Option<String>,
    /// Secondes depuis l'époque Unix.
    pub saved_at: u64,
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
    pub can_undo: bool,
    pub can_redo: bool,
}

/// Effets du show et affectation des boutons E1–E8.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct EffectsState {
    pub effects: Vec<Effect>,
    pub slots: Vec<Option<String>>,
}

/// Une ligne de l'assistant de nouveau patch.
#[derive(Deserialize, Clone, Debug)]
pub struct WizardRow {
    pub group_id: String,
    pub profile_id: String,
    pub mode_name: Option<String>,
    pub count: u16,
}

/// Annuler / rétablir : on garde au plus ce nombre d'états du patch.
const UNDO_DEPTH: usize = 100;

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

/// Mode Live du show (table show_settings, clé « live »).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct LiveConfig {
    pub mode: LiveMode,
    pub settings: AiSettings,
}

/// Source du mode Live (propre à la machine, pas enregistrée dans le show).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LiveSource {
    /// Son de l'ordinateur (loopback WASAPI).
    System,
    /// Micro ou entrée ligne.
    Input { name: String },
    /// MIDI Clock d'un logiciel DJ.
    MidiClock { port: String },
}

enum LiveInput {
    Audio(Capture),
    Clock(ClockLink),
}

#[derive(Serialize, Clone, Debug)]
pub struct LiveState {
    pub config: LiveConfig,
    pub source: Option<LiveSource>,
    /// Nom du périphérique ouvert.
    pub device: Option<String>,
    pub inputs: Vec<String>,
    pub midi_inputs: Vec<String>,
    pub error: Option<String>,
    /// Un média en mode IA pilote l'IA (le mode Live reprend à la fin du média).
    pub media_ai: bool,
}

/// Tout ce que l'éditeur de timeline affiche pour un média.
#[derive(Serialize, Clone, Debug)]
pub struct TimelineData {
    pub item: PlaylistItem,
    pub missing: bool,
    pub sequence: Option<Sequence>,
    pub memories: Vec<Memory>,
    pub positions: Vec<Position>,
    pub effects: Vec<Effect>,
}

/// Analyse d'un média vue par l'interface (la forme d'onde est réduite à 8 bits signés).
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct AnalysisView {
    /// "pending", "ready" ou "error".
    pub status: String,
    pub error: Option<String>,
    pub duration_ms: u64,
    pub bpm: Option<f32>,
    pub beats_ms: Vec<u64>,
    pub sections: Vec<Section>,
    /// min, max, min, max… par tranche de 10 ms (×127).
    pub peaks: Vec<i8>,
}

/// Un média à analyser hors du verrou de l'application.
#[derive(Debug, Clone)]
pub struct PendingAnalysis {
    pub item_id: String,
    pub path: PathBuf,
}

#[derive(Default)]
struct LightSync {
    /// (média, mode, version) déjà appliqué au moteur.
    key: Option<(String, LightMode, u64)>,
    /// Un média en mode IA alimente l'IA avec sa pré-analyse.
    media_ai: bool,
    last_ms: Option<u64>,
}

pub struct App {
    store: ShowStore,
    engine: Arc<EngineHandle>,
    current: OutputChoice,
    settings: Settings,
    settings_path: Option<PathBuf>,
    artnet: Option<Arc<ArtNetService>>,
    midi: Option<ApcLink>,
    recovery_dir: Option<PathBuf>,
    /// Une copie attend la décision de l'utilisateur : pas d'autosave tant qu'elle n'est pas traitée.
    recovery_pending: bool,
    library: Library,
    /// shortcut: un état = le patch entier (quelques Ko) plutôt qu'un EditOp par modification ; suffisant pour quelques centaines de projecteurs.
    transport: Transport,
    /// Durées mesurées à la lecture (id de ligne → ms), sans marquer le show comme modifié.
    durations: std::collections::HashMap<String, u64>,
    undo: Vec<Patch>,
    redo: Vec<Patch>,
    /// Analyses des médias (id de ligne → analyse), recalculées à chaque session.
    /// shortcut: cache en mémoire, pas encore dans la table media_analysis ; à y écrire si l'analyse au lancement gêne.
    analyses: HashMap<String, Arc<Analysis>>,
    analyzing: HashSet<String>,
    analysis_errors: HashMap<String, String>,
    light: LightSync,
    /// Incrémentée à chaque modification de la playlist ou d'une séquence : la lumière du média se recale.
    light_version: u64,
    live: Option<LiveInput>,
    live_source: Option<LiveSource>,
    live_error: Option<String>,
    last_take: Option<u32>,
}

impl App {
    /// Démarre avec un show vide, toujours sur la Simulation : aucune sortie physique n'est ouverte
    /// au lancement. Les réglages mémorisés pré-remplissent l'écran Sortie DMX.
    pub fn start(settings_path: Option<PathBuf>) -> Result<Self, String> {
        let store = ShowStore::new("Nouveau show").map_err(|e| e.to_string())?;
        let mut engine = Engine::new();
        for cmd in show_commands(&store)? {
            engine.apply(cmd).map_err(|e| e.0)?;
        }
        let (sim, _probe) = Simulation::new();
        let settings = settings_path.as_deref().map(Settings::load).unwrap_or_default();
        let library = Library::open(settings_path.as_deref().and_then(Path::parent).map(|d| d.join("library")));
        // La position du lecteur audio est l'horloge maître de la timeline.
        let transport = Transport::new();
        let clock = transport.player.clock();
        Ok(Self {
            library,
            transport,
            durations: Default::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            analyses: HashMap::new(),
            analyzing: HashSet::new(),
            analysis_errors: HashMap::new(),
            light: LightSync::default(),
            light_version: 0,
            live: None,
            live_source: None,
            live_error: None,
            last_take: None,
            store,
            engine: Arc::new(runtime::spawn_with_clock(engine, Box::new(sim), FPS, clock)),
            current: OutputChoice::Simulation,
            settings,
            settings_path,
            artnet: None,
            midi: None,
            recovery_dir: None,
            recovery_pending: false,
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

    /// Active la sauvegarde automatique dans ce dossier (copie + métadonnées).
    pub fn with_recovery(mut self, dir: PathBuf) -> Self {
        self.recovery_dir = Some(dir);
        self.recovery_pending = self.recovery_check().is_some();
        self
    }

    fn recovery_files(&self) -> Option<(PathBuf, PathBuf)> {
        let d = self.recovery_dir.as_ref()?;
        Some((d.join("current.lumashow"), d.join("current.json")))
    }

    /// Copie le show s'il a des modifications non enregistrées. Renvoie true si une copie a été écrite.
    pub fn autosave(&mut self) -> Result<bool, String> {
        if self.recovery_pending || !self.store.is_dirty() {
            return Ok(false);
        }
        let Some((copy, meta)) = self.recovery_files() else { return Ok(false) };
        self.store.write_copy(&copy).map_err(|e| e.to_string())?;
        let info = RecoveryInfo {
            name: self.store.name().unwrap_or_default(),
            origin: self.store.path().map(|p| p.display().to_string()),
            saved_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        };
        let tmp = meta.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &meta).map_err(|e| e.to_string())?;
        Ok(true)
    }

    pub fn recovery_check(&self) -> Option<RecoveryInfo> {
        let (copy, meta) = self.recovery_files()?;
        if !copy.exists() {
            return None;
        }
        serde_json::from_slice(&std::fs::read(meta).ok()?).ok()
    }

    pub fn recovery_restore(&mut self) -> Result<ShowInfo, String> {
        let info = self.recovery_check().ok_or("aucune copie de récupération")?;
        let (copy, _) = self.recovery_files().ok_or("récupération désactivée")?;
        self.store = ShowStore::open_recovered(&copy, info.origin.map(PathBuf::from)).map_err(|e| e.to_string())?;
        self.recovery_pending = false;
        self.reload_engine()?;
        self.undo.clear();
        self.redo.clear();
        Ok(self.info())
    }

    pub fn recovery_discard(&mut self) {
        if let Some((copy, meta)) = self.recovery_files() {
            let _ = std::fs::remove_file(copy);
            let _ = std::fs::remove_file(meta);
        }
        self.recovery_pending = false;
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
        // Ce qui appartient au show passe par check → show → moteur → autosave, jamais en direct.
        if matches!(
            cmd,
            Command::SetPatch { .. }
                | Command::SetMemories { .. }
                | Command::SetEffects { .. }
                | Command::SetPositions { .. }
                | Command::SetSequence { .. }
                | Command::LiveSet { .. }
                | Command::AudioFeatures { .. }
                | Command::SeqRecStart { .. }
                | Command::SeqRecStop
        ) {
            return Err("cette donnée du show se modifie par ses propres commandes".into());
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

    // ---------- Playlist et transport (lot 10) ----------

    pub fn playlist(&self) -> Result<Vec<PlaylistEntry>, String> {
        let show = self.store.path();
        Ok(self
            .store
            .load_playlist()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|mut item| {
                if item.duration_ms.is_none() {
                    item.duration_ms = self.durations.get(&item.id).copied(); // durée mesurée à la lecture
                }
                let missing = item.kind == MediaKind::Audio && media::resolve(&item, show).is_none();
                PlaylistEntry { item, missing }
            })
            .collect())
    }

    fn items(&self) -> Result<Vec<PlaylistItem>, String> {
        self.store.load_playlist().map_err(|e| e.to_string())
    }

    fn commit_playlist(&mut self, items: Vec<PlaylistItem>) -> Result<Vec<PlaylistEntry>, String> {
        self.store.save_playlist(&items).map_err(|e| e.to_string())?;
        self.light_version += 1;
        self.autosave_logged();
        self.playlist()
    }

    /// Ajoute des fichiers audio en fin de playlist. Les fichiers d'un autre type sont refusés, sans rien ajouter.
    pub fn playlist_add(&mut self, paths: &[PathBuf]) -> Result<Vec<PlaylistEntry>, String> {
        let mut items = self.items()?;
        let show = self.store.path().map(Path::to_path_buf);
        for p in paths {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if !media::AUDIO_EXTENSIONS.contains(&ext.as_str()) {
                return Err(format!("{} : format non pris en charge (MP3, WAV, FLAC, OGG, M4A/AAC)", p.display()));
            }
            items.push(PlaylistItem {
                id: new_id("media"),
                kind: MediaKind::Audio,
                title: p.file_stem().map(|s| s.to_string_lossy().chars().take(80).collect()).unwrap_or_default(),
                path_rel: media::rel_path(p, show.as_deref()),
                path_abs: Some(p.display().to_string()),
                duration_ms: None,
                volume: 100,
                looped: false,
                fade_in_ms: 0,
                fade_out_ms: 0,
                light_mode: LightMode::Manual,
                ai_settings: None,
            });
        }
        self.commit_playlist(items)
    }

    /// Pause à durée fixe, ou indéfinie (`None`) : la suite attend « Lecture ».
    pub fn playlist_add_pause(&mut self, duration_ms: Option<u64>) -> Result<Vec<PlaylistEntry>, String> {
        let mut items = self.items()?;
        let title = match duration_ms {
            Some(ms) => format!("Pause {} s", ms / 1000),
            None => "Pause (attend Continuer)".into(),
        };
        items.push(PlaylistItem { id: new_id("pause"), kind: MediaKind::Pause, title, path_rel: None, path_abs: None, duration_ms, volume: 100, looped: false, fade_in_ms: 0, fade_out_ms: 0, light_mode: LightMode::Manual, ai_settings: None });
        self.commit_playlist(items)
    }

    /// Titre, volume, boucle, fondus, durée de pause. Le fichier se change par « Localiser ».
    pub fn playlist_update(&mut self, item: PlaylistItem) -> Result<Vec<PlaylistEntry>, String> {
        let mut items = self.items()?;
        let slot = items.iter_mut().find(|i| i.id == item.id).ok_or("ligne de playlist introuvable")?;
        let title = item.title.trim();
        *slot = PlaylistItem {
            title: if title.is_empty() { slot.title.clone() } else { title.chars().take(80).collect() },
            kind: slot.kind,
            path_rel: slot.path_rel.clone(),
            path_abs: slot.path_abs.clone(),
            duration_ms: if slot.kind == MediaKind::Pause { item.duration_ms } else { slot.duration_ms },
            ..item
        };
        slot.check()?;
        if self.transport.view().item_id.as_deref() == Some(slot.id.as_str()) && slot.kind == MediaKind::Audio {
            self.transport.player.deck().set_volume(slot.volume as f32 / 100.0); // le volume suit en direct
        }
        self.commit_playlist(items)
    }

    pub fn playlist_delete(&mut self, id: &str) -> Result<Vec<PlaylistEntry>, String> {
        let mut items = self.items()?;
        let n = items.len();
        items.retain(|i| i.id != id);
        if items.len() == n {
            return Err("ligne de playlist introuvable".into());
        }
        if self.transport.view().item_id.as_deref() == Some(id) {
            self.transport.stop();
        }
        self.commit_playlist(items)
    }

    /// Déplace une ligne à la position `to` (0 = en tête).
    pub fn playlist_move(&mut self, id: &str, to: usize) -> Result<Vec<PlaylistEntry>, String> {
        let mut items = self.items()?;
        let from = items.iter().position(|i| i.id == id).ok_or("ligne de playlist introuvable")?;
        let it = items.remove(from);
        items.insert(to.min(items.len()), it);
        self.transport.stop(); // les numéros de ligne changent : on repart d'un état clair
        self.commit_playlist(items)
    }

    /// Nouveau fichier pour un média introuvable (déplacé ou renommé).
    pub fn playlist_locate(&mut self, id: &str, path: &Path) -> Result<Vec<PlaylistEntry>, String> {
        if !path.is_file() {
            return Err(format!("{} : fichier introuvable", path.display()));
        }
        let mut items = self.items()?;
        let show = self.store.path().map(Path::to_path_buf);
        let it = items.iter_mut().find(|i| i.id == id).ok_or("ligne de playlist introuvable")?;
        it.path_abs = Some(path.display().to_string());
        it.path_rel = media::rel_path(path, show.as_deref());
        self.commit_playlist(items)
    }

    pub fn transport(&self) -> TransportView {
        self.transport.view()
    }

    /// Va à la ligne `index` (lecture immédiate). Renvoie le décodage à faire hors verrou.
    pub fn transport_go(&mut self, index: usize) -> Result<Option<PendingLoad>, String> {
        let items = self.items()?;
        let show = self.store.path().map(Path::to_path_buf);
        self.transport.go_to(&items, index, show.as_deref())
    }

    pub fn transport_step(&mut self, delta: i64) -> Result<Option<PendingLoad>, String> {
        let i = self.transport.index().map_or(0, |i| (i as i64 + delta).max(0) as usize);
        self.transport_go(i)
    }

    pub fn transport_toggle(&mut self) -> Result<Option<PendingLoad>, String> {
        let items = self.items()?;
        let show = self.store.path().map(Path::to_path_buf);
        self.transport.toggle(&items, show.as_deref())
    }

    pub fn transport_tick(&mut self) -> Result<Option<PendingLoad>, String> {
        let items = self.items()?;
        let show = self.store.path().map(Path::to_path_buf);
        self.transport.tick(&items, show.as_deref())
    }

    pub fn transport_loaded(&mut self, p: &PendingLoad, track: Result<luma_audio::Track, String>) {
        if let Some(ms) = self.transport.loaded(p, track) {
            self.durations.insert(p.item_id.clone(), ms);
        }
    }

    pub fn transport_stop(&mut self) {
        self.transport.stop();
    }

    pub fn transport_seek(&mut self, ms: u64) {
        self.transport.player.deck().seek_ms(ms);
    }

    pub fn transport_master(&mut self, value: u8) {
        self.transport.player.deck().set_master(value.min(100) as f32 / 100.0);
    }

    pub fn transport_error(&mut self, e: String) {
        self.transport.set_error(e);
    }

    fn reload_engine(&mut self) -> Result<(), String> {
        self.transport.stop(); // un autre show : sa propre playlist
        self.durations.clear();
        self.analyses.clear();
        self.analysis_errors.clear();
        self.light = LightSync::default();
        self.light_version += 1;
        let cmds = show_commands(&self.store)?;
        self.engine.send(Command::Clear).map_err(|e| e.0)?;
        for cmd in cmds {
            self.engine.send(cmd).map_err(|e| e.0)?;
        }
        Ok(())
    }

    fn autosave_logged(&mut self) {
        if let Err(e) = self.autosave() {
            eprintln!("[luma] sauvegarde automatique impossible : {e}");
        }
    }

    // ---------- Timeline et REC Lumière (lot 11) ----------

    fn item(&self, item_id: &str) -> Result<PlaylistItem, String> {
        self.items()?.into_iter().find(|i| i.id == item_id && i.kind == MediaKind::Audio).ok_or_else(|| "média introuvable dans la playlist".to_string())
    }

    pub fn timeline(&self, item_id: &str) -> Result<TimelineData, String> {
        let item = self.item(item_id)?;
        let missing = media::resolve(&item, self.store.path()).is_none();
        Ok(TimelineData {
            missing,
            sequence: self.store.load_sequence(item_id).map_err(|e| e.to_string())?,
            memories: self.memories()?,
            positions: self.positions()?,
            effects: self.effects()?.effects,
            item,
        })
    }

    /// Enregistre (ou supprime, `None`) la séquence du média. Une séquence enregistrée passe le média
    /// en mode « Séquence » : elle se joue à la lecture.
    pub fn sequence_save(&mut self, item_id: &str, seq: Option<Sequence>) -> Result<Option<Sequence>, String> {
        let mut items = self.items()?;
        let it = items.iter_mut().find(|i| i.id == item_id && i.kind == MediaKind::Audio).ok_or("média introuvable dans la playlist")?;
        let seq = seq.map(|mut s| {
            s.item_id = item_id.into();
            s
        });
        if let Some(s) = &seq {
            s.check()?;
            if s.tracks.iter().any(|t| !t.blocks.is_empty()) {
                it.light_mode = LightMode::Sequence;
            }
        } else if it.light_mode == LightMode::Sequence {
            it.light_mode = LightMode::Manual;
        }
        self.store.save_sequence(item_id, seq.as_ref()).map_err(|e| e.to_string())?;
        self.store.save_playlist(&items).map_err(|e| e.to_string())?;
        self.light_version += 1;
        self.autosave_logged();
        self.store.load_sequence(item_id).map_err(|e| e.to_string())
    }

    pub fn sequence_export(&self, item_id: &str, path: &Path) -> Result<(), String> {
        let seq = self.store.load_sequence(item_id).map_err(|e| e.to_string())?.ok_or("ce média n'a pas encore de séquence")?;
        let tmp = path.with_extension("lumaseq.tmp");
        std::fs::write(&tmp, tl::export_json(&seq)?).map_err(|e| format!("{} : {e}", path.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{} : {e}", path.display()))
    }

    /// Remplace la séquence du média par celle du fichier (références absentes du show écartées).
    pub fn sequence_import(&mut self, item_id: &str, path: &Path) -> Result<Imported, String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("{} : {e}", path.display()))?;
        if meta.len() > 32 * 1024 * 1024 {
            return Err("fichier de séquence trop gros (32 Mo au plus)".into());
        }
        let raw = std::fs::read_to_string(path).map_err(|e| format!("{} : {e}", path.display()))?;
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let mems: Vec<String> = self.memories()?.into_iter().map(|m| m.id).collect();
        let pos: Vec<String> = self.positions()?.into_iter().map(|p| p.id).collect();
        let mut got = tl::import_json(&raw, item_id, &patch, &mems, &pos, &self.effects()?.effects)?;
        got.sequence = self.sequence_save(item_id, Some(got.sequence))?.ok_or("séquence vide")?;
        Ok(got)
    }

    /// Première séquence générée à partir de l'analyse (non enregistrée : l'éditeur l'applique, annulable).
    pub fn sequence_generate(&self, item_id: &str, opts: &GenOptions) -> Result<Sequence, String> {
        let a = self.analyses.get(item_id).ok_or("analyse du morceau en cours : réessayez dans un instant")?;
        let palette = self.live_config()?.settings.palette;
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        if let Some(g) = opts.groups.iter().find(|g| !patch.groups.iter().any(|x| &x.id == *g)) {
            return Err(format!("groupe inconnu : {g}"));
        }
        tl::generate(item_id, a, opts, &palette, &self.effects()?.effects)
    }

    /// Analyse du média : prête, en cours, ou à lancer (renvoie alors le travail à faire hors verrou).
    pub fn analysis_request(&mut self, item_id: &str) -> Result<(AnalysisView, Option<PendingAnalysis>), String> {
        if !self.analyses.contains_key(item_id) && !self.analyzing.contains(item_id) && !self.analysis_errors.contains_key(item_id) {
            let item = self.item(item_id)?;
            let path = media::resolve(&item, self.store.path()).ok_or_else(|| format!("« {} » : fichier introuvable, utilisez « Localiser »", item.title))?;
            self.analyzing.insert(item_id.into());
            return Ok((self.analysis_view(item_id), Some(PendingAnalysis { item_id: item_id.into(), path })));
        }
        Ok((self.analysis_view(item_id), None))
    }

    /// Relance une analyse en erreur (fichier relocalisé, par exemple).
    pub fn analysis_retry(&mut self, item_id: &str) -> Result<(AnalysisView, Option<PendingAnalysis>), String> {
        self.analysis_errors.remove(item_id);
        self.analysis_request(item_id)
    }

    pub fn analysis_done(&mut self, item_id: &str, r: Result<Analysis, String>) {
        self.analyzing.remove(item_id);
        match r {
            Ok(a) => {
                self.durations.insert(item_id.into(), a.duration_ms);
                self.analyses.insert(item_id.into(), Arc::new(a));
            }
            Err(e) => {
                self.analysis_errors.insert(item_id.into(), e);
            }
        }
    }

    pub fn analysis_view(&self, item_id: &str) -> AnalysisView {
        let empty = |status: &str, error: Option<String>| AnalysisView { status: status.into(), error, duration_ms: 0, bpm: None, beats_ms: vec![], sections: vec![], peaks: vec![] };
        if let Some(e) = self.analysis_errors.get(item_id) {
            return empty("error", Some(e.clone()));
        }
        let Some(a) = self.analyses.get(item_id) else { return empty("pending", None) };
        let q = |x: f32| (x.clamp(-1.0, 1.0) * 127.0).round() as i8;
        AnalysisView {
            status: "ready".into(),
            error: None,
            duration_ms: a.duration_ms,
            bpm: a.bpm,
            beats_ms: a.beats_ms.clone(),
            sections: a.sections.clone(),
            peaks: a.waveform.iter().flat_map(|&(lo, hi)| [q(lo), q(hi)]).collect(),
        }
    }

    /// Lance une passe REC : le média doit être celui du lecteur.
    pub fn rec_start(&mut self, item_id: &str, groups: Vec<String>, effects: bool, overwrite: bool) -> Result<(), String> {
        let t = self.transport.view();
        if t.item_id.as_deref() != Some(item_id) || t.duration_ms == 0 {
            return Err("lancez d'abord la lecture de ce média : le REC suit sa position".into());
        }
        self.last_take = self.engine.snapshot().take.as_ref().map(|t| t.id);
        self.engine.send(Command::SeqRecStart { groups, effects, overwrite }).map_err(|e| e.0)
    }

    /// Arrête la passe ; l'appelant attend la prise (`take_after`) sans tenir le verrou.
    pub fn rec_stop(&mut self) -> Result<(Arc<luma_engine::runtime::EngineHandle>, Option<u32>), String> {
        if self.engine.snapshot().rec.is_none() {
            return Err("aucun enregistrement en cours".into());
        }
        self.engine.send(Command::SeqRecStop).map_err(|e| e.0)?;
        Ok((self.engine.clone(), self.last_take))
    }

    /// Ajoute la prise à la séquence du média et l'enregistre.
    pub fn rec_merge(&mut self, item_id: &str, take: &RecTake) -> Result<Option<Sequence>, String> {
        let seq = self.store.load_sequence(item_id).map_err(|e| e.to_string())?;
        let merged = tl::merge_take(seq, item_id, take)?;
        self.sequence_save(item_id, Some(merged))
    }

    // ---------- IA lumière et mode Live (lot 12) ----------

    fn live_config(&self) -> Result<LiveConfig, String> {
        Ok(self.store.setting("live").map_err(|e| e.to_string())?.unwrap_or_default())
    }

    pub fn live_state(&self) -> Result<LiveState, String> {
        self.live_view(true)
    }

    /// `devices` : relire les entrées audio et MIDI (lent) ; sinon listes vides, l'interface garde les siennes.
    fn live_view(&self, devices: bool) -> Result<LiveState, String> {
        let device = match &self.live {
            Some(LiveInput::Audio(c)) => Some(c.device.clone()),
            Some(LiveInput::Clock(c)) => Some(c.port.clone()),
            None => None,
        };
        let capture_error = match &self.live {
            Some(LiveInput::Audio(c)) => c.error(),
            _ => None,
        };
        Ok(LiveState {
            config: self.live_config()?,
            source: self.live_source.clone(),
            device,
            inputs: if devices { luma_audio::capture::input_devices() } else { vec![] },
            midi_inputs: if devices { luma_midi::list_ports().map(|p| p.inputs).unwrap_or_default() } else { vec![] },
            error: capture_error.or_else(|| self.live_error.clone()),
            media_ai: self.light.media_ai,
        })
    }

    /// Mode et réglages Live (enregistrés dans le show). Un média en mode IA garde la main jusqu'à sa fin.
    pub fn live_set(&mut self, config: LiveConfig) -> Result<LiveState, String> {
        config.settings.check()?;
        self.store.set_setting("live", &config).map_err(|e| e.to_string())?;
        if !self.light.media_ai {
            self.engine.send(Command::LiveSet { mode: config.mode, settings: config.settings }).map_err(|e| e.0)?;
        }
        self.autosave_logged();
        self.live_view(false)
    }

    /// Ouvre la source du mode Live (ou la ferme : `None`). L'ancienne source est d'abord libérée.
    pub fn live_source(&mut self, source: Option<LiveSource>) -> Result<LiveState, String> {
        self.live = None;
        self.live_source = None;
        self.live_error = None;
        self.light.key = None; // un média en mode IA se recale (la source Live a priorité)
        if let Some(src) = source {
            let engine = self.engine.clone();
            let sink = move |f| {
                let _ = engine.send(Command::AudioFeatures { features: f });
            };
            let opened = match &src {
                LiveSource::System => Capture::start(&CaptureSource::System, sink).map(LiveInput::Audio),
                LiveSource::Input { name } => Capture::start(&CaptureSource::Input { name: name.clone() }, sink).map(LiveInput::Audio),
                LiveSource::MidiClock { port } => ClockLink::connect(port, sink).map(LiveInput::Clock),
            };
            match opened {
                Ok(input) => {
                    self.live = Some(input);
                    self.live_source = Some(src);
                }
                Err(e) => {
                    self.live_error = Some(e.clone());
                    return Err(e);
                }
            }
        }
        self.live_state()
    }

    /// Plafond d'intensité de l'IA pour un groupe (0..=100).
    pub fn group_set_max(&mut self, id: &str, level: u8) -> Result<PatchView, String> {
        if level > 100 {
            return Err("plafond hors de 0 à 100".into());
        }
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        patch.groups.iter_mut().find(|g| g.id == id).ok_or("groupe inconnu")?.max_level = level;
        self.commit(patch)
    }

    /// Appelé ~20 fois par seconde : la lumière suit le média en cours (séquence, IA par média).
    /// Renvoie l'analyse à lancer hors verrou si un média en mode IA n'est pas encore analysé.
    pub fn light_tick(&mut self) -> Result<Option<PendingAnalysis>, String> {
        let view = self.transport.view();
        let items = self.items()?;
        let item = view.item_id.as_ref().and_then(|id| items.iter().find(|i| &i.id == id));
        let key = item.map(|i| (i.id.clone(), i.light_mode, self.light_version));
        if key != self.light.key {
            self.light.key = key;
            let seq = match item {
                Some(i) if i.light_mode == LightMode::Sequence => self.store.load_sequence(&i.id).map_err(|e| e.to_string())?,
                _ => None,
            };
            self.engine.send(Command::SetSequence { sequence: seq }).map_err(|e| e.0)?;
            let media_ai = item.filter(|i| i.light_mode == LightMode::Ai && self.live.is_none());
            match media_ai {
                Some(i) => {
                    let settings = match &i.ai_settings {
                        Some(s) => s.clone(),
                        None => self.live_config()?.settings,
                    };
                    self.engine.send(Command::LiveSet { mode: LiveMode::Musical, settings }).map_err(|e| e.0)?;
                    self.light.media_ai = true;
                }
                None if self.light.media_ai => {
                    self.light.media_ai = false;
                    let live = self.live_config()?;
                    self.engine.send(Command::LiveSet { mode: live.mode, settings: live.settings }).map_err(|e| e.0)?;
                }
                None => {}
            }
            self.light.last_ms = None;
        }
        if !self.light.media_ai {
            return Ok(None);
        }
        let Some(id) = view.item_id else { return Ok(None) };
        match self.analyses.get(&id) {
            Some(a) => {
                let ms = view.position_ms;
                if view.playing {
                    let prev = self.light.last_ms.unwrap_or(ms);
                    self.engine.send(Command::AudioFeatures { features: a.features_at(ms, prev) }).map_err(|e| e.0)?;
                }
                self.light.last_ms = Some(ms);
                Ok(None)
            }
            None => Ok(self.analysis_request(&id).ok().and_then(|(_, job)| job)),
        }
    }


    // ---------- Effets et positions (lot 8) ----------

    pub fn effects(&self) -> Result<EffectsState, String> {
        let (effects, slots) = self.store.load_effects().map_err(|e| e.to_string())?;
        Ok(EffectsState { effects, slots })
    }

    fn commit_effects(&mut self, effects: Vec<Effect>, slots: Vec<Option<String>>) -> Result<EffectsState, String> {
        let cmd = Command::SetEffects { effects: effects.clone(), slots: slots.clone() };
        cmd.check().map_err(|e| e.0)?;
        if let Some(dup) = effects.iter().enumerate().find(|(i, e)| effects[..*i].iter().any(|o| o.name == e.name)) {
            return Err(format!("un effet s'appelle déjà « {} »", dup.1.name));
        }
        self.store.save_effects(&effects, &slots).map_err(|e| e.to_string())?;
        self.engine.send(cmd).map_err(|e| e.0)?;
        self.autosave_logged();
        self.effects()
    }

    /// Crée ou remplace un effet (même id). Un effet d'usine modifié reste restaurable.
    pub fn save_effect(&mut self, mut effect: Effect) -> Result<EffectsState, String> {
        let EffectsState { mut effects, slots } = self.effects()?;
        effect.name = effect.name.trim().chars().take(40).collect();
        if effect.id.is_empty() {
            effect.id = new_id("fx");
        }
        match effects.iter_mut().find(|e| e.id == effect.id) {
            Some(e) => *e = effect,
            None => effects.push(effect),
        }
        self.commit_effects(effects, slots)
    }

    pub fn delete_effect(&mut self, id: &str) -> Result<EffectsState, String> {
        let EffectsState { mut effects, mut slots } = self.effects()?;
        effects.retain(|e| e.id != id);
        slots.iter_mut().filter(|s| s.as_deref() == Some(id)).for_each(|s| *s = None);
        self.commit_effects(effects, slots)
    }

    pub fn set_effect_slot(&mut self, slot: u8, effect_id: Option<String>) -> Result<EffectsState, String> {
        if !(1..=8).contains(&slot) {
            return Err("bouton d'effet hors de E1 à E8".into());
        }
        let EffectsState { effects, mut slots } = self.effects()?;
        slots[slot as usize - 1] = effect_id;
        self.commit_effects(effects, slots)
    }

    /// Remet les effets d'usine dans leur état d'origine (et sur un bouton vide s'ils n'en ont plus).
    /// Les effets personnels ne sont pas touchés.
    pub fn restore_factory_effects(&mut self) -> Result<EffectsState, String> {
        let EffectsState { mut effects, mut slots } = self.effects()?;
        let factory = factory_effects();
        for f in &factory {
            // Un effet personnel homonyme cède la place (le nom est unique dans le show).
            effects.retain(|e| e.id != f.id && e.name != f.name);
            effects.push(f.clone());
        }
        slots.iter_mut().filter(|s| s.as_ref().is_some_and(|id| !effects.iter().any(|e| &e.id == id))).for_each(|s| *s = None);
        for f in &factory {
            if !slots.iter().any(|s| s.as_deref() == Some(f.id.as_str()))
                && let Some(free) = slots.iter_mut().find(|s| s.is_none())
            {
                *free = Some(f.id.clone());
            }
        }
        self.commit_effects(effects, slots)
    }

    pub fn positions(&self) -> Result<Vec<Position>, String> {
        self.store.load_positions().map_err(|e| e.to_string())
    }

    fn commit_positions(&mut self, positions: Vec<Position>) -> Result<Vec<Position>, String> {
        let cmd = Command::SetPositions { positions: positions.clone() };
        cmd.check().map_err(|e| e.0)?;
        self.store.save_positions(&positions).map_err(|e| e.to_string())?;
        self.engine.send(cmd).map_err(|e| e.0)?;
        self.autosave_logged();
        self.positions()
    }

    /// Enregistre la position actuelle (pad XY + effets) des projecteurs donnés ; vide = toutes les lyres.
    pub fn record_position(&mut self, name: &str, fixtures: &[String]) -> Result<Vec<Position>, String> {
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let movers: Vec<&str> = patch
            .fixtures
            .iter()
            .filter(|f| fixtures.is_empty() || fixtures.contains(&f.id))
            .filter(|f| patch.profile(&f.profile_id).and_then(|p| p.mode(&f.mode_name)).is_some_and(|m| m.channels.iter().any(|c| matches!(c.attr, Attr::Pan | Attr::Tilt))))
            .map(|f| f.id.as_str())
            .collect();
        if movers.is_empty() {
            return Err("aucune lyre (canal pan ou tilt) dans la sélection".into());
        }
        let snap = self.engine.snapshot();
        let values = snap.fixtures.iter().filter(|v| movers.contains(&v.id.as_str())).map(|v| (v.id.clone(), PanTilt { pan: v.pan, tilt: v.tilt })).collect();
        let mut all = self.positions()?;
        let name = name.trim();
        let name = if name.is_empty() { format!("Position {}", all.len() + 1) } else { name.chars().take(40).collect() };
        all.push(Position { id: new_id("pos"), name, values });
        self.commit_positions(all)
    }

    pub fn delete_position(&mut self, id: &str) -> Result<Vec<Position>, String> {
        let mut all = self.positions()?;
        all.retain(|p| p.id != id);
        self.commit_positions(all)
    }

    pub fn memories(&self) -> Result<Vec<Memory>, String> {
        self.store.load_memories().map_err(|e| e.to_string())
    }

    fn commit_memories(&mut self, memories: Vec<Memory>) -> Result<Vec<Memory>, String> {
        Command::SetMemories { memories: memories.clone() }.check().map_err(|e| e.0)?;
        self.store.save_memories(&memories).map_err(|e| e.to_string())?;
        self.engine.send(Command::SetMemories { memories }).map_err(|e| e.0)?;
        if let Err(e) = self.autosave() {
            eprintln!("[luma] sauvegarde automatique impossible : {e}");
        }
        self.memories()
    }

    /// Enregistre l'état courant de la scène sur un pad mémoire : chaque projecteur allumé y entre
    /// avec sa couleur et son niveau ; les projecteurs éteints n'y figurent pas (mémoire partielle).
    /// Une mémoire existante est remplacée en gardant son nom, son comportement et son fondu.
    pub fn record_memory(&mut self, page: u8, col: u8, row: u8) -> Result<Vec<Memory>, String> {
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        if luma_engine::column_role(&patch, page, col) != luma_engine::ColumnRole::Memory {
            return Err("ce pad appartient à un groupe : enregistrez sur une colonne de mémoires".into());
        }
        let snap = self.engine.snapshot();
        let values: std::collections::BTreeMap<String, MemValue> = snap
            .fixtures
            .iter()
            .filter(|f| f.intensity > 0.004)
            .map(|f| (f.id.clone(), MemValue { color: Some(f.color), level: Some((f.intensity * 100.0).round().clamp(1.0, 100.0) as u8) }))
            .collect();
        if values.is_empty() {
            return Err("rien n'est allumé : réglez une ambiance avant d'enregistrer".into());
        }
        let mut all = self.memories()?;
        match all.iter_mut().find(|m| (m.page, m.col, m.row) == (page, col, row)) {
            Some(m) => m.values = values,
            None => all.push(Memory {
                id: new_id("mem"),
                page,
                col,
                row,
                name: format!("Mémoire {col}.{row}"),
                fade_ms: 0,
                behavior: MemBehavior::Toggle,
                pad_color: None,
                values,
            }),
        }
        self.commit_memories(all)
    }

    pub fn update_memory(&mut self, page: u8, col: u8, row: u8, name: Option<String>, behavior: Option<MemBehavior>, fade_ms: Option<u32>) -> Result<Vec<Memory>, String> {
        let mut all = self.memories()?;
        let m = all.iter_mut().find(|m| (m.page, m.col, m.row) == (page, col, row)).ok_or("mémoire introuvable")?;
        if let Some(n) = name.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()) {
            m.name = n.chars().take(40).collect();
        }
        if let Some(b) = behavior {
            m.behavior = b;
        }
        if let Some(f) = fade_ms {
            if f > 60_000 {
                return Err("fondu limité à 60 s".into());
            }
            m.fade_ms = f;
        }
        self.commit_memories(all)
    }

    /// Couleur du pad choisie à la main ; `None` = couleur déduite du contenu.
    pub fn set_memory_color(&mut self, page: u8, col: u8, row: u8, color: Option<luma_model::Rgb>) -> Result<Vec<Memory>, String> {
        let mut all = self.memories()?;
        all.iter_mut().find(|m| (m.page, m.col, m.row) == (page, col, row)).ok_or("mémoire introuvable")?.pad_color = color;
        self.commit_memories(all)
    }

    /// Déplace une mémoire vers un pad mémoire vide (même page ou une autre).
    /// Une mémoire allumée s'éteint en changeant de pad.
    pub fn move_memory(&mut self, from: (u8, u8, u8), to: (u8, u8, u8)) -> Result<Vec<Memory>, String> {
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        if luma_engine::column_role(&patch, to.0, to.1) != luma_engine::ColumnRole::Memory {
            return Err("ce pad appartient à un groupe : choisissez une colonne de mémoires".into());
        }
        let mut all = self.memories()?;
        if all.iter().any(|m| (m.page, m.col, m.row) == to) {
            return Err("ce pad contient déjà une mémoire".into());
        }
        let m = all.iter_mut().find(|m| (m.page, m.col, m.row) == from).ok_or("mémoire introuvable")?;
        (m.page, m.col, m.row) = to;
        self.commit_memories(all)
    }

    pub fn delete_memory(&mut self, page: u8, col: u8, row: u8) -> Result<Vec<Memory>, String> {
        let mut all = self.memories()?;
        let before = all.len();
        all.retain(|m| (m.page, m.col, m.row) != (page, col, row));
        if all.len() == before {
            return Err("mémoire introuvable".into());
        }
        self.commit_memories(all)
    }

    pub fn new_show(&mut self) -> Result<ShowInfo, String> {
        self.store = ShowStore::new("Nouveau show").map_err(|e| e.to_string())?;
        self.reload_engine()?;
        self.recovery_discard();
        self.undo.clear();
        self.redo.clear();
        Ok(self.info())
    }

    pub fn open_show(&mut self, path: &Path) -> Result<ShowInfo, String> {
        // En cas d'échec, l'ancien show reste ouvert.
        self.store = ShowStore::open(path).map_err(|e| e.to_string())?;
        self.reload_engine()?;
        self.recovery_discard();
        self.undo.clear();
        self.redo.clear();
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
        // Chemins relatifs recalculés pour le nouvel emplacement du show (médias rangés à côté).
        let mut list = self.store.load_playlist().map_err(|e| e.to_string())?;
        if !list.is_empty() {
            for it in list.iter_mut() {
                if let Some(abs) = it.path_abs.as_ref().map(PathBuf::from) {
                    it.path_rel = media::rel_path(&abs, Some(&target));
                }
            }
            self.store.save_playlist(&list).map_err(|e| e.to_string())?;
        }
        self.store.save_as(&target).map_err(|e| e.to_string())?;
        self.recovery_discard(); // le fichier enregistré fait foi
        Ok(self.info())
    }

    pub fn patch(&self) -> Result<PatchView, String> {
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        Ok(PatchView { overlaps: patch.overlaps(), patch, can_undo: !self.undo.is_empty(), can_redo: !self.redo.is_empty() })
    }

    /// Profils génériques + « Mes projecteurs ».
    pub fn profiles(&self) -> Vec<Profile> {
        self.library.all()
    }

    pub fn import_qxf(&mut self, path: &Path) -> Result<Profile, String> {
        self.library.import_qxf(path)
    }

    /// Valide, enregistre dans le show, puis envoie au moteur. En cas d'erreur, rien ne change.
    fn apply_patch(&mut self, patch: Patch) -> Result<(), String> {
        patch.validate().map_err(|e| e.to_string())?;
        self.store.save_patch(&patch).map_err(|e| e.to_string())?;
        self.engine.send(Command::SetPatch { patch }).map_err(|e| e.0)?;
        self.autosave_logged();
        Ok(())
    }

    /// Modification annulable du patch.
    fn commit(&mut self, patch: Patch) -> Result<PatchView, String> {
        let before = self.store.load_patch().map_err(|e| e.to_string())?;
        self.apply_patch(patch)?;
        self.undo.push(before);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.patch()
    }

    pub fn undo(&mut self) -> Result<PatchView, String> {
        let prev = self.undo.pop().ok_or("rien à annuler")?;
        let now = self.store.load_patch().map_err(|e| e.to_string())?;
        if let Err(e) = self.apply_patch(prev.clone()) {
            self.undo.push(prev);
            return Err(e);
        }
        self.redo.push(now);
        self.patch()
    }

    pub fn redo(&mut self) -> Result<PatchView, String> {
        let next = self.redo.pop().ok_or("rien à rétablir")?;
        let now = self.store.load_patch().map_err(|e| e.to_string())?;
        if let Err(e) = self.apply_patch(next.clone()) {
            self.redo.push(next);
            return Err(e);
        }
        self.undo.push(now);
        self.patch()
    }

    /// Copie des projecteurs : même modèle, mêmes groupes et réglages, à la suite dans leur univers.
    pub fn duplicate_fixtures(&mut self, ids: &[String]) -> Result<PatchView, String> {
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let src: Vec<Fixture> = patch.fixtures.iter().filter(|f| ids.contains(&f.id)).cloned().collect();
        if src.is_empty() {
            return Err("sélectionnez au moins un projecteur".into());
        }
        let mut order = patch.fixtures.iter().map(|f| f.patch_order).max().unwrap_or(-1);
        for f in src {
            order += 1;
            let id = new_id("fx");
            let address = patch.next_free_address(f.universe);
            for g in patch.groups.iter_mut().filter(|g| g.members.contains(&f.id)) {
                g.members.push(id.clone());
            }
            patch.fixtures.push(Fixture {
                id,
                name: format!("{} (copie)", f.name).chars().take(60).collect(),
                patch_order: order,
                address,
                pos2d_x: (f.pos2d_x + 0.04).min(0.98),
                ..f
            });
        }
        self.commit(patch)
    }

    /// Renomme en série : « base 1 », « base 2 »… dans l'ordre du patch.
    pub fn rename_fixtures(&mut self, ids: &[String], base: &str) -> Result<PatchView, String> {
        let base = base.trim();
        if base.is_empty() {
            return Err("nom vide".into());
        }
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        for (i, f) in patch.fixtures.iter_mut().filter(|f| ids.contains(&f.id)).enumerate() {
            f.name = format!("{} {}", base.chars().take(54).collect::<String>(), i + 1);
        }
        self.commit(patch)
    }

    /// Ajoute le groupe libre suivant (G puis H).
    pub fn add_group(&mut self, name: &str) -> Result<PatchView, String> {
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let code = ["A", "B", "C", "D", "E", "F", "G", "H"]
            .into_iter()
            .find(|c| !patch.groups.iter().any(|g| g.code == *c))
            .ok_or("les 8 groupes (A à H) existent déjà")?;
        let name = name.trim();
        patch.groups.push(Group {
            id: format!("grp-{code}"),
            code: code.into(),
            name: if name.is_empty() { format!("Groupe {code}") } else { name.chars().take(30).collect() },
            sort_order: patch.groups.iter().map(|g| g.sort_order).max().unwrap_or(-1) + 1,
            max_level: 100,
            members: vec![],
        });
        self.commit(patch)
    }

    pub fn rename_group(&mut self, id: &str, name: &str) -> Result<PatchView, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("nom vide".into());
        }
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        patch.groups.iter_mut().find(|g| g.id == id).ok_or("groupe inconnu")?.name = name.chars().take(30).collect();
        self.commit(patch)
    }

    /// Seuls G et H se suppriment : A à F portent les colonnes de la surface.
    pub fn delete_group(&mut self, id: &str) -> Result<PatchView, String> {
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let g = patch.groups.iter().find(|g| g.id == id).ok_or("groupe inconnu")?;
        if !matches!(g.code.as_str(), "G" | "H") {
            return Err("les groupes A à F sont fixes ; seuls G et H se suppriment".into());
        }
        patch.groups.retain(|g| g.id != id);
        self.commit(patch)
    }

    /// Exporte le patch (profils compris) dans un fichier .lumapatch (JSON).
    pub fn export_patch(&self, path: &Path) -> Result<(), String> {
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let doc = serde_json::json!({ "format": "lumapatch", "version": 1, "patch": patch });
        let tmp = path.with_extension("lumapatch.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    /// Remplace le patch par celui d'un fichier .lumapatch (annulable).
    pub fn import_patch(&mut self, path: &Path) -> Result<PatchView, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?;
        let doc: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| "ce fichier n'est pas un patch Luma".to_string())?;
        if doc.get("format").and_then(|f| f.as_str()) != Some("lumapatch") {
            return Err("ce fichier n'est pas un patch Luma".into());
        }
        if doc.get("version").and_then(|v| v.as_u64()).unwrap_or(0) > 1 {
            return Err("patch créé par une version plus récente de Luma".into());
        }
        let patch: Patch = serde_json::from_value(doc["patch"].clone()).map_err(|e| format!("patch illisible : {e}"))?;
        for p in &patch.profiles {
            crate::library::check_profile(p)?;
        }
        self.commit(patch)
    }

    pub fn add_fixtures(&mut self, req: AddFixtures) -> Result<PatchView, String> {
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        self.push_fixtures(&mut patch, &req)?;
        self.commit(patch)
    }

    /// Ajoute `req.count` projecteurs au patch donné (sans l'enregistrer).
    fn push_fixtures(&self, patch: &mut Patch, req: &AddFixtures) -> Result<(), String> {
        if !(1..=64).contains(&req.count) {
            return Err("nombre de projecteurs entre 1 et 64".into());
        }
        let profile = patch
            .profile(&req.profile_id)
            .cloned()
            .or_else(|| self.library.find(&req.profile_id))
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
                settings: Default::default(),
            });
        }
        if let Some(gid) = &req.group_id {
            let g = patch.groups.iter_mut().find(|g| &g.id == gid).ok_or_else(|| format!("groupe inconnu : {gid}"))?;
            g.members.extend(ids);
        }
        Ok(())
    }

    /// Assistant de nouveau patch : remplace tous les projecteurs par « N machines par groupe ».
    /// Chaque ligne va dans le premier univers où elle tient. Annulable.
    pub fn patch_wizard(&mut self, rows: &[WizardRow]) -> Result<PatchView, String> {
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let patch = self.wizard_into(patch, rows)?;
        self.commit(patch)
    }

    fn wizard_into(&self, mut patch: Patch, rows: &[WizardRow]) -> Result<Patch, String> {
        patch.fixtures.clear();
        patch.profiles.clear();
        patch.groups.iter_mut().for_each(|g| g.members.clear());
        let rows: Vec<&WizardRow> = rows.iter().filter(|r| r.count > 0).collect();
        if rows.is_empty() {
            return Err("indiquez au moins un projecteur".into());
        }
        for r in rows {
            let profile = self.library.find(&r.profile_id).ok_or_else(|| format!("profil inconnu : {}", r.profile_id))?;
            let mode = match &r.mode_name {
                Some(m) => profile.mode(m).ok_or_else(|| format!("mode inconnu : {m}"))?,
                None => profile.modes.first().ok_or("profil sans mode")?,
            };
            let need = mode.channels.len() as u32 * r.count as u32;
            let universe = (1..=luma_model::UNIVERSES)
                .find(|&u| patch.next_free_address(u) as u32 + need - 1 <= 512)
                .ok_or("le patch ne tient pas dans les 4 univers")?;
            let req = AddFixtures {
                profile_id: r.profile_id.clone(),
                mode_name: Some(mode.name.clone()),
                count: r.count,
                universe,
                address: None,
                group_id: Some(r.group_id.clone()),
                name: None,
            };
            self.push_fixtures(&mut patch, &req)?;
        }
        Ok(patch)
    }

    /// Patch de démonstration : un plateau type avec des profils génériques de Luma.
    pub fn demo_patch(&mut self) -> Result<PatchView, String> {
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        if !patch.groups.iter().any(|g| g.id == "grp-G") {
            if patch.groups.iter().any(|g| g.code == "G") {
                return Err("le code G est déjà pris par un autre groupe".into());
            }
            let sort_order = patch.groups.iter().map(|g| g.sort_order).max().unwrap_or(-1) + 1;
            patch.groups.push(Group { id: "grp-G".into(), code: "G".into(), name: "Lyres".into(), sort_order, max_level: 100, members: vec![] });
        }
        let row = |g: &str, p: &str, count| WizardRow { group_id: g.into(), profile_id: p.into(), mode_name: None, count };
        let rows = [
            row("grp-A", "generic-drgb", 6),
            row("grp-B", "generic-rgbw", 4),
            row("grp-C", "generic-rgbw", 4),
            row("grp-D", "generic-dimmer", 2),
            row("grp-G", "generic-mover", 4),
        ];
        let patch = self.wizard_into(patch, &rows)?;
        self.commit(patch)
    }

    /// Déplace plusieurs projecteurs sur le plan en une seule modification annulable.
    pub fn move_fixtures(&mut self, moves: &[(String, f32, f32)]) -> Result<PatchView, String> {
        let mut patch = self.store.load_patch().map_err(|e| e.to_string())?;
        for (id, x, y) in moves {
            if !(x.is_finite() && y.is_finite()) {
                return Err("position invalide".into());
            }
            let f = patch.fixtures.iter_mut().find(|f| &f.id == id).ok_or("projecteur inconnu")?;
            f.pos2d_x = x.clamp(0.0, 1.0);
            f.pos2d_y = y.clamp(0.0, 1.0);
        }
        self.commit(patch)
    }

    /// Liste du patch en CSV (séparateur « ; », UTF-8 avec BOM : s'ouvre tel quel dans Excel en français).
    pub fn export_patch_csv(&self, path: &Path) -> Result<(), String> {
        let patch = self.store.load_patch().map_err(|e| e.to_string())?;
        let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut out = String::from("\u{feff}Nom;Fabricant;Modèle;Mode;Univers;Adresse;Dernier canal;Canaux;Groupes\r\n");
        for f in &patch.fixtures {
            let p = patch.profile(&f.profile_id);
            let groups: Vec<&str> = patch.groups.iter().filter(|g| g.members.contains(&f.id)).map(|g| g.code.as_str()).collect();
            out += &format!(
                "{};{};{};{};{};{};{};{};{}\r\n",
                q(&f.name),
                q(p.map_or("", |p| &p.manufacturer)),
                q(p.map_or("", |p| &p.model)),
                q(&f.mode_name),
                f.universe,
                f.address,
                f.address + f.footprint - 1,
                f.footprint,
                q(&groups.join(" "))
            );
        }
        let tmp = path.with_extension("csv.tmp");
        std::fs::write(&tmp, out).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn save_profile(&mut self, p: Profile) -> Result<Profile, String> {
        self.library.save_user(p)
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<(), String> {
        self.library.remove(id)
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

/// Tout ce que le moteur doit connaître d'un show (après Clear).
fn show_commands(store: &ShowStore) -> Result<Vec<Command>, String> {
    let e = |e: luma_store::StoreError| e.to_string();
    let (effects, slots) = store.load_effects().map_err(e)?;
    Ok(vec![
        Command::SetPatch { patch: store.load_patch().map_err(e)? },
        Command::SetMemories { memories: store.load_memories().map_err(e)? },
        Command::SetEffects { effects, slots },
        Command::SetPositions { positions: store.load_positions().map_err(e)? },
        Command::SetSequence { sequence: None },
        {
            let live: LiveConfig = store.setting("live").map_err(e)?.unwrap_or_default();
            Command::LiveSet { mode: live.mode, settings: live.settings }
        },
    ])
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
        Some("grp-G") => 0.25,
        Some("grp-H") => 0.75,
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

    /// Attend que le moteur ait fait au moins 3 ticks depuis l'appel : les commandes déjà envoyées
    /// sont alors appliquées et visibles dans l'instantané (robuste même sous charge).
    fn wait_frame(app: &App) {
        let t0 = app.snapshot().stats.ticks;
        let start = std::time::Instant::now();
        while app.snapshot().stats.ticks < t0 + 3 {
            assert!(start.elapsed() < Duration::from_secs(5), "le moteur ne tourne plus");
            sleep(Duration::from_millis(5));
        }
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
        wait_frame(&app);
        let s = app.snapshot();
        assert_eq!(s.fixtures.len(), 4);
        assert!(s.fixtures.iter().all(|f| f.intensity == 1.0 && f.color.hex() == "#0040ff"));
        assert_eq!(s.output.status, luma_dmx::LinkStatus::Simulation);
        assert!(s.output.frames_sent > 0);

        // Noir.
        app.command(Command::Blackout { on: true }).unwrap();
        wait_frame(&app);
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

    #[test]
    fn autosave_survives_a_crash_and_can_be_restored() {
        let dir = tempfile::tempdir().unwrap();
        let rec = dir.path().join("recovery");
        {
            let mut app = App::start(None).unwrap().with_recovery(rec.clone());
            add(&mut app, 3, "grp-A"); // chaque modification déclenche la copie
            assert!(rec.join("current.lumashow").exists());
            // « plantage » : l'app disparaît sans enregistrer
        }
        let mut app = App::start(None).unwrap().with_recovery(rec.clone());
        let info = app.recovery_check().expect("copie proposée au redémarrage");
        assert_eq!(info.name, "Nouveau show");
        // Tant que l'utilisateur n'a pas répondu, aucune autosave n'écrase la copie.
        add(&mut app, 1, "grp-B");
        assert_eq!(App::start(None).unwrap().with_recovery(rec.clone()).recovery_check(), Some(info));
        let shown = app.recovery_restore().unwrap();
        assert!(shown.dirty);
        assert_eq!(app.patch().unwrap().patch.fixtures.len(), 3);
    }

    #[test]
    fn saving_removes_the_recovery_copy() {
        let dir = tempfile::tempdir().unwrap();
        let rec = dir.path().join("recovery");
        let mut app = App::start(None).unwrap().with_recovery(rec.clone());
        add(&mut app, 2, "grp-A");
        assert!(app.recovery_check().is_some());
        app.save_show(Some(&dir.path().join("s.lumashow"))).unwrap();
        assert!(app.recovery_check().is_none());
        assert!(!app.autosave().unwrap(), "rien à copier : tout est enregistré");
    }

    #[test]
    fn record_recall_edit_delete_memory_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::start(None).unwrap();
        add(&mut app, 2, "grp-A");
        // Rien d'allumé : refus clair.
        assert!(app.record_memory(1, 7, 1).unwrap_err().contains("rien n'est allumé"));
        // Une ambiance : Face en rouge à 80 %.
        app.command(Command::PadPress { col: 1, row: 2 }).unwrap();
        app.command(Command::Fader { col: 1, value: 80 }).unwrap();
        wait_frame(&app);
        assert!(app.record_memory(1, 1, 1).unwrap_err().contains("groupe"), "pas d'enregistrement sur une colonne de groupe");
        let mems = app.record_memory(1, 7, 1).unwrap();
        assert_eq!(mems.len(), 1);
        assert!(mems[0].values.values().all(|v| v.level == Some(80) && v.color == Some(luma_model::Rgb::new(255, 0, 0))));

        // Noir sur les groupes, puis rappel de la mémoire : la Face revient en rouge à 80 %.
        app.command(Command::Clear).unwrap();
        app.command(Command::PadPress { col: 7, row: 1 }).unwrap();
        wait_frame(&app);
        assert!(app.snapshot().fixtures.iter().all(|f| (f.intensity - 0.8).abs() < 0.01 && f.color.hex() == "#ff0000"));

        let mems = app.update_memory(1, 7, 1, Some("Intro".into()), Some(MemBehavior::Flash), Some(2000)).unwrap();
        assert_eq!((mems[0].name.as_str(), mems[0].behavior, mems[0].fade_ms), ("Intro", MemBehavior::Flash, 2000));
        assert!(app.update_memory(1, 7, 1, None, None, Some(90_000)).is_err());

        // Enregistré dans le show puis relu.
        let file = dir.path().join("mem.lumashow");
        app.save_show(Some(&file)).unwrap();
        app.new_show().unwrap();
        assert!(app.memories().unwrap().is_empty());
        app.open_show(&file).unwrap();
        assert_eq!(app.memories().unwrap()[0].name, "Intro");

        assert!(app.delete_memory(1, 7, 1).unwrap().is_empty());
        assert!(app.delete_memory(1, 7, 1).is_err());
    }

    // ---------- Lot 7 : bibliothèque et patch ----------

    #[test]
    fn undo_redo_walks_patch_history_and_resets_on_new_show() {
        let mut app = App::start(None).unwrap();
        assert!(!app.patch().unwrap().can_undo);
        add(&mut app, 2, "grp-A");
        let v = add(&mut app, 1, "grp-B");
        assert!(v.can_undo && !v.can_redo);
        let v = app.undo().unwrap();
        assert_eq!(v.patch.fixtures.len(), 2);
        assert!(v.can_redo);
        let v = app.redo().unwrap();
        assert_eq!(v.patch.fixtures.len(), 3);
        app.undo().unwrap();
        add(&mut app, 1, "grp-C"); // nouvelle modification : l'historique « rétablir » disparaît
        assert!(app.redo().is_err());
        app.new_show().unwrap();
        assert!(app.undo().is_err(), "un nouveau show n'hérite pas de l'historique");
    }

    #[test]
    fn imported_qxf_profile_can_be_patched_and_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("Luma").join("settings.json");
        let qxf = dir.path().join("par.qxf");
        std::fs::write(
            &qxf,
            r#"<FixtureDefinition><Manufacturer>Atelier</Manufacturer><Model>Par 4</Model><Type>Color Changer</Type>
            <Channel Name="R"><Group Byte="0">Intensity</Group><Colour>Red</Colour></Channel>
            <Channel Name="G"><Group Byte="0">Intensity</Group><Colour>Green</Colour></Channel>
            <Channel Name="B"><Group Byte="0">Intensity</Group><Colour>Blue</Colour></Channel>
            <Mode Name="3 ch"><Channel Number="0">R</Channel><Channel Number="1">G</Channel><Channel Number="2">B</Channel></Mode>
            </FixtureDefinition>"#,
        )
        .unwrap();
        let mut app = App::start(Some(settings.clone())).unwrap();
        let p = app.import_qxf(&qxf).unwrap();
        let v = app
            .add_fixtures(AddFixtures { profile_id: p.id.clone(), mode_name: Some("3 ch".into()), count: 2, universe: 1, address: None, group_id: Some("grp-A".into()), name: None })
            .unwrap();
        assert_eq!(v.patch.fixtures.len(), 2);
        assert!(v.patch.profiles.iter().any(|x| x.id == p.id && x.source == "qlcplus"));
        assert!(App::start(Some(settings)).unwrap().profiles().iter().any(|x| x.id == p.id), "« Mes projecteurs » relu au démarrage");
    }

    #[test]
    fn duplicate_rename_and_mover_settings() {
        let mut app = App::start(None).unwrap();
        let v = add(&mut app, 2, "grp-A");
        let ids: Vec<String> = v.patch.fixtures.iter().map(|f| f.id.clone()).collect();
        let v = app.duplicate_fixtures(&ids).unwrap();
        assert_eq!(v.patch.fixtures.len(), 4);
        assert_eq!(v.patch.fixtures[2].address, 7, "copie à la suite dans l'univers");
        assert_eq!(v.patch.groups[0].members.len(), 4, "les copies gardent les groupes");
        let all: Vec<String> = v.patch.fixtures.iter().map(|f| f.id.clone()).collect();
        let v = app.rename_fixtures(&all, "Face").unwrap();
        assert_eq!(v.patch.fixtures.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Face 1", "Face 2", "Face 3", "Face 4"]);
        let mut f = v.patch.fixtures[0].clone();
        f.settings.invert_pan = true;
        assert!(app.update_fixture(f.clone()).unwrap().patch.fixtures[0].settings.invert_pan);
        f.settings.pan_min = 90;
        f.settings.pan_max = 10;
        assert!(app.update_fixture(f).is_err(), "limites incohérentes refusées");
    }

    #[test]
    fn groups_g_h_added_renamed_deleted_and_a_to_f_protected() {
        let mut app = App::start(None).unwrap();
        let v = app.add_group("Lyres").unwrap();
        assert_eq!(v.patch.groups.last().unwrap().code, "G");
        let v = app.add_group("").unwrap();
        assert_eq!(v.patch.groups.last().unwrap().name, "Groupe H");
        assert!(app.add_group("trop").is_err());
        assert_eq!(app.rename_group("grp-G", "Lyres jardin").unwrap().patch.groups[6].name, "Lyres jardin");
        assert!(app.delete_group("grp-A").is_err());
        assert_eq!(app.delete_group("grp-H").unwrap().patch.groups.len(), 7);
    }

    #[test]
    fn patch_export_import_roundtrip_is_undoable() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("salle.lumapatch");
        let mut app = App::start(None).unwrap();
        add(&mut app, 3, "grp-A");
        app.export_patch(&file).unwrap();
        app.new_show().unwrap();
        add(&mut app, 1, "grp-B");
        let v = app.import_patch(&file).unwrap();
        assert_eq!(v.patch.fixtures.len(), 3);
        assert_eq!(app.undo().unwrap().patch.fixtures.len(), 1);
        std::fs::write(&file, br#"{"format":"autre"}"#).unwrap();
        assert!(app.import_patch(&file).unwrap_err().contains("pas un patch"));
    }

    #[test]
    fn wizard_and_demo_replace_fixtures_spill_universes_and_undo() {
        let mut app = App::start(None).unwrap();
        add(&mut app, 2, "grp-B");
        // 64 lyres × 8 canaux remplissent l'univers 1 : la 2e ligne passe à l'univers 2.
        let rows = [
            WizardRow { group_id: "grp-A".into(), profile_id: "generic-mover".into(), mode_name: None, count: 64 },
            WizardRow { group_id: "grp-C".into(), profile_id: "generic-drgb".into(), mode_name: None, count: 64 },
            WizardRow { group_id: "grp-D".into(), profile_id: "generic-dimmer".into(), mode_name: None, count: 0 },
        ];
        let v = app.patch_wizard(&rows).unwrap();
        assert_eq!(v.patch.fixtures.len(), 128, "les projecteurs précédents sont remplacés");
        assert_eq!(v.patch.fixtures.iter().filter(|f| f.universe == 2).count(), 64);
        assert!(v.patch.groups.iter().find(|g| g.id == "grp-B").unwrap().members.is_empty());
        assert_eq!(app.undo().unwrap().patch.fixtures.len(), 2);
        assert!(app.patch_wizard(&rows[2..]).is_err(), "aucun projecteur");

        let v = app.demo_patch().unwrap();
        assert_eq!(v.patch.fixtures.len(), 20);
        assert_eq!(v.patch.groups.iter().find(|g| g.code == "G").unwrap().members.len(), 4);
        assert!(v.overlaps.is_empty());
        assert!(app.demo_patch().is_ok(), "relancer la démo ne duplique pas le groupe G");
    }

    #[test]
    fn move_many_is_one_undo_step_and_csv_lists_the_patch() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::start(None).unwrap();
        let v = add(&mut app, 3, "grp-A");
        let moves: Vec<(String, f32, f32)> = v.patch.fixtures.iter().map(|f| (f.id.clone(), 0.5, 2.0)).collect();
        let v = app.move_fixtures(&moves).unwrap();
        assert!(v.patch.fixtures.iter().all(|f| f.pos2d_x == 0.5 && f.pos2d_y == 1.0), "bornées au plan");
        assert!(app.undo().unwrap().patch.fixtures.iter().all(|f| f.pos2d_x != 0.5));
        assert!(app.move_fixtures(&[("inconnu".into(), 0.1, 0.1)]).is_err());

        let file = dir.path().join("patch.csv");
        app.export_patch_csv(&file).unwrap();
        let csv = std::fs::read_to_string(&file).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert!(lines[0].starts_with("\u{feff}Nom;Fabricant;Modèle"));
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[1], "\"PAR face 1\";\"Générique\";\"PAR RGB\";\"3 canaux\";1;1;3;3;\"A\"");
    }

    #[test]
    fn memory_color_and_move_survive_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::start(None).unwrap();
        add(&mut app, 1, "grp-A");
        app.command(Command::Fader { col: 1, value: 100 }).unwrap();
        wait_frame(&app);
        app.record_memory(1, 7, 1).unwrap();
        app.record_memory(1, 7, 2).unwrap();
        let pink = luma_model::Rgb::new(255, 0, 140);
        let m = app.set_memory_color(1, 7, 1, Some(pink)).unwrap();
        assert_eq!(m[0].pad_color(), pink);
        assert!(app.move_memory((1, 7, 1), (1, 7, 2)).unwrap_err().contains("déjà"));
        assert!(app.move_memory((1, 7, 1), (1, 1, 1)).unwrap_err().contains("groupe"));
        let m = app.move_memory((1, 7, 1), (3, 2, 5)).unwrap();
        assert!(m.iter().any(|x| (x.page, x.col, x.row) == (3, 2, 5) && x.pad_color == Some(pink)));
        let file = dir.path().join("m.lumashow");
        app.save_show(Some(&file)).unwrap();
        app.open_show(&file).unwrap();
        wait_frame(&app);
        assert!(app.memories().unwrap().iter().any(|x| (x.page, x.col, x.row) == (3, 2, 5) && x.pad_color == Some(pink)));
        app.command(Command::PageSet { page: 3 }).unwrap();
        wait_frame(&app);
        assert_eq!(app.snapshot().surface.columns[1].pads[4].color, pink, "la surface affiche la couleur choisie");
    }

    // ---------- Lot 10 : playlist et transport ----------

    /// WAV mono 16 bits de `ms` millisecondes à 8 kHz.
    fn wav(path: &Path, ms: u32) {
        let n = 8 * ms;
        let data = n * 2;
        let mut b: Vec<u8> = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes()); // taille du bloc fmt
        b.extend_from_slice(&[1, 0, 1, 0]); // PCM, mono
        b.extend_from_slice(&8000u32.to_le_bytes());
        b.extend_from_slice(&16000u32.to_le_bytes());
        b.extend_from_slice(&[2, 0, 16, 0]); // 2 octets par image, 16 bits
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data.to_le_bytes());
        b.extend((0..n).flat_map(|i| (((i % 40) as i16 - 20) * 500).to_le_bytes()));
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn playlist_files_pauses_relative_paths_and_locate() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("medias")).unwrap();
        let song = dir.path().join("medias").join("Ouverture.wav");
        wav(&song, 300);
        let mut app = App::start(None).unwrap();
        assert!(app.playlist_add(&[dir.path().join("notes.txt")]).unwrap_err().contains("format"));
        let l = app.playlist_add(std::slice::from_ref(&song)).unwrap();
        assert_eq!((l[0].item.title.as_str(), l[0].item.path_rel.as_deref(), l[0].missing), ("Ouverture", None, false), "show pas encore enregistré : chemin absolu seul");
        app.playlist_add_pause(None).unwrap();
        let l = app.playlist_add_pause(Some(5000)).unwrap();
        assert_eq!(l.iter().map(|e| e.item.kind).collect::<Vec<_>>(), [MediaKind::Audio, MediaKind::Pause, MediaKind::Pause]);
        let l = app.playlist_move(&l[2].item.id, 0).unwrap();
        assert_eq!(l[0].item.title, "Pause 5 s");

        // Enregistrer à côté des médias : le chemin relatif est calculé.
        let file = dir.path().join("concert.lumashow");
        app.save_show(Some(&file)).unwrap();
        let l = app.playlist().unwrap();
        assert_eq!(l[1].item.path_rel.as_deref(), Some("medias/Ouverture.wav"));

        // Le dossier entier est déplacé : le média est retrouvé par son chemin relatif.
        let moved = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(moved.path().join("medias")).unwrap();
        std::fs::copy(&file, moved.path().join("concert.lumashow")).unwrap();
        std::fs::rename(&song, moved.path().join("medias").join("Ouverture.wav")).unwrap();
        app.open_show(&moved.path().join("concert.lumashow")).unwrap();
        assert!(!app.playlist().unwrap()[1].missing, "retrouvé grâce au chemin relatif");

        // Fichier renommé : signalé, puis localisé.
        let renamed = moved.path().join("medias").join("Ouverture v2.wav");
        std::fs::rename(moved.path().join("medias").join("Ouverture.wav"), &renamed).unwrap();
        let l = app.playlist().unwrap();
        assert!(l[1].missing);
        assert!(app.transport_go(1).unwrap_err().contains("Localiser"));
        let l = app.playlist_locate(&l[1].item.id, &renamed).unwrap();
        assert!(!l[1].missing && l[1].item.path_rel.as_deref() == Some("medias/Ouverture v2.wav"));

        // Réglages par ligne.
        let mut it = l[1].item.clone();
        it.volume = 70;
        it.fade_out_ms = 1000;
        it.path_abs = Some("ignoré".into());
        let l = app.playlist_update(it).unwrap();
        assert_eq!((l[1].item.volume, l[1].item.fade_out_ms), (70, 1000));
        assert_ne!(l[1].item.path_abs.as_deref(), Some("ignoré"), "le fichier ne change que par « Localiser »");
        let l = app.playlist_delete(&l[0].item.id).unwrap();
        assert_eq!(l.len(), 2);
    }

    #[test]
    fn transport_decodes_off_lock_plays_and_measures_duration() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("bip.wav");
        wav(&song, 400);
        let mut app = App::start(None).unwrap();
        app.playlist_add(std::slice::from_ref(&song)).unwrap();
        app.save_show(Some(&dir.path().join("s.lumashow"))).unwrap();
        let p = app.transport_go(0).unwrap().expect("un morceau à décoder");
        assert!(app.transport().loading);
        app.transport_loaded(&p, luma_audio::Track::open(&p.path));
        let t = app.transport();
        assert!(t.playing && !t.loading, "{t:?}");
        assert_eq!(t.duration_ms, 400);
        assert_eq!(app.playlist().unwrap()[0].item.duration_ms, Some(400), "durée affichée après lecture");
        assert!(!app.info().dirty, "mesurer la durée ne modifie pas le show");
        app.transport_master(50);
        assert_eq!(app.transport().master, 50);
        app.transport_stop();
        assert_eq!(app.transport().index, None);
    }

    // ---------- Lot 8 : effets et lyres ----------

    #[test]
    fn effects_edit_assign_restore_and_survive_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App::start(None).unwrap();
        add(&mut app, 2, "grp-A");
        let st = app.effects().unwrap();
        assert_eq!((st.effects.len(), st.slots.iter().flatten().count()), (8, 8));

        // Un effet personnel, rangé sur E8 à la place d'un effet d'usine.
        let mine = Effect { id: String::new(), name: " Mon effet ".into(), factory: false, ..st.effects[0].clone() };
        let st = app.save_effect(mine).unwrap();
        let id = st.effects.iter().find(|e| e.name == "Mon effet").unwrap().id.clone();
        let st = app.set_effect_slot(8, Some(id.clone())).unwrap();
        assert_eq!(st.slots[7].as_deref(), Some(id.as_str()));
        assert!(app.save_effect(Effect { id: String::new(), name: "Mon effet".into(), ..st.effects[0].clone() }).unwrap_err().contains("déjà"));

        // Le lancer depuis le moteur.
        app.command(Command::Fader { col: 1, value: 100 }).unwrap();
        app.command(Command::EffectToggle { slot: 8 }).unwrap();
        wait_frame(&app);
        assert!(app.snapshot().surface.fx.slots[7].active);
        assert_eq!(app.snapshot().surface.fx.slots[7].name.as_deref(), Some("Mon effet"));

        // Modifier un effet d'usine puis restaurer : il revient, l'effet personnel reste.
        let mut changed = st.effects.iter().find(|e| e.factory).unwrap().clone();
        changed.layers[0].rate = 8.0;
        app.save_effect(changed.clone()).unwrap();
        let st = app.restore_factory_effects().unwrap();
        assert_eq!(st.effects.iter().find(|e| e.id == changed.id).unwrap().layers, factory_effects().into_iter().find(|e| e.id == changed.id).unwrap().layers);
        assert!(st.effects.iter().any(|e| e.id == id));
        assert_eq!(st.slots.iter().flatten().count(), 8);

        // Supprimer l'effet vide son bouton ; tout suit l'enregistrement du show.
        let st = app.delete_effect(&id).unwrap();
        assert!(!st.slots.iter().flatten().any(|s| s == &id));
        let file = dir.path().join("fx.lumashow");
        app.save_show(Some(&file)).unwrap();
        app.new_show().unwrap();
        app.open_show(&file).unwrap();
        assert_eq!(app.effects().unwrap(), st);
        wait_frame(&app);
        assert_eq!(app.snapshot().surface.fx.slots.iter().filter(|s| s.name.is_some()).count(), st.slots.iter().flatten().count(), "le moteur a rechargé les effets");
    }

    #[test]
    fn positions_record_from_xy_pad_and_recall() {
        let mut app = App::start(None).unwrap();
        let v = app
            .add_fixtures(AddFixtures { profile_id: "generic-mover".into(), mode_name: None, count: 2, universe: 1, address: None, group_id: None, name: Some("Lyre".into()) })
            .unwrap();
        add(&mut app, 1, "grp-A");
        let movers: Vec<String> = v.patch.fixtures.iter().map(|f| f.id.clone()).collect();
        assert!(app.record_position("x", &[app.patch().unwrap().patch.fixtures[2].id.clone()]).unwrap_err().contains("aucune lyre"));
        app.command(Command::PositionXy { fixtures: movers.clone(), pan: 0.2, tilt: 0.9, sym: false }).unwrap();
        wait_frame(&app);
        let pos = app.record_position("Public", &[]).unwrap();
        assert_eq!(pos[0].values.len(), 2, "seules les lyres entrent dans la position");
        assert!((pos[0].values[&movers[0]].pan - 0.2).abs() < 1e-6);
        app.command(Command::Clear).unwrap();
        app.command(Command::PositionRecall { id: pos[0].id.clone() }).unwrap();
        wait_frame(&app);
        assert!(app.snapshot().fixtures.iter().filter(|f| movers.contains(&f.id)).all(|f| (f.tilt - 0.9).abs() < 1e-6));
        assert!(app.delete_position(&pos[0].id).unwrap().is_empty());
    }

    #[test]
    fn show_data_commands_cannot_bypass_the_show() {
        let app = App::start(None).unwrap();
        assert!(app.command(Command::SetEffects { effects: vec![], slots: vec![None; 8] }).is_err());
        assert!(app.command(Command::SetPositions { positions: vec![] }).is_err());
        assert!(app.command(Command::SetMemories { memories: vec![] }).is_err());
    }

    // ---------- Lots 11 et 12 : timeline, REC, IA par média, mode Live ----------

    fn color_block(id: &str, start: u64, dur: u64, color: luma_model::Rgb) -> luma_model::Block {
        luma_model::Block { id: id.into(), start_ms: start, duration_ms: dur, kind: luma_model::BlockKind::Color { color }, intensity: 100, fade_in_ms: 0, fade_out_ms: 0, interpolation: luma_model::Interp::Step, locked: false }
    }

    /// Show enregistré avec 2 projecteurs dans Face et un morceau de 4 s chargé puis mis en pause.
    fn app_with_song(dir: &Path) -> (App, String) {
        let song = dir.join("morceau.wav");
        wav(&song, 4000);
        let mut app = App::start(None).unwrap();
        add(&mut app, 2, "grp-A");
        let id = app.playlist_add(std::slice::from_ref(&song)).unwrap()[0].item.id.clone();
        app.save_show(Some(&dir.join("s.lumashow"))).unwrap();
        let p = app.transport_go(0).unwrap().unwrap();
        app.transport_loaded(&p, luma_audio::Track::open(&p.path));
        app.transport_toggle().unwrap(); // pause : l'horloge ne bouge plus qu'au gré des « seek »
        (app, id)
    }

    fn at(app: &mut App, ms: u64) -> Arc<Snapshot> {
        app.transport_seek(ms);
        app.light_tick().unwrap();
        wait_frame(app);
        app.snapshot()
    }

    #[test]
    fn sequence_plays_with_its_media() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, id) = app_with_song(dir.path());
        let blue = luma_model::Rgb::new(0, 0, 255);
        let seq = Sequence {
            id: "seq".into(),
            item_id: String::new(),
            default_block_ms: 2000,
            tracks: vec![luma_model::SeqTrack { id: "t".into(), target: luma_model::TrackTarget::Group { group_id: "grp-A".into() }, blocks: vec![color_block("b", 1000, 2000, blue)] }],
        };
        let saved = app.sequence_save(&id, Some(seq)).unwrap().unwrap();
        assert_eq!(saved.item_id, id);
        assert_eq!(app.playlist().unwrap()[0].item.light_mode, LightMode::Sequence, "une séquence enregistrée passe le média en mode Séquence");
        let s = at(&mut app, 500);
        assert_eq!(s.media_ms, Some(500));
        assert_eq!(s.fixtures[0].intensity, 0.0, "avant le bloc : rien");
        let s = at(&mut app, 1500);
        assert_eq!((s.fixtures[0].color, s.fixtures[0].intensity), (blue, 1.0), "dans le bloc : la timeline");
        app.transport_stop();
        app.light_tick().unwrap();
        wait_frame(&app);
        let s = app.snapshot();
        assert_eq!((s.media_ms, s.fixtures[0].intensity), (None, 0.0), "média arrêté : la timeline se tait");
        assert!(app.command(Command::SetSequence { sequence: None }).is_err(), "la séquence passe par le show");
        assert!(app.command(Command::SeqResume).is_ok());
    }

    #[test]
    fn rec_pass_becomes_blocks_in_the_sequence() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, id) = app_with_song(dir.path());
        assert!(app.rec_stop().is_err(), "rien à arrêter");
        at(&mut app, 1000);
        app.rec_start(&id, vec!["grp-A".into()], false, true).unwrap();
        app.command(Command::PadPress { col: 1, row: 2 }).unwrap(); // rouge
        app.command(Command::Fader { col: 1, value: 100 }).unwrap();
        for ms in (1000..=2000).step_by(250) {
            at(&mut app, ms);
        }
        app.command(Command::Fader { col: 1, value: 0 }).unwrap();
        at(&mut app, 2100);
        let (engine, before) = app.rec_stop().unwrap();
        let start = std::time::Instant::now();
        let take = loop {
            if let Some(t) = engine.snapshot().take.clone().filter(|t| Some(t.id) != before) {
                break t;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "pas de prise");
            sleep(Duration::from_millis(5));
        };
        let seq = app.rec_merge(&id, &take).unwrap().unwrap();
        let blocks = &seq.tracks[0].blocks;
        assert_eq!(blocks.len(), 1, "{blocks:?}");
        assert_eq!(blocks[0].kind, luma_model::BlockKind::Color { color: luma_model::Rgb::new(255, 0, 0) });
        assert!(blocks[0].start_ms <= 1250 && blocks[0].end_ms() >= 2000, "{:?}", blocks[0]);
        assert_eq!(app.playlist().unwrap()[0].item.light_mode, LightMode::Sequence);
    }

    #[test]
    fn media_ai_drives_the_engine_then_hands_back_to_live_mode() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, id) = app_with_song(dir.path());
        app.live_set(LiveConfig { mode: LiveMode::Ambiance, settings: AiSettings::default() }).unwrap();
        wait_frame(&app);
        assert_eq!(app.snapshot().live.mode, LiveMode::Ambiance);
        let mut it = app.playlist().unwrap()[0].item.clone();
        it.light_mode = LightMode::Ai;
        app.playlist_update(it.clone()).unwrap();
        let job = app.light_tick().unwrap().expect("analyse à lancer");
        assert_eq!(job.item_id, id);
        assert_eq!(app.analysis_view(&id).status, "pending");
        app.analysis_done(&id, luma_audio::Track::open(&job.path).map(|t| luma_audio::analysis::analyze(&t)));
        let v = app.analysis_view(&id);
        assert_eq!((v.status.as_str(), v.duration_ms, v.peaks.len()), ("ready", 4000, 800));
        app.light_tick().unwrap();
        wait_frame(&app);
        assert!(app.live_state().unwrap().media_ai);
        assert_eq!(app.snapshot().live.mode, LiveMode::Musical, "le média en mode IA pilote l'IA");
        it.light_mode = LightMode::Manual;
        app.playlist_update(it).unwrap();
        app.light_tick().unwrap();
        wait_frame(&app);
        assert_eq!(app.snapshot().live.mode, LiveMode::Ambiance, "retour au mode Live du show");
        // Génération automatique à partir de la même analyse.
        let generated = app.sequence_generate(&id, &GenOptions { rainbow: false, groups: vec!["grp-A".into()], effects: false }).unwrap();
        assert!(!generated.tracks[0].blocks.is_empty());
        assert!(app.sequence_generate(&id, &GenOptions { rainbow: false, groups: vec!["inconnu".into()], effects: false }).is_err());
        // Le mode Live est enregistré avec le show.
        app.save_show(None).unwrap();
        let mut other = App::start(None).unwrap();
        other.open_show(&dir.path().join("s.lumashow")).unwrap();
        assert_eq!(other.live_state().unwrap().config.mode, LiveMode::Ambiance);
        // Plafond par groupe.
        let v = app.group_set_max("grp-A", 40).unwrap();
        assert_eq!(v.patch.groups.iter().find(|g| g.id == "grp-A").unwrap().max_level, 40);
        assert!(app.group_set_max("grp-A", 101).is_err());
    }

    #[test]
    fn sequence_export_import_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, id) = app_with_song(dir.path());
        assert!(app.sequence_export(&id, &dir.path().join("x.lumaseq")).is_err(), "pas encore de séquence");
        let seq = Sequence {
            id: "seq".into(),
            item_id: id.clone(),
            default_block_ms: 2000,
            tracks: vec![luma_model::SeqTrack { id: "t".into(), target: luma_model::TrackTarget::Group { group_id: "grp-A".into() }, blocks: vec![color_block("b", 0, 1000, luma_model::Rgb::WHITE)] }],
        };
        app.sequence_save(&id, Some(seq)).unwrap();
        let file = dir.path().join("x.lumaseq");
        app.sequence_export(&id, &file).unwrap();
        app.sequence_save(&id, None).unwrap();
        assert_eq!(app.playlist().unwrap()[0].item.light_mode, LightMode::Manual, "séquence supprimée : retour au manuel");
        let got = app.sequence_import(&id, &file).unwrap();
        assert_eq!((got.dropped, got.sequence.tracks[0].blocks.len()), (0, 1));
        std::fs::write(&file, b"pas du json").unwrap();
        assert!(app.sequence_import(&id, &file).is_err());
    }
}
