//! Bibliothèque locale de profils projecteurs (library.db), indépendante des shows.

use crate::{Result, StoreError};
use luma_model::Profile;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

/// Base de profils partagée entre les shows. Les shows conservent leur propre copie de profil.
pub struct FixtureLibrary {
    conn: Connection,
}

impl FixtureLibrary {
    /// Ouvre ou initialise la bibliothèque au chemin demandé.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        Self::initialize(conn)
    }

    /// Base éphémère, principalement destinée aux tests.
    pub fn in_memory() -> Result<Self> {
        Self::initialize(Connection::open_in_memory()?)
    }

    fn initialize(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS library_meta (
               key TEXT PRIMARY KEY,
               value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS fixture_profiles (
               id TEXT PRIMARY KEY,
               manufacturer TEXT NOT NULL,
               model TEXT NOT NULL,
               kind TEXT NOT NULL,
               profile_json TEXT NOT NULL CHECK (json_valid(profile_json)),
               source TEXT NOT NULL,
               source_license TEXT,
               updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
               UNIQUE(manufacturer, model, source)
             );
             CREATE VIRTUAL TABLE IF NOT EXISTS fixture_profiles_fts USING fts5(
               id UNINDEXED, manufacturer, model, kind,
               tokenize = 'unicode61 remove_diacritics 2'
             );
             INSERT OR IGNORE INTO library_meta(key, value) VALUES ('schema_version', '1');"
        )?;
        Ok(Self { conn })
    }

    /// Ajoute ou remplace un profil et actualise l'index FTS5 dans une transaction.
    pub fn upsert_profile(&mut self, profile: &Profile) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO fixture_profiles(id, manufacturer, model, kind, profile_json, source, source_license)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET manufacturer=excluded.manufacturer, model=excluded.model,
               kind=excluded.kind, profile_json=excluded.profile_json, source=excluded.source,
               source_license=excluded.source_license,
               updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            params![profile.id, profile.manufacturer, profile.model, profile.kind,
                serde_json::to_string(profile)?, profile.source, profile.source_license],
        )?;
        tx.execute("DELETE FROM fixture_profiles_fts WHERE id = ?1", params![profile.id])?;
        tx.execute(
            "INSERT INTO fixture_profiles_fts(id, manufacturer, model, kind) VALUES (?1, ?2, ?3, ?4)",
            params![profile.id, profile.manufacturer, profile.model, profile.kind],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Recherche plein texte. Les termes sont combinés en AND et échappés comme phrases FTS.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Profile>> {
        let terms: Vec<String> = query.split_whitespace()
            .filter(|s| !s.is_empty())
            .map(|s| format!("\"{}\"", s.replace('"', "\"\"")))
            .collect();
        if limit == 0 { return Ok(vec![]); }
        let cap = limit.min(500) as i64;
        let json_rows: Vec<String> = if terms.is_empty() {
            let mut st = self.conn.prepare(
                "SELECT profile_json FROM fixture_profiles ORDER BY manufacturer, model LIMIT ?1"
            )?;
            st.query_map(params![cap], |r| r.get::<_, String>(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?
        } else {
            let expression = terms.join(" AND ");
            let mut st = self.conn.prepare(
                "SELECT p.profile_json FROM fixture_profiles_fts f
                 JOIN fixture_profiles p ON p.id = f.id
                 WHERE fixture_profiles_fts MATCH ?1
                 ORDER BY bm25(fixture_profiles_fts), p.manufacturer, p.model LIMIT ?2"
            )?;
            st.query_map(params![expression, cap], |r| r.get::<_, String>(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?
        };
        json_rows.into_iter().map(|json| {
            serde_json::from_str(&json).map_err(StoreError::from)
        }).collect()
    }

    pub fn get(&self, id: &str) -> Result<Option<Profile>> {
        let json: Option<String> = self.conn.query_row(
            "SELECT profile_json FROM fixture_profiles WHERE id = ?1", params![id], |r| r.get(0)
        ).optional()?;
        json.map(|s| serde_json::from_str(&s).map_err(StoreError::from)).transpose()
    }

    pub fn len(&self) -> Result<usize> {
        Ok(self.conn.query_row("SELECT count(*) FROM fixture_profiles", [], |r| r.get::<_, i64>(0))? as usize)
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use luma_model::builtin_profiles;

    #[test]
    fn fts5_search_returns_matching_profiles() {
        let mut library = FixtureLibrary::in_memory().unwrap();
        for profile in builtin_profiles() {
            library.upsert_profile(&profile).unwrap();
        }
        let results = library.search("Gradateur", 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "generic-dimmer");
        assert_eq!(library.get("generic-dimmer").unwrap().unwrap().model, "Gradateur");
        assert_eq!(library.len().unwrap(), 4);
    }

    #[test]
    fn updating_profile_replaces_the_search_document() {
        let mut library = FixtureLibrary::in_memory().unwrap();
        let mut profile = builtin_profiles().into_iter().find(|p| p.id == "generic-rgb").unwrap();
        library.upsert_profile(&profile).unwrap();
        profile.model = "Projecteur trichromie".into();
        library.upsert_profile(&profile).unwrap();
        assert_eq!(library.len().unwrap(), 1);
        assert!(library.search("trichromie", 10).unwrap().iter().any(|p| p.id == profile.id));
        assert!(library.search("PAR RGB", 10).unwrap().is_empty());
    }

    #[test]
    fn empty_query_lists_profiles() {
        let mut library = FixtureLibrary::in_memory().unwrap();
        for profile in builtin_profiles() { library.upsert_profile(&profile).unwrap(); }
        assert_eq!(library.search("", 10).unwrap().len(), 4);
    }

    #[test]
    fn zero_limit_returns_no_results() {
        let library = FixtureLibrary::in_memory().unwrap();
        assert!(library.search("fixture", 0).unwrap().is_empty());
    }
}
