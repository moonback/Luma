//! Fichier de show Luma (*.lumashow, SQLite). Schéma unique : replica/schema.sql.
//!
//! Le show est édité dans une copie en mémoire ; « Enregistrer » fait `VACUUM INTO` un fichier
//! temporaire voisin puis le renomme : un fichier de show n'est jamais à moitié écrit.
//! shortcut: copie de travail en mémoire, pas encore d'autosave dans %LOCALAPPDATA%\Luma\recovery
//! (architecture.md § 6.3) ; à ajouter avant tout usage en spectacle.

use luma_model::{Fixture, Group, Memory, Patch, Profile};
use rusqlite::{params, Connection, OptionalExtension};
use std::fmt;
use std::path::{Path, PathBuf};

const SCHEMA: &str = include_str!("../../../replica/schema.sql");
pub const SCHEMA_VERSION: i64 = 1;
pub const EXTENSION: &str = "lumashow";

pub mod library;
pub mod qxf;
pub mod ofl;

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
            "SELECT id, manufacturer, model, kind, modes, wheels, source, source_license FROM profiles ORDER BY manufacturer, model",
        )?;
        let rows = st.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, String>(4)?, r.get::<_, String>(5)?, r.get(6)?, r.get(7)?))
        })?;
        for row in rows {
            let (id, manufacturer, model, kind, modes, wheels, source, source_license) = row?;
            profiles.push(Profile {
                id, manufacturer, model, kind,
                modes: serde_json::from_str(&modes)?,
                wheels: serde_json::from_str(&wheels)?,
                source, source_license,
            });
        }

        let mut st = self.conn.prepare(
            "SELECT id, profile_id, mode_name, name, patch_order, universe, address, footprint, pos2d_x, pos2d_y
             FROM fixtures ORDER BY patch_order",
        )?;
        let fixtures = st
            .query_map([], |r| {
                Ok(Fixture {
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
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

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
                "INSERT INTO profiles(id, manufacturer, model, kind, modes, wheels, source, source_license)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET manufacturer=excluded.manufacturer, model=excluded.model, kind=excluded.kind,
                   modes=excluded.modes, wheels=excluded.wheels, source=excluded.source, source_license=excluded.source_license,
                   updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
                params![p.id, p.manufacturer, p.model, p.kind, serde_json::to_string(&p.modes)?, serde_json::to_string(&p.wheels)?, p.source, p.source_license],
            )?;
        }
        // patch_order et sort_order sont UNIQUE : on décale d'abord pour éviter les collisions pendant la réécriture.
        tx.execute("UPDATE fixtures SET patch_order = -patch_order - 1000000", [])?;
        for f in &patch.fixtures {
            tx.execute(
                "INSERT INTO fixtures(id, profile_id, mode_name, name, patch_order, universe, address, footprint, pos2d_x, pos2d_y)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(id) DO UPDATE SET profile_id=excluded.profile_id, mode_name=excluded.mode_name, name=excluded.name,
                   patch_order=excluded.patch_order, universe=excluded.universe, address=excluded.address,
                   footprint=excluded.footprint, pos2d_x=excluded.pos2d_x, pos2d_y=excluded.pos2d_y,
                   updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
                params![f.id, f.profile_id, f.mode_name, f.name, f.patch_order, f.universe, f.address, f.footprint, f.pos2d_x, f.pos2d_y],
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
            "SELECT m.id, m.page, m.col, m.row, m.name, m.fade_ms, m.behavior, c.values_json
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
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, page, col, row, name, fade_ms, behavior, values) = row?;
            let behavior = serde_json::from_value(serde_json::Value::String(behavior))?;
            let values = values.map(|v| serde_json::from_str(&v)).transpose()?.unwrap_or_default();
            out.push(Memory { id, page, col, row, name, fade_ms, behavior, values });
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
                "INSERT INTO memories(id, page, col, row, name, fade_ms, behavior) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![m.id, m.page, m.col, m.row, m.name, m.fade_ms, behavior],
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
            })
            .collect();
        groups[0].members = fixtures.iter().map(|f| f.id.clone()).collect();
        Patch { profiles: vec![rgb], fixtures, groups }
    }

    #[test]
    fn advanced_profile_metadata_roundtrips_in_show_database() {
        let mut patch = sample();
        let profile = &mut patch.profiles[0];
        profile.modes[0].channels[0].ranges.push(luma_model::ChannelRange {
            from: 0,
            to: 15,
            name: "Noir".into(),
        });
        profile.wheels.insert(
            "color".into(),
            vec![luma_model::WheelSlot {
                name: "Rouge".into(),
                color: Some(luma_model::Rgb::new(255, 0, 0)),
                from: 16,
                to: 31,
            }],
        );
        let mut store = ShowStore::new("Profil avancé").unwrap();
        store.save_patch(&patch).unwrap();
        assert_eq!(store.load_patch().unwrap(), patch);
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
    fn db_overlap_view_matches_model() {
        let mut s = ShowStore::new("D").unwrap();
        let mut p = sample();
        p.fixtures[1].address = 2; // chevauche fx0 (1..3)
        s.save_patch(&p).unwrap();
        assert_eq!(s.overlaps().unwrap(), p.overlaps());
    }
}
