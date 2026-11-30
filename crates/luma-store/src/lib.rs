//! Fichier de show Luma (*.lumashow, SQLite). Schéma unique : replica/schema.sql.
//!
//! Le show est édité dans une copie en mémoire ; « Enregistrer » fait `VACUUM INTO` un fichier
//! temporaire voisin puis le renomme : un fichier de show n'est jamais à moitié écrit.
//! shortcut: copie de travail en mémoire, pas encore d'autosave dans %LOCALAPPDATA%\Luma\recovery
//! (architecture.md § 6.3) ; à ajouter avant tout usage en spectacle.

use luma_model::{AiSettings, Block, Effect, Fixture, Group, LightMode, MediaKind, Memory, Patch, PlaylistItem, Position, Profile, SeqTrack, Sequence, TrackTarget};
use rusqlite::{params, Connection, OptionalExtension};
use std::fmt;
use std::path::{Path, PathBuf};

const SCHEMA: &str = include_str!("../../../replica/schema.sql");
pub const SCHEMA_VERSION: i64 = 1;
pub const EXTENSION: &str = "lumashow";

#[derive(Debug)]
pub enum StoreError {
    Sql(rusqlite::Error),
    Json(serde_json::Error),
    Io(std::io::Error),
    Invalid(String),
    NotAShow(String),
    TooNew(i64),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sql(e) => write!(f, "base du show : {e}"),
            Self::Json(e) => write!(f, "donnée illisible dans le show : {e}"),
            Self::Io(e) => write!(f, "fichier : {e}"),
            Self::Invalid(m) => f.write_str(m),
            Self::NotAShow(p) => write!(f, "« {p} » n'est pas un show Luma"),
            Self::TooNew(v) => write!(f, "show créé par une version plus récente de Luma (format {v})"),
        }
    }
}
impl std::error::Error for StoreError {}
impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sql(e)
    }
}
impl From<serde_json::Error> for StoreError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}
impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;

pub struct ShowStore {
    conn: Connection,
    path: Option<PathBuf>,
    dirty: bool,
}

/// shortcut: identifiant horodaté + compteur au lieu d'un UUID v7 ; suffisant tant qu'il n'y a pas de fusion de shows.
pub fn new_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_micros()).unwrap_or(0);
    format!("{prefix}-{t:x}-{:x}", N.fetch_add(1, Ordering::Relaxed))
}

impl ShowStore {
    /// Show neuf : schéma, métadonnées, 6 groupes de base, aucun projecteur.
    pub fn new(name: &str) -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        conn.execute_batch(SCHEMA)?;
        conn.execute(
            "INSERT INTO show_meta(id, name, app_version) VALUES (?1, ?2, ?3)",
            params![new_id("show"), name, env!("CARGO_PKG_VERSION")],
        )?;
        let mut s = Self { conn, path: None, dirty: false };
        let patch = Patch { profiles: vec![], fixtures: vec![], groups: luma_model::default_groups() };
        s.save_patch(&patch)?;
        let fx = luma_model::factory_effects();
        let slots: Vec<Option<String>> = fx.iter().map(|e| Some(e.id.clone())).collect();
        s.save_effects(&fx, &slots)?;
        s.dirty = false;
        Ok(s)
    }

    /// Ouvre un fichier de show et le copie en mémoire (le fichier n'est ni verrouillé ni modifié).
    pub fn open(path: &Path) -> Result<Self> {
        let not_show = || StoreError::NotAShow(path.display().to_string());
        let src = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let version: i64 = src.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|_| not_show())?;
        let has_meta = src
            .query_row("SELECT 1 FROM sqlite_master WHERE type='table' AND name='show_meta'", [], |_| Ok(()))
            .optional()
            .map_err(|_| not_show())?
            .is_some();
        if !has_meta || version == 0 {
            return Err(not_show());
        }
        if version > SCHEMA_VERSION {
            return Err(StoreError::TooNew(version));
        }
        let mut conn = Connection::open_in_memory()?;
        {
            let backup = rusqlite::backup::Backup::new(&src, &mut conn)?;
            backup.run_to_completion(256, std::time::Duration::ZERO, None)?;
        }
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let bad: Option<String> = conn.query_row("PRAGMA foreign_key_check", [], |r| r.get(0)).optional()?;
        if let Some(table) = bad {
            return Err(StoreError::NotAShow(format!("{} (références cassées dans {table})", path.display())));
        }
        Ok(Self { conn, path: Some(path.to_path_buf()), dirty: false })
    }

    /// Enregistre de façon atomique : VACUUM INTO un temporaire voisin, puis renommage.
    pub fn save_as(&mut self, path: &Path) -> Result<()> {
        self.conn.execute(
            "UPDATE show_meta SET updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now'), app_version = ?1",
            params![env!("CARGO_PKG_VERSION")],
        )?;
        self.write_copy(path)?;
        self.path = Some(path.to_path_buf());
        self.dirty = false;
        Ok(())
    }

    /// Copie atomique du show courant (sauvegarde automatique) sans changer son chemin ni son état.
    pub fn write_copy(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension(format!("{EXTENSION}.tmp"));
        let _ = std::fs::remove_file(&tmp); // VACUUM INTO refuse une cible existante
        self.conn.execute("VACUUM INTO ?1", params![tmp.to_string_lossy()])?;
        std::fs::OpenOptions::new().write(true).open(&tmp)?.sync_all()?; // Windows : fsync exige un accès en écriture
        std::fs::rename(&tmp, path)?; // remplace la cible (MoveFileEx REPLACE_EXISTING sous Windows)
        Ok(())
    }

    /// Ouvre une copie de récupération comme un show non enregistré, rattaché à son fichier d'origine.
    pub fn open_recovered(copy: &Path, origin: Option<PathBuf>) -> Result<Self> {
        let mut s = Self::open(copy)?;
        s.path = origin;
        s.dirty = true;
        Ok(s)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn name(&self) -> Result<String> {
        Ok(self.conn.query_row("SELECT name FROM show_meta LIMIT 1", [], |r| r.get(0))?)
    }

    pub fn set_name(&mut self, name: &str) -> Result<()> {
        self.conn.execute("UPDATE show_meta SET name = ?1", params![name])?;
        self.dirty = true;
        Ok(())
    }

    pub fn load_patch(&self) -> Result<Patch> {
        let mut profiles = Vec::new();
        let mut st = self.conn.prepare(
            "SELECT id, manufacturer, model, kind, modes, source, source_license FROM profiles ORDER BY manufacturer, model",
        )?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, String>(4)?, r.get(5)?, r.get(6)?))
        })?;
        for row in rows {
            let (id, manufacturer, model, kind, modes, source, source_license) = row?;
            profiles.push(Profile { id, manufacturer, model, kind, modes: serde_json::from_str(&modes)?, source, source_license });
        }

        let mut st = self.conn.prepare(
            "SELECT id, profile_id, mode_name, name, patch_order, universe, address, footprint, pos2d_x, pos2d_y, settings
             FROM fixtures ORDER BY patch_order",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    Fixture {
                        id: r.get(0)?,
                        profile_id: r.get(1)?,
                        mode_name: r.get(2)?,
                        name: r.get(3)?,
                        patch_order: r.get(4)?,
                        universe: r.get(5)?,
                        address: r.get(6)?,
                        footprint: r.get(7)?,
                        pos2d_x: r.get(8)?,
                        pos2d_y: r.get(9)?,
                        settings: Default::default(),
                    },
                    r.get::<_, String>(10)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut fixtures = Vec::with_capacity(rows.len());
        for (mut f, settings) in rows {
            f.settings = serde_json::from_str(&settings)?; // '{}' des shows antérieurs = réglages par défaut
            fixtures.push(f);
        }

        let mut st = self.conn.prepare("SELECT id, code, name, sort_order, max_level FROM groups ORDER BY sort_order")?;
        let mut groups = st
            .query_map([], |r| {
                Ok(Group { id: r.get(0)?, code: r.get(1)?, name: r.get(2)?, sort_order: r.get(3)?, max_level: r.get(4)?, members: vec![] })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut st = self.conn.prepare("SELECT fixture_id FROM group_members WHERE group_id = ?1 ORDER BY position")?;
        for g in &mut groups {
            g.members = st.query_map(params![g.id], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        }
        Ok(Patch { profiles, fixtures, groups })
    }

    /// Remplace le patch du show (transaction unique). Les lignes existantes sont mises à jour
    /// en place (upsert) pour ne pas déclencher les ON DELETE CASCADE des séquences liées.
    pub fn save_patch(&mut self, patch: &Patch) -> Result<()> {
        patch.validate().map_err(|e| StoreError::Invalid(e.to_string()))?;
        let tx = self.conn.transaction()?;
        for p in &patch.profiles {
            tx.execute(
                "INSERT INTO profiles(id, manufacturer, model, kind, modes, source, source_license)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET manufacturer=excluded.manufacturer, model=excluded.model, kind=excluded.kind,
                   modes=excluded.modes, source=excluded.source, source_license=excluded.source_license,
                   updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
                params![p.id, p.manufacturer, p.model, p.kind, serde_json::to_string(&p.modes)?, p.source, p.source_license],
            )?;
        }
        // patch_order et sort_order sont UNIQUE : on décale d'abord pour éviter les collisions pendant la réécriture.
        tx.execute("UPDATE fixtures SET patch_order = -patch_order - 1000000", [])?;
        for f in &patch.fixtures {
            tx.execute(
                "INSERT INTO fixtures(id, profile_id, mode_name, name, patch_order, universe, address, footprint, pos2d_x, pos2d_y, settings)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET profile_id=excluded.profile_id, mode_name=excluded.mode_name, name=excluded.name,
                   patch_order=excluded.patch_order, universe=excluded.universe, address=excluded.address,
                   footprint=excluded.footprint, pos2d_x=excluded.pos2d_x, pos2d_y=excluded.pos2d_y, settings=excluded.settings,
                   updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
                params![
                    f.id,
                    f.profile_id,
                    f.mode_name,
                    f.name,
                    f.patch_order,
                    f.universe,
                    f.address,
                    f.footprint,
                    f.pos2d_x,
                    f.pos2d_y,
                    serde_json::to_string(&f.settings)?
                ],
            )?;
        }
        for g in &patch.groups {
            tx.execute(
                "INSERT INTO groups(id, code, name, sort_order, max_level) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(id) DO UPDATE SET code=excluded.code, name=excluded.name, sort_order=excluded.sort_order,
                   max_level=excluded.max_level, updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
                params![g.id, g.code, g.name, g.sort_order, g.max_level],
            )?;
        }
        tx.execute("DELETE FROM group_members", [])?;
        for g in &patch.groups {
            for (i, fid) in g.members.iter().enumerate() {
                tx.execute(
                    "INSERT INTO group_members(group_id, fixture_id, position) VALUES (?1, ?2, ?3)",
                    params![g.id, fid, i as i64],
                )?;
            }
        }
        // Suppressions : ce qui n'est plus dans le patch.
        let ids = |v: Vec<&String>| serde_json::to_string(&v);
        tx.execute(
            "DELETE FROM fixtures WHERE id NOT IN (SELECT value FROM json_each(?1))",
            params![ids(patch.fixtures.iter().map(|f| &f.id).collect())?],
        )?;
        tx.execute(
            "DELETE FROM groups WHERE id NOT IN (SELECT value FROM json_each(?1))",
            params![ids(patch.groups.iter().map(|g| &g.id).collect())?],
        )?;
        tx.execute("DELETE FROM profiles WHERE id NOT IN (SELECT profile_id FROM fixtures)", [])?;
        tx.commit()?;
        self.dirty = true;
        Ok(())
    }

    /// Mémoires du show (une mémoire = une ligne `memories` + son cue 1 qui porte les valeurs partielles).
    pub fn load_memories(&self) -> Result<Vec<Memory>> {
        let mut st = self.conn.prepare(
            "SELECT m.id, m.page, m.col, m.row, m.name, m.fade_ms, m.behavior, c.values_json, m.pad_color
             FROM memories m LEFT JOIN cues c ON c.memory_id = m.id AND c.position = 1
             ORDER BY m.page, m.col, m.row",
        )?;
        let rows = st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u8>(1)?,
                r.get::<_, u8>(2)?,
                r.get::<_, u8>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, u32>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, Option<String>>(8)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, page, col, row, name, fade_ms, behavior, values, pad_color) = row?;
            let behavior = serde_json::from_value(serde_json::Value::String(behavior))?;
            let values = values.map(|v| serde_json::from_str(&v)).transpose()?.unwrap_or_default();
            let pad_color = pad_color.as_deref().and_then(luma_model::Rgb::parse); // format garanti par le CHECK de la table
            out.push(Memory { id, page, col, row, name, fade_ms, behavior, pad_color, values });
        }
        Ok(out)
    }

    /// Remplace toutes les mémoires du show (transaction unique).
    pub fn save_memories(&mut self, memories: &[Memory]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM memories", [])?; // les cues suivent (ON DELETE CASCADE)
        for m in memories {
            let behavior = serde_json::to_value(m.behavior)?.as_str().unwrap_or("toggle").to_string();
            tx.execute(
                "INSERT INTO memories(id, page, col, row, name, fade_ms, behavior, pad_color) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![m.id, m.page, m.col, m.row, m.name, m.fade_ms, behavior, m.pad_color.map(|c| c.hex())],
            )?;
            tx.execute(
                "INSERT INTO cues(id, memory_id, position, values_json) VALUES (?1, ?2, 1, ?3)",
                params![format!("{}-c1", m.id), m.id, serde_json::to_string(&m.values)?],
            )?;
        }
        tx.commit()?;
        self.dirty = true;
        Ok(())
    }

    /// Effets du show et affectation des boutons E1–E8 (8 entrées).
    pub fn load_effects(&self) -> Result<(Vec<Effect>, Vec<Option<String>>)> {
        let mut st = self.conn.prepare("SELECT id, name, layers, is_factory FROM effects ORDER BY name")?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, bool>(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut effects = Vec::with_capacity(rows.len());
        for (id, name, layers, factory) in rows {
            effects.push(Effect { id, name, layers: serde_json::from_str(&layers)?, factory });
        }
        let mut slots = vec![None; 8];
        let mut st = self.conn.prepare("SELECT slot, effect_id FROM effect_slots")?;
        for row in st.query_map([], |r| Ok((r.get::<_, u8>(0)?, r.get::<_, Option<String>>(1)?)))? {
            let (slot, id) = row?;
            slots[slot as usize - 1] = id; // 1..=8 garanti par le CHECK de la table
        }
        Ok((effects, slots))
    }

    /// Remplace effets et boutons (transaction unique).
    pub fn save_effects(&mut self, effects: &[Effect], slots: &[Option<String>]) -> Result<()> {
        if slots.len() != 8 {
            return Err(StoreError::Invalid("il faut exactement 8 boutons d'effet".into()));
        }
        for e in effects {
            e.check().map_err(StoreError::Invalid)?;
        }
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM effect_slots", [])?;
        tx.execute("DELETE FROM effects", [])?;
        for e in effects {
            let kind = e.layers.first().map(|l| serde_json::to_value(l.shape)).transpose()?.and_then(|v| v.as_str().map(String::from));
            tx.execute(
                "INSERT INTO effects(id, name, kind, layers, is_factory) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![e.id, e.name, kind.unwrap_or_default(), serde_json::to_string(&e.layers)?, e.factory],
            )?;
        }
        for (i, id) in slots.iter().enumerate() {
            tx.execute("INSERT INTO effect_slots(slot, effect_id) VALUES (?1, ?2)", params![i as i64 + 1, id])?;
        }
        tx.commit()?;
        self.dirty = true;
        Ok(())
    }

    pub fn load_playlist(&self) -> Result<Vec<PlaylistItem>> {
        let mut st = self.conn.prepare(
            "SELECT id, kind, title, path_rel, path_abs, duration_ms, volume, loop, fade_in_ms, fade_out_ms, light_mode, ai_settings
             FROM playlist_items ORDER BY sort_order",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, String>(11)?,
                    PlaylistItem {
                        id: String::new(),
                        kind: MediaKind::Pause,
                        title: r.get(2)?,
                        path_rel: r.get(3)?,
                        path_abs: r.get(4)?,
                        duration_ms: r.get::<_, Option<i64>>(5)?.map(|d| d.max(0) as u64),
                        volume: r.get(6)?,
                        looped: r.get(7)?,
                        fade_in_ms: r.get(8)?,
                        fade_out_ms: r.get(9)?,
                        light_mode: LightMode::Manual,
                        ai_settings: None,
                    },
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, kind, mode, ai, item) in rows {
            // Vidéo, image et web (lots suivants) ne sont pas encore lus : ignorés plutôt que mal joués.
            let Ok(kind) = serde_json::from_value::<MediaKind>(serde_json::Value::String(kind)) else { continue };
            let light_mode = serde_json::from_value(serde_json::Value::String(mode)).unwrap_or_default();
            // '{}' (valeur par défaut du schéma) = réglages généraux du show.
            let ai_settings = serde_json::from_str::<AiSettings>(&ai).ok();
            out.push(PlaylistItem { id, kind, light_mode, ai_settings, ..item });
        }
        Ok(out)
    }

    /// Remplace la playlist (transaction unique) ; l'ordre de la liste fait foi.
    /// Les lignes existantes sont mises à jour en place (upsert) : une suppression déclencherait le
    /// ON DELETE CASCADE des séquences du média.
    pub fn save_playlist(&mut self, items: &[PlaylistItem]) -> Result<()> {
        for i in items {
            i.check().map_err(StoreError::Invalid)?;
        }
        let tx = self.conn.transaction()?;
        // sort_order est UNIQUE : on décale d'abord ; les éventuelles lignes d'autres types restent après la playlist.
        tx.execute("UPDATE playlist_items SET sort_order = sort_order + 1000000", [])?;
        for (n, i) in items.iter().enumerate() {
            let kind = serde_json::to_value(i.kind)?.as_str().unwrap_or("pause").to_string();
            let mode = serde_json::to_value(i.light_mode)?.as_str().unwrap_or("manual").to_string();
            let ai = match &i.ai_settings {
                Some(a) => serde_json::to_string(a)?,
                None => "{}".into(),
            };
            tx.execute(
                "INSERT INTO playlist_items(id, sort_order, kind, title, path_rel, path_abs, duration_ms, volume, loop, fade_in_ms, fade_out_ms, light_mode, ai_settings)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT(id) DO UPDATE SET sort_order=excluded.sort_order, kind=excluded.kind, title=excluded.title,
                   path_rel=excluded.path_rel, path_abs=excluded.path_abs, duration_ms=excluded.duration_ms, volume=excluded.volume,
                   loop=excluded.loop, fade_in_ms=excluded.fade_in_ms, fade_out_ms=excluded.fade_out_ms,
                   light_mode=excluded.light_mode, ai_settings=excluded.ai_settings,
                   updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
                params![i.id, n as i64, kind, i.title, i.path_rel, i.path_abs, i.duration_ms.map(|d| d as i64), i.volume, i.looped, i.fade_in_ms, i.fade_out_ms, mode, ai],
            )?;
        }
        tx.execute(
            "DELETE FROM playlist_items WHERE kind IN ('audio', 'pause') AND id NOT IN (SELECT value FROM json_each(?1))",
            params![serde_json::to_string(&items.iter().map(|i| &i.id).collect::<Vec<_>>())?],
        )?;
        tx.commit()?;
        self.dirty = true;
        Ok(())
    }

    /// Séquence lumière d'un média, s'il en a une.
    pub fn load_sequence(&self, item_id: &str) -> Result<Option<Sequence>> {
        let Some((id, default_block_ms)) = self
            .conn
            .query_row("SELECT id, default_block_ms FROM sequences WHERE playlist_item_id = ?1", params![item_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))
            .optional()?
        else {
            return Ok(None);
        };
        let mut st = self.conn.prepare("SELECT id, kind, group_id, fixture_id FROM seq_tracks WHERE sequence_id = ?1 ORDER BY sort_order")?;
        let rows = st
            .query_map(params![id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut blocks_st = self.conn.prepare(
            "SELECT id, start_ms, duration_ms, kind, payload, intensity, fade_in_ms, fade_out_ms, interpolation, locked
             FROM seq_blocks WHERE track_id = ?1 ORDER BY start_ms, id",
        )?;
        let mut tracks = Vec::with_capacity(rows.len());
        for (tid, kind, group_id, fixture_id) in rows {
            let target = match (kind.as_str(), group_id, fixture_id) {
                ("group", Some(group_id), _) => TrackTarget::Group { group_id },
                ("fixture", _, Some(fixture_id)) => TrackTarget::Fixture { fixture_id },
                ("effect", _, _) => TrackTarget::Effect,
                _ => continue, // piste « recorded » d'une version future : ignorée
            };
            let raw = blocks_st
                .query_map(params![tid], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, u8>(5)?,
                        r.get::<_, u32>(6)?,
                        r.get::<_, u32>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, bool>(9)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let mut blocks = Vec::with_capacity(raw.len());
            for (bid, start, dur, kind, payload, intensity, fade_in_ms, fade_out_ms, interp, locked) in raw {
                let mut v: serde_json::Value = serde_json::from_str(&payload)?;
                v["kind"] = serde_json::Value::String(kind);
                blocks.push(Block {
                    id: bid,
                    start_ms: start.max(0) as u64,
                    duration_ms: dur.max(1) as u64,
                    kind: serde_json::from_value(v)?,
                    intensity,
                    fade_in_ms,
                    fade_out_ms,
                    interpolation: serde_json::from_value(serde_json::Value::String(interp))?,
                    locked,
                });
            }
            tracks.push(SeqTrack { id: tid, target, blocks });
        }
        Ok(Some(Sequence { id, item_id: item_id.into(), default_block_ms, tracks }))
    }

    /// Remplace la séquence du média (transaction unique). `None` la supprime.
    pub fn save_sequence(&mut self, item_id: &str, seq: Option<&Sequence>) -> Result<()> {
        if let Some(s) = seq {
            s.check().map_err(StoreError::Invalid)?;
        }
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM sequences WHERE playlist_item_id = ?1", params![item_id])?;
        if let Some(s) = seq {
            tx.execute("INSERT INTO sequences(id, playlist_item_id, default_block_ms) VALUES (?1, ?2, ?3)", params![s.id, item_id, s.default_block_ms])?;
            for (n, t) in s.tracks.iter().enumerate() {
                let (kind, g, f) = match &t.target {
                    TrackTarget::Group { group_id } => ("group", Some(group_id), None),
                    TrackTarget::Fixture { fixture_id } => ("fixture", None, Some(fixture_id)),
                    TrackTarget::Effect => ("effect", None, None),
                };
                tx.execute(
                    "INSERT INTO seq_tracks(id, sequence_id, kind, group_id, fixture_id, sort_order) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![t.id, s.id, kind, g, f, n as i64],
                )?;
                for b in &t.blocks {
                    let mut v = serde_json::to_value(&b.kind)?;
                    let kind = v.get("kind").and_then(|k| k.as_str()).unwrap_or("black").to_string();
                    if let Some(o) = v.as_object_mut() {
                        o.remove("kind");
                    }
                    let interp = serde_json::to_value(b.interpolation)?.as_str().unwrap_or("linear").to_string();
                    tx.execute(
                        "INSERT INTO seq_blocks(id, track_id, start_ms, duration_ms, kind, payload, intensity, fade_in_ms, fade_out_ms, interpolation, locked)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                        params![b.id, t.id, b.start_ms as i64, b.duration_ms as i64, kind, v.to_string(), b.intensity, b.fade_in_ms, b.fade_out_ms, interp, b.locked],
                    )?;
                }
            }
        }
        tx.commit()?;
        self.dirty = true;
        Ok(())
    }

    /// Réglage du show (table show_settings), en JSON.
    pub fn setting<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let raw: Option<String> = self.conn.query_row("SELECT value FROM show_settings WHERE key = ?1", params![key], |r| r.get(0)).optional()?;
        Ok(raw.and_then(|r| serde_json::from_str(&r).ok()))
    }

    pub fn set_setting<T: serde::Serialize>(&mut self, key: &str, value: &T) -> Result<()> {
        self.conn.execute(
            "INSERT INTO show_settings(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            params![key, serde_json::to_string(value)?],
        )?;
        self.dirty = true;
        Ok(())
    }

    pub fn load_positions(&self) -> Result<Vec<Position>> {
        let mut st = self.conn.prepare("SELECT id, name, values_json FROM positions ORDER BY created_at, id")?;
        let rows = st
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, name, values) in rows {
            out.push(Position { id, name, values: serde_json::from_str(&values)? });
        }
        Ok(out)
    }

    pub fn save_positions(&mut self, positions: &[Position]) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM positions", [])?;
        for p in positions {
            tx.execute(
                "INSERT INTO positions(id, name, values_json) VALUES (?1, ?2, ?3)",
                params![p.id, p.name, serde_json::to_string(&p.values)?],
            )?;
        }
        tx.commit()?;
        self.dirty = true;
        Ok(())
    }

    /// Alerte de chevauchement calculée par la base (vue v_address_overlaps).
    pub fn overlaps(&self) -> Result<Vec<(String, String)>> {
        let mut st = self.conn.prepare("SELECT fixture_a, fixture_b FROM v_address_overlaps ORDER BY fixture_a, fixture_b")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use luma_model::builtin_profiles;

    fn sample() -> Patch {
        let rgb = builtin_profiles().into_iter().find(|p| p.id == "generic-rgb").unwrap();
        let mut groups = luma_model::default_groups();
        let fixtures: Vec<Fixture> = (0..4)
            .map(|i| Fixture {
                id: format!("fx{i}"),
                profile_id: rgb.id.clone(),
                mode_name: rgb.modes[0].name.clone(),
                name: format!("PAR face {}", i + 1),
                patch_order: i,
                universe: 1,
                address: 1 + 3 * i as u16,
                footprint: 3,
                pos2d_x: i as f32 * 0.25,
                pos2d_y: 0.75,
                settings: Default::default(),
            })
            .collect();
        groups[0].members = fixtures.iter().map(|f| f.id.clone()).collect();
        Patch { profiles: vec![rgb], fixtures, groups }
    }

    #[test]
    fn new_show_has_six_groups_and_no_fixture() {
        let s = ShowStore::new("Essai").unwrap();
        let p = s.load_patch().unwrap();
        assert_eq!(p.groups.len(), 6);
        assert!(p.fixtures.is_empty());
        assert_eq!(s.name().unwrap(), "Essai");
        assert!(!s.is_dirty());
    }

    #[test]
    fn save_and_reopen_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("concert.lumashow");
        let mut s = ShowStore::new("Concert").unwrap();
        s.save_patch(&sample()).unwrap();
        assert!(s.is_dirty());
        s.save_as(&file).unwrap();
        assert!(!s.is_dirty());
        assert!(!file.with_extension("lumashow.tmp").exists());

        let back = ShowStore::open(&file).unwrap();
        assert_eq!(back.load_patch().unwrap(), sample());
        assert_eq!(back.name().unwrap(), "Concert");
        // Pas de fichiers annexes : le show se copie tel quel.
        assert!(!dir.path().join("concert.lumashow-wal").exists());
    }

    #[test]
    fn saving_over_an_existing_file_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.lumashow");
        let mut s = ShowStore::new("A").unwrap();
        s.save_as(&file).unwrap();
        let mut p = sample();
        p.fixtures.truncate(2);
        p.groups[0].members.truncate(2);
        s.save_patch(&p).unwrap();
        s.save_as(&file).unwrap();
        assert_eq!(ShowStore::open(&file).unwrap().load_patch().unwrap().fixtures.len(), 2);
    }

    #[test]
    fn editing_keeps_rows_and_removes_deleted_ones() {
        let mut s = ShowStore::new("B").unwrap();
        let mut p = sample();
        s.save_patch(&p).unwrap();
        p.fixtures[0].address = 100;
        p.fixtures.remove(3);
        p.groups[0].members.retain(|m| m != "fx3");
        s.save_patch(&p).unwrap();
        let back = s.load_patch().unwrap();
        assert_eq!(back.fixtures.len(), 3);
        assert_eq!(back.fixtures[0].address, 100);
        assert_eq!(back.groups[0].members, vec!["fx0", "fx1", "fx2"]);
    }

    #[test]
    fn invalid_patch_is_refused_and_db_unchanged() {
        let mut s = ShowStore::new("C").unwrap();
        let mut p = sample();
        p.fixtures[0].address = 600;
        assert!(matches!(s.save_patch(&p), Err(StoreError::Invalid(_))));
        assert!(s.load_patch().unwrap().fixtures.is_empty());
    }

    #[test]
    fn opening_a_non_show_file_fails_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("x.lumashow");
        std::fs::write(&f, b"pas une base de donnees, juste du texte assez long pour SQLite").unwrap();
        assert!(ShowStore::open(&f).is_err());
        let other = dir.path().join("autre.lumashow");
        Connection::open(&other).unwrap().execute_batch("CREATE TABLE t(x)").unwrap();
        assert!(matches!(ShowStore::open(&other), Err(StoreError::NotAShow(_))));
    }

    #[test]
    fn copy_does_not_change_state_and_recovered_show_is_unsaved() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("recovery").join("current.lumashow");
        let origin = dir.path().join("concert.lumashow");
        let mut s = ShowStore::new("Concert").unwrap();
        s.save_patch(&sample()).unwrap();
        s.write_copy(&copy).unwrap();
        assert!(s.is_dirty() && s.path().is_none(), "la copie ne vaut pas enregistrement");
        let r = ShowStore::open_recovered(&copy, Some(origin.clone())).unwrap();
        assert_eq!(r.load_patch().unwrap(), sample());
        assert!(r.is_dirty());
        assert_eq!(r.path(), Some(origin.as_path()));
    }

    #[test]
    fn memories_roundtrip_and_constraints() {
        use luma_model::{MemBehavior, MemValue, Rgb};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("m.lumashow");
        let mut s = ShowStore::new("M").unwrap();
        let m = Memory {
            id: "mem-1".into(),
            page: 2,
            col: 3,
            row: 4,
            name: "Ballade".into(),
            fade_ms: 1500,
            behavior: MemBehavior::FlashSolo,
            pad_color: Some(Rgb::new(1, 2, 3)),
            values: [("fx0".to_string(), MemValue { color: Some(Rgb::new(0, 64, 255)), level: None })].into_iter().collect(),
        };
        s.save_memories(std::slice::from_ref(&m)).unwrap();
        s.save_as(&file).unwrap();
        assert_eq!(ShowStore::open(&file).unwrap().load_memories().unwrap(), vec![m.clone()]);
        // Deux mémoires sur le même pad : refusé par la base, rien n'est écrit.
        let dup = Memory { id: "mem-2".into(), ..m.clone() };
        assert!(s.save_memories(&[m.clone(), dup]).is_err());
        assert_eq!(s.load_memories().unwrap(), vec![m]);
    }

    #[test]
    fn mover_settings_effects_and_positions_roundtrip() {
        use luma_model::{FixtureSettings, PanTilt};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("fx.lumashow");
        let mut s = ShowStore::new("FX").unwrap();
        let (fx, slots) = s.load_effects().unwrap();
        assert_eq!(fx.len(), 8, "un show neuf a les effets d'usine");
        assert!(slots.iter().all(Option::is_some), "rangés sur E1 à E8");

        let mut p = sample();
        p.fixtures[0].settings = FixtureSettings { invert_pan: true, swap: true, tilt_min: 10, tilt_max: 90, ..Default::default() };
        s.save_patch(&p).unwrap();
        let mut slots2 = slots.clone();
        slots2[7] = None;
        let mine = Effect { id: "mon-fx".into(), name: "Mon effet".into(), factory: false, ..fx[0].clone() };
        let mut all = fx.clone();
        all.push(mine);
        s.save_effects(&all, &slots2).unwrap();
        let pos = Position { id: "p1".into(), name: "Public".into(), values: [("fx0".to_string(), PanTilt { pan: 0.2, tilt: 0.8 })].into_iter().collect() };
        s.save_positions(std::slice::from_ref(&pos)).unwrap();
        s.save_as(&file).unwrap();

        let back = ShowStore::open(&file).unwrap();
        assert_eq!(back.load_patch().unwrap(), p);
        let (fx_back, slots_back) = back.load_effects().unwrap();
        assert_eq!(fx_back.len(), 9);
        assert_eq!(slots_back, slots2);
        assert_eq!(back.load_positions().unwrap(), vec![pos]);
        // Noms d'effet en double : refusé par la base, rien n'est écrit.
        let dup = Effect { id: "autre".into(), ..all[8].clone() };
        let mut bad = all.clone();
        bad.push(dup);
        assert!(s.save_effects(&bad, &slots2).is_err());
        assert_eq!(s.load_effects().unwrap().0.len(), 9);
    }

    #[test]
    fn sequence_survives_playlist_edits_and_save_and_goes_with_its_media() {
        use luma_model::{Block, BlockKind, Interp, Rgb, SeqTrack, Sequence, TrackTarget};
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("s.lumashow");
        let mut s = ShowStore::new("S").unwrap();
        let song = PlaylistItem {
            id: "a".into(),
            kind: MediaKind::Audio,
            title: "Morceau".into(),
            path_rel: None,
            path_abs: Some("C:/m.wav".into()),
            duration_ms: None,
            volume: 100,
            looped: false,
            fade_in_ms: 0,
            fade_out_ms: 0,
            light_mode: luma_model::LightMode::Sequence,
            ai_settings: None,
        };
        s.save_playlist(std::slice::from_ref(&song)).unwrap();
        let block = |id: &str, start: u64, kind: BlockKind| Block { id: id.into(), start_ms: start, duration_ms: 2000, kind, intensity: 80, fade_in_ms: 500, fade_out_ms: 0, interpolation: Interp::Smooth, locked: id == "b2" };
        let seq = Sequence {
            id: "seq1".into(),
            item_id: "a".into(),
            default_block_ms: 2000,
            tracks: vec![
                SeqTrack {
                    id: "t1".into(),
                    target: TrackTarget::Group { group_id: "grp-A".into() },
                    blocks: vec![block("b1", 0, BlockKind::Color { color: Rgb::new(255, 0, 0) }), block("b2", 2000, BlockKind::Recorded { color: Rgb::new(0, 0, 255), keyframes: vec![(0, 10), (1000, 90)] })],
                },
                SeqTrack { id: "t2".into(), target: TrackTarget::Effect, blocks: vec![block("b3", 0, BlockKind::Effect { effect_id: "fx-1".into() })] },
            ],
        };
        s.save_sequence("a", Some(&seq)).unwrap();
        // Modifier la playlist puis enregistrer ne doit pas effacer la séquence (cascade).
        s.save_playlist(&[PlaylistItem { volume: 50, ..song.clone() }]).unwrap();
        s.save_as(&file).unwrap();
        let back = ShowStore::open(&file).unwrap();
        assert_eq!(back.load_sequence("a").unwrap(), Some(seq));
        assert_eq!(back.load_playlist().unwrap()[0].light_mode, luma_model::LightMode::Sequence);
        // Retirer le média retire sa séquence.
        s.save_playlist(&[]).unwrap();
        assert_eq!(s.load_sequence("a").unwrap(), None);
    }

    #[test]
    fn playlist_roundtrip_keeps_order_and_refuses_bad_items() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("p.lumashow");
        let mut s = ShowStore::new("P").unwrap();
        let song = PlaylistItem {
            id: "a".into(),
            kind: MediaKind::Audio,
            title: "Ouverture".into(),
            path_rel: Some("medias/ouverture.mp3".into()),
            path_abs: Some("C:/Shows/medias/ouverture.mp3".into()),
            duration_ms: Some(183_000),
            volume: 80,
            looped: false,
            fade_in_ms: 0,
            fade_out_ms: 3000,
            light_mode: luma_model::LightMode::Ai,
            ai_settings: Some(luma_model::AiSettings { nervousness: 80, ..Default::default() }),
        };
        let pause = PlaylistItem { id: "b".into(), kind: MediaKind::Pause, title: "Entracte".into(), path_rel: None, path_abs: None, duration_ms: None, volume: 100, ..song.clone() };
        let list = vec![pause.clone(), song.clone()];
        s.save_playlist(&list).unwrap();
        s.save_as(&file).unwrap();
        assert_eq!(ShowStore::open(&file).unwrap().load_playlist().unwrap(), list);
        let bad = PlaylistItem { path_rel: None, path_abs: None, ..song };
        assert!(s.save_playlist(&[bad]).is_err());
        assert_eq!(s.load_playlist().unwrap(), list, "rien n'a changé");
    }

    #[test]
    fn db_overlap_view_matches_model() {
        let mut s = ShowStore::new("D").unwrap();
        let mut p = sample();
        p.fixtures[1].address = 2; // chevauche fx0 (1..3)
        s.save_patch(&p).unwrap();
        assert_eq!(s.overlaps().unwrap(), p.overlaps());
    }
}
