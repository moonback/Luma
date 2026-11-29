-- Luma : schéma d'un fichier de show (*.lumashow, SQLite).
-- Mono-utilisateur local : pas de colonne propriétaire ni de RLS (accès = permissions du fichier).
-- IDs : UUID v7 en TEXT générés par l'application. Dates : TEXT ISO-8601 UTC. Temps du show : INTEGER ms.
-- À ouvrir avec PRAGMA foreign_keys = ON. Pas de WAL sur ce fichier (voir architecture.md § 6.3).

PRAGMA user_version = 1;

CREATE TABLE show_meta (
  id            TEXT PRIMARY KEY,
  name          TEXT NOT NULL,
  app_version   TEXT NOT NULL,
  dmx_fps       INTEGER NOT NULL DEFAULT 40 CHECK (dmx_fps BETWEEN 25 AND 44),
  between_media TEXT NOT NULL DEFAULT 'clear' CHECK (between_media IN ('clear','chain')),
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- Copie des profils utilisés par le show (le show reste autonome même si la bibliothèque change).
CREATE TABLE profiles (
  id             TEXT PRIMARY KEY,
  manufacturer   TEXT NOT NULL,
  model          TEXT NOT NULL,
  kind           TEXT NOT NULL CHECK (kind IN ('par','wash','spot','beam','moving_head','bar','matrix',
                                              'strobe','laser','smoke','dimmer','other')),
  modes          TEXT NOT NULL CHECK (json_valid(modes)),               -- [{name, channels:[{attr,name,default,range,fine_of?}]}]
  wheels         TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(wheels)), -- {color:[...], gobo:[...]}
  source         TEXT NOT NULL CHECK (source IN ('ofl','qlcplus','gdtf','ma_xml','user','ai_assisted')),
  source_license TEXT,                                                  -- 'CC0-1.0', 'Apache-2.0', ...
  created_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at     TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE (manufacturer, model, source)
);

CREATE TABLE groups (
  id         TEXT PRIMARY KEY,
  code       TEXT NOT NULL UNIQUE CHECK (code IN ('A','B','C','D','E','F','G','H') OR code LIKE 'fam:%'),
             -- A=Face B=Latéraux C=Contre D-F=Douches 1-3, G/H libres, 'fam:lyres'... familles
  name       TEXT NOT NULL,
  sort_order INTEGER NOT NULL,
  max_level  INTEGER NOT NULL DEFAULT 100 CHECK (max_level BETWEEN 0 AND 100), -- plafond IA
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE fixtures (
  id          TEXT PRIMARY KEY,
  profile_id  TEXT NOT NULL REFERENCES profiles(id) ON DELETE RESTRICT, -- un profil encore patché ne se supprime pas
  mode_name   TEXT NOT NULL,
  name        TEXT NOT NULL,
  patch_order INTEGER NOT NULL UNIQUE,                                  -- index stable (API, Pair/Impair)
  universe    INTEGER NOT NULL CHECK (universe BETWEEN 1 AND 4),
  address     INTEGER NOT NULL CHECK (address BETWEEN 1 AND 512),
  footprint   INTEGER NOT NULL CHECK (footprint BETWEEN 1 AND 512),     -- nb de canaux du mode
  settings    TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(settings)),
              -- {pan_limits,tilt_limits,pan_range,tilt_range,invert_pan,invert_tilt,swap,
              --  channel_ranges,strobe_band,crown_follows_show,wheel_calibration,pixel}
  pos2d_x REAL NOT NULL DEFAULT 0, pos2d_y REAL NOT NULL DEFAULT 0,
  pos3d_x REAL NOT NULL DEFAULT 0, pos3d_y REAL NOT NULL DEFAULT 4, pos3d_z REAL NOT NULL DEFAULT 0,
  rot3d_x REAL NOT NULL DEFAULT 0, rot3d_y REAL NOT NULL DEFAULT 0, rot3d_z REAL NOT NULL DEFAULT 0,
  beam_power REAL NOT NULL DEFAULT 1, beam_angle REAL NOT NULL DEFAULT 25, body_size REAL NOT NULL DEFAULT 1,
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  CHECK (address + footprint - 1 <= 512)
  -- Volontairement PAS d'UNIQUE(universe, address) : deux machines identiques peuvent partager une adresse.
);
CREATE INDEX idx_fixtures_profile   ON fixtures(profile_id);
CREATE INDEX idx_fixtures_univ_addr ON fixtures(universe, address);

CREATE TABLE group_members (
  group_id   TEXT NOT NULL REFERENCES groups(id)   ON DELETE CASCADE,
  fixture_id TEXT NOT NULL REFERENCES fixtures(id) ON DELETE CASCADE,
  position   INTEGER NOT NULL,                                          -- ordre dans le groupe (chenillards)
  PRIMARY KEY (group_id, fixture_id)
);
CREATE INDEX idx_group_members_fixture ON group_members(fixture_id);

CREATE TABLE selection_groups (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL,
  sort_order INTEGER NOT NULL,
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE selection_group_members (
  selection_group_id TEXT NOT NULL REFERENCES selection_groups(id) ON DELETE CASCADE,
  fixture_id         TEXT NOT NULL REFERENCES fixtures(id)         ON DELETE CASCADE,
  position           INTEGER NOT NULL,
  PRIMARY KEY (selection_group_id, fixture_id)
);
CREATE INDEX idx_sel_members_fixture ON selection_group_members(fixture_id);

CREATE TABLE effects (
  id         TEXT PRIMARY KEY,
  name       TEXT NOT NULL UNIQUE,
  kind       TEXT NOT NULL,                                             -- Strobe, Pulse, Permut, Chase, Move...
  play_mode  TEXT NOT NULL DEFAULT 'loop' CHECK (play_mode IN ('loop','once')),
  layers     TEXT NOT NULL CHECK (json_valid(layers) AND json_type(layers) = 'array'),
             -- [{target,target_groups,attr,shape,speed,amp,spread,group_size,direction,fade,start,min,max,
             --   color1,color2,position_id,sym}]
  is_factory INTEGER NOT NULL DEFAULT 0 CHECK (is_factory IN (0,1)),
  created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE effect_slots (
  slot      INTEGER PRIMARY KEY CHECK (slot BETWEEN 1 AND 8),           -- E1..E8
  effect_id TEXT REFERENCES effects(id) ON DELETE SET NULL              -- supprimer l'effet vide le bouton
);
CREATE INDEX idx_effect_slots_effect ON effect_slots(effect_id);

CREATE TABLE positions (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL,
  values_json TEXT NOT NULL CHECK (json_valid(values_json)),            -- {fixture_id: {pan, tilt}}
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE memories (
  id               TEXT PRIMARY KEY,
  page             INTEGER NOT NULL CHECK (page BETWEEN 1 AND 20),
  col              INTEGER NOT NULL CHECK (col BETWEEN 1 AND 8),
  row              INTEGER NOT NULL CHECK (row BETWEEN 1 AND 8),
  name             TEXT NOT NULL,
  pad_color        TEXT CHECK (pad_color IS NULL OR
                     pad_color GLOB '#[0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F][0-9a-fA-F]'), -- NULL = auto
  fade_ms          INTEGER NOT NULL DEFAULT 0 CHECK (fade_ms >= 0),
  behavior         TEXT NOT NULL DEFAULT 'toggle' CHECK (behavior IN ('toggle','flash','flash_solo')),
  linked_effect_id TEXT REFERENCES effects(id) ON DELETE SET NULL,
  cue_loop         INTEGER NOT NULL DEFAULT 0 CHECK (cue_loop IN (0,1)),
  created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE (page, col, row)
);
CREATE INDEX idx_memories_effect ON memories(linked_effect_id);

CREATE TABLE cues (
  id          TEXT PRIMARY KEY,
  memory_id   TEXT NOT NULL REFERENCES memories(id) ON DELETE CASCADE,
  position    INTEGER NOT NULL CHECK (position >= 1),
  values_json TEXT NOT NULL CHECK (json_valid(values_json)),            -- PARTIEL : {fixture_id: {attr: value}}
  duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
  fade_ms     INTEGER NOT NULL DEFAULT 0 CHECK (fade_ms >= 0),
  effect_id   TEXT REFERENCES effects(id) ON DELETE SET NULL,
  created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  UNIQUE (memory_id, position)
);
CREATE INDEX idx_cues_effect ON cues(effect_id);

-- Rôle de chaque colonne de la surface, page par page (S23).
-- Un groupe supprimé laisse la colonne inerte (group_id NULL) au lieu de casser le layout.
CREATE TABLE layout_columns (
  page       INTEGER NOT NULL CHECK (page BETWEEN 1 AND 20),
  col        INTEGER NOT NULL CHECK (col BETWEEN 1 AND 8),
  role       TEXT NOT NULL CHECK (role IN ('group','mem','fx','pos','empty')),
  group_id   TEXT REFERENCES groups(id) ON DELETE SET NULL,
  pad_config TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(pad_config)), -- couleurs / effets / positions des 8 pads
  PRIMARY KEY (page, col)
);
CREATE INDEX idx_layout_group ON layout_columns(group_id);

CREATE TABLE playlist_items (
  id              TEXT PRIMARY KEY,
  sort_order      INTEGER NOT NULL UNIQUE,
  kind            TEXT NOT NULL CHECK (kind IN ('audio','video','image','pause','web')),
  title           TEXT NOT NULL,
  path_rel        TEXT,                                                 -- relatif au fichier de show
  path_abs        TEXT,                                                 -- secours
  url             TEXT,
  duration_ms     INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0), -- pause + NULL = indéfini
  volume          INTEGER NOT NULL DEFAULT 100 CHECK (volume BETWEEN 0 AND 100),
  loop            INTEGER NOT NULL DEFAULT 0 CHECK (loop IN (0,1)),
  fade_in_ms      INTEGER NOT NULL DEFAULT 0 CHECK (fade_in_ms >= 0),
  fade_out_ms     INTEGER NOT NULL DEFAULT 0 CHECK (fade_out_ms >= 0),
  with_previous   INTEGER NOT NULL DEFAULT 0 CHECK (with_previous IN (0,1)),
  light_mode      TEXT NOT NULL DEFAULT 'manual' CHECK (light_mode IN ('manual','ai','sequence')),
  ai_settings     TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(ai_settings)),
  video_offset_ms INTEGER NOT NULL DEFAULT 0,
  created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  CHECK ((kind IN ('audio','video','image') AND (path_rel IS NOT NULL OR path_abs IS NOT NULL))
      OR (kind = 'web' AND url IS NOT NULL)
      OR kind = 'pause')
);

-- Cache d'analyse audio par média (recalculable, invalidé par le hash du fichier).
CREATE TABLE media_analysis (
  playlist_item_id TEXT PRIMARY KEY REFERENCES playlist_items(id) ON DELETE CASCADE,
  file_hash        TEXT NOT NULL,
  bpm              REAL CHECK (bpm IS NULL OR bpm BETWEEN 40 AND 200),
  beats_ms         TEXT NOT NULL CHECK (json_valid(beats_ms)),
  sections         TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(sections)), -- [{start_ms, state}]
  waveform         BLOB NOT NULL,                                       -- min/max par colonne
  analyzed_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE sequences (
  id               TEXT PRIMARY KEY,
  playlist_item_id TEXT NOT NULL UNIQUE REFERENCES playlist_items(id) ON DELETE CASCADE, -- 0..1 par média
  default_block_ms INTEGER NOT NULL DEFAULT 2000 CHECK (default_block_ms > 0),
  created_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at       TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TABLE seq_tracks (
  id          TEXT PRIMARY KEY,
  sequence_id TEXT NOT NULL REFERENCES sequences(id) ON DELETE CASCADE,
  kind        TEXT NOT NULL CHECK (kind IN ('group','fixture','effect','recorded')),
  group_id    TEXT REFERENCES groups(id)   ON DELETE CASCADE,
  fixture_id  TEXT REFERENCES fixtures(id) ON DELETE CASCADE,
  sort_order  INTEGER NOT NULL,
  UNIQUE (sequence_id, sort_order),
  CHECK ((kind = 'group'   AND group_id IS NOT NULL AND fixture_id IS NULL)
      OR (kind = 'fixture' AND fixture_id IS NOT NULL AND group_id IS NULL)
      OR (kind IN ('effect','recorded') AND group_id IS NULL AND fixture_id IS NULL))
);
CREATE INDEX idx_seq_tracks_seq     ON seq_tracks(sequence_id);
CREATE INDEX idx_seq_tracks_group   ON seq_tracks(group_id);
CREATE INDEX idx_seq_tracks_fixture ON seq_tracks(fixture_id);

CREATE TABLE seq_blocks (
  id            TEXT PRIMARY KEY,
  track_id      TEXT NOT NULL REFERENCES seq_tracks(id) ON DELETE CASCADE,
  start_ms      INTEGER NOT NULL CHECK (start_ms >= 0),
  duration_ms   INTEGER NOT NULL CHECK (duration_ms > 0),
  kind          TEXT NOT NULL CHECK (kind IN ('color','bicolor','memory','position','effect','black','recorded')),
  payload       TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(payload)),
                -- color:{rgb} bicolor:{rgb1,rgb2} memory:{memory_id} position:{position_id}
                -- effect:{effect_id} recorded:{keyframes:[{t_ms, values}]}
  intensity     INTEGER NOT NULL DEFAULT 100 CHECK (intensity BETWEEN 0 AND 100),
  fade_in_ms    INTEGER NOT NULL DEFAULT 0 CHECK (fade_in_ms >= 0),
  fade_out_ms   INTEGER NOT NULL DEFAULT 0 CHECK (fade_out_ms >= 0),
  interpolation TEXT NOT NULL DEFAULT 'linear' CHECK (interpolation IN ('step','linear','smooth')),
  locked        INTEGER NOT NULL DEFAULT 0 CHECK (locked IN (0,1)),
  created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  updated_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
  CHECK (fade_in_ms + fade_out_ms <= duration_ms)
);
CREATE INDEX idx_seq_blocks_track_start ON seq_blocks(track_id, start_ms);

CREATE TABLE cartouches (
  slot             INTEGER PRIMARY KEY CHECK (slot BETWEEN 0 AND 3),
  playlist_item_id TEXT REFERENCES playlist_items(id) ON DELETE SET NULL,
  overlay          INTEGER NOT NULL DEFAULT 0 CHECK (overlay IN (0,1))
);
CREATE INDEX idx_cartouches_item ON cartouches(playlist_item_id);

-- Aiguillage des lignes DMX propre au show (les interfaces de la machine vivent dans settings.json).
CREATE TABLE output_routes (
  line            INTEGER PRIMARY KEY CHECK (line BETWEEN 1 AND 4),
  state           TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active','disabled','dmx_input')),
  luma_universe   INTEGER NOT NULL CHECK (luma_universe BETWEEN 1 AND 4),
  artnet_universe INTEGER NOT NULL CHECK (artnet_universe BETWEEN 0 AND 32767), -- port-address 15 bits
  node_ip         TEXT                                                  -- NULL = node principal
);

-- Réglages du show : mode Live, options surface, OBS/vMix, départ programmé...
CREATE TABLE show_settings (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL CHECK (json_valid(value)),
  updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

-- Alerte (pas contrainte) : canaux qui se chevauchent, sauf machines identiques volontairement à la même adresse.
CREATE VIEW v_address_overlaps AS
SELECT a.id AS fixture_a, b.id AS fixture_b, a.universe
FROM fixtures a
JOIN fixtures b
  ON a.universe = b.universe AND a.id < b.id
 AND a.address <= b.address + b.footprint - 1
 AND b.address <= a.address + a.footprint - 1
WHERE NOT (a.address = b.address AND a.profile_id = b.profile_id AND a.mode_name = b.mode_name);
