//! Playlist et transport : chemins des médias, enchaînement, pauses.
//! Le décodage d'un morceau se fait hors du verrou de l'application (voir `PendingLoad`) :
//! l'interface et les autres commandes ne gèlent pas pendant qu'un MP3 se décode.

use luma_audio::{Cue, OutputStatus, Player, Track};
use luma_model::{MediaKind, PlaylistItem};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const AUDIO_EXTENSIONS: [&str; 7] = ["mp3", "wav", "flac", "ogg", "m4a", "aac", "aif"];

/// Chemin relatif au dossier du show, si le média est dans ce dossier ou en dessous (« / » comme séparateur).
pub fn rel_path(file: &Path, show_file: Option<&Path>) -> Option<String> {
    let dir = show_file?.parent()?;
    let rel = file.strip_prefix(dir).ok()?;
    Some(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"))
}

/// Fichier à lire : d'abord le chemin relatif au show (dossier déplacé avec ses médias), puis l'absolu.
pub fn resolve(item: &PlaylistItem, show_file: Option<&Path>) -> Option<PathBuf> {
    let rel = item.path_rel.as_ref().zip(show_file.and_then(Path::parent)).map(|(r, d)| d.join(r));
    rel.into_iter().chain(item.path_abs.as_ref().map(PathBuf::from)).find(|p| p.is_file())
}

/// Ligne de playlist vue par l'interface.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlaylistEntry {
    #[serde(flatten)]
    pub item: PlaylistItem,
    /// Fichier introuvable : proposer « Localiser ».
    pub missing: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TransportView {
    pub index: Option<usize>,
    pub item_id: Option<String>,
    pub playing: bool,
    pub loading: bool,
    pub position_ms: u64,
    pub duration_ms: u64,
    /// Pause à durée fixe en cours : temps restant.
    pub pause_remaining_ms: Option<u64>,
    /// Pause indéfinie : attend « Lecture ».
    pub waiting: bool,
    /// 0..=100
    pub master: u8,
    pub output: OutputStatus,
    pub error: Option<String>,
}

/// Un morceau à décoder hors verrou, puis à confier au transport.
#[derive(Debug, Clone)]
pub struct PendingLoad {
    pub index: usize,
    pub item_id: String,
    pub path: PathBuf,
    pub cue: Cue,
}

pub struct Transport {
    pub player: Player,
    index: Option<usize>,
    item_id: Option<String>,
    loading: bool,
    pause_until: Option<Instant>,
    waiting: bool,
    error: Option<String>,
    output_tried: bool,
}

impl Default for Transport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport {
    pub fn new() -> Self {
        Self { player: Player::new(), index: None, item_id: None, loading: false, pause_until: None, waiting: false, error: None, output_tried: false }
    }

    pub fn view(&self) -> TransportView {
        let (st, master) = {
            let d = self.player.deck();
            (d.status(), (d.master() * 100.0).round() as u8)
        };
        TransportView {
            index: self.index,
            item_id: self.item_id.clone(),
            playing: st.playing,
            loading: self.loading,
            position_ms: st.position_ms,
            duration_ms: st.duration_ms,
            pause_remaining_ms: self.pause_until.map(|t| t.saturating_duration_since(Instant::now()).as_millis() as u64),
            waiting: self.waiting,
            master,
            output: self.player.output_status(),
            error: self.error.clone(),
        }
    }

    fn clear(&mut self) {
        self.player.deck().unload();
        self.index = None;
        self.item_id = None;
        self.loading = false;
        self.pause_until = None;
        self.waiting = false;
    }

    pub fn stop(&mut self) {
        self.clear();
    }

    /// Se place sur la ligne `index`. Une pause démarre tout de suite ; un morceau renvoie
    /// le chargement à faire hors verrou. Au-delà de la fin : arrêt.
    pub fn go_to(&mut self, list: &[PlaylistItem], index: usize, show_file: Option<&Path>) -> Result<Option<PendingLoad>, String> {
        self.clear();
        self.error = None;
        let Some(item) = list.get(index) else { return Ok(None) };
        self.index = Some(index);
        self.item_id = Some(item.id.clone());
        match item.kind {
            MediaKind::Pause => {
                match item.duration_ms {
                    Some(ms) => self.pause_until = Some(Instant::now() + Duration::from_millis(ms)),
                    None => self.waiting = true,
                }
                Ok(None)
            }
            MediaKind::Audio => {
                if !self.output_tried {
                    self.output_tried = true;
                    if let Err(e) = self.player.start_output() {
                        self.error = Some(e);
                    }
                }
                let path = resolve(item, show_file).ok_or_else(|| format!("« {} » : fichier introuvable, utilisez « Localiser »", item.title))?;
                self.loading = true;
                let cue = Cue { volume: item.volume as f32 / 100.0, looped: item.looped, fade_in_ms: item.fade_in_ms, fade_out_ms: item.fade_out_ms };
                Ok(Some(PendingLoad { index, item_id: item.id.clone(), path, cue }))
            }
        }
    }

    /// Le morceau est décodé : on le lance, sauf si l'utilisateur est passé à autre chose entre-temps.
    /// Renvoie la durée mesurée, à garder dans la playlist.
    pub fn loaded(&mut self, p: &PendingLoad, track: Result<Track, String>) -> Option<u64> {
        if self.index != Some(p.index) || self.item_id.as_deref() != Some(p.item_id.as_str()) || !self.loading {
            return None;
        }
        self.loading = false;
        match track {
            Ok(t) => {
                let dur = t.duration_ms();
                let mut d = self.player.deck();
                d.load(Arc::new(t), p.cue);
                d.play();
                Some(dur)
            }
            Err(e) => {
                self.error = Some(e);
                None
            }
        }
    }

    /// Lecture / pause. Sur une pause en cours, « Lecture » passe à la suite.
    pub fn toggle(&mut self, list: &[PlaylistItem], show_file: Option<&Path>) -> Result<Option<PendingLoad>, String> {
        if self.waiting || self.pause_until.is_some() {
            let next = self.index.map_or(0, |i| i + 1);
            return self.go_to(list, next, show_file);
        }
        {
            let mut d = self.player.deck();
            let st = d.status();
            if st.loaded && !st.ended {
                if st.playing { d.pause() } else { d.play() }
                return Ok(None);
            }
        }
        if self.loading {
            return Ok(None);
        }
        self.go_to(list, self.index.map_or(0, |i| i + 1).min(list.len().saturating_sub(1)), show_file)
    }

    /// Appelé ~20 fois par seconde : fin de morceau ou de pause → ligne suivante.
    pub fn tick(&mut self, list: &[PlaylistItem], show_file: Option<&Path>) -> Result<Option<PendingLoad>, String> {
        let Some(i) = self.index else { return Ok(None) };
        let done = self.pause_until.is_some_and(|t| Instant::now() >= t) || (!self.loading && self.player.deck().status().ended);
        if done { self.go_to(list, i + 1, show_file) } else { Ok(None) }
    }

    pub fn index(&self) -> Option<usize> {
        self.index
    }

    pub fn set_error(&mut self, e: String) {
        self.error = Some(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, kind: MediaKind, duration_ms: Option<u64>) -> PlaylistItem {
        PlaylistItem {
            id: id.into(),
            kind,
            title: id.into(),
            path_rel: None,
            path_abs: None,
            duration_ms,
            volume: 100,
            looped: false,
            fade_in_ms: 0,
            fade_out_ms: 0,
            light_mode: Default::default(),
            ai_settings: None,
        }
    }

    #[test]
    fn relative_path_inside_show_folder_and_resolution_order() {
        let dir = tempfile::tempdir().unwrap();
        let show = dir.path().join("concert.lumashow");
        std::fs::create_dir_all(dir.path().join("medias")).unwrap();
        let song = dir.path().join("medias").join("a.wav");
        std::fs::write(&song, b"x").unwrap();
        assert_eq!(rel_path(&song, Some(&show)).as_deref(), Some("medias/a.wav"));
        assert_eq!(rel_path(&song, None), None, "show pas encore enregistré");
        assert_eq!(rel_path(Path::new("D:/ailleurs/b.wav"), Some(&show)), None);

        // Le dossier du show a été déplacé : le chemin relatif retrouve le fichier, l'absolu est périmé.
        let mut it = item("a", MediaKind::Audio, None);
        it.path_rel = Some("medias/a.wav".into());
        it.path_abs = Some("Z:/ancien/medias/a.wav".into());
        assert_eq!(resolve(&it, Some(&show)), Some(dir.path().join("medias/a.wav")));
        it.path_rel = None;
        assert_eq!(resolve(&it, Some(&show)), None, "introuvable : à localiser");
    }

    #[test]
    fn pauses_chain_and_indefinite_pause_waits_for_play() {
        let list = vec![item("p1", MediaKind::Pause, Some(0)), item("p2", MediaKind::Pause, None), item("p3", MediaKind::Pause, Some(60_000))];
        let mut t = Transport::new();
        assert!(t.go_to(&list, 0, None).unwrap().is_none());
        assert_eq!(t.view().index, Some(0));
        t.tick(&list, None).unwrap(); // pause de 0 ms écoulée
        assert_eq!((t.view().index, t.view().waiting), (Some(1), true));
        t.tick(&list, None).unwrap();
        assert_eq!(t.view().index, Some(1), "la pause indéfinie attend");
        t.toggle(&list, None).unwrap();
        assert_eq!(t.view().index, Some(2), "« Lecture » passe à la suite");
        assert!(t.view().pause_remaining_ms.unwrap() > 59_000);
        t.go_to(&list, 3, None).unwrap();
        assert_eq!(t.view().index, None, "au-delà de la fin : arrêt");
    }

    #[test]
    fn missing_file_is_reported_and_stale_loads_are_dropped() {
        let list = vec![item("a", MediaKind::Audio, None), item("b", MediaKind::Pause, None)];
        let mut t = Transport::new();
        let mut a = list[0].clone();
        a.path_abs = Some("Z:/nulle/part.wav".into());
        assert!(t.go_to(&[a], 0, None).unwrap_err().contains("Localiser"));

        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.wav");
        std::fs::write(&f, b"x").unwrap();
        let mut list = list;
        list[0].path_abs = Some(f.display().to_string());
        let p = t.go_to(&list, 0, None).unwrap().unwrap();
        assert!(t.view().loading);
        t.go_to(&list, 1, None).unwrap(); // l'utilisateur passe à la pause pendant le décodage
        let track = Track { rate: 10, channels: 1, samples: vec![0.0; 10] };
        assert_eq!(t.loaded(&p, Ok(track)), None, "chargement périmé ignoré");
        assert!(!t.player.deck().status().loaded);
    }
}
