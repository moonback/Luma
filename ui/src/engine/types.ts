// Miroir TypeScript des types sérialisés par le moteur Rust (luma-model, luma-engine, luma-app).
// shortcut: écrit à la main ; à générer depuis Rust (ts-rs / specta) quand l'API grandira.

export type Hex = string; // "#rrggbb"

export interface FixtureView {
  id: string;
  color: Hex;
  intensity: number; // 0..1
  pan: number; // 0..1, 0,5 = centre (après effets)
  tilt: number;
}
export interface PadView {
  color: Hex;
  active: boolean;
  empty: boolean;
  momentary: boolean;
  label: string | null;
}
export interface ColumnView {
  col: number;
  role: "group" | "memory";
  group_id: string | null;
  label: string;
  level: number;
  muted: boolean;
  pads: PadView[];
}
export interface SurfaceView {
  page: number;
  columns: ColumnView[];
  master: number;
  blackout: boolean;
  fx: FxView;
}
export interface FxView {
  slots: { effect_id: string | null; name: string | null; active: boolean }[];
  speed: number; // 0..100, 50 = tempo
  bpm: number;
  stack: boolean;
}
export type LinkStatus = "simulation" | "connected" | "unconfirmed" | "disconnected" | "busy" | "off";
export interface Snapshot {
  surface: SurfaceView;
  fixtures: FixtureView[];
  output: { name: string; status: LinkStatus; frames_sent: number; last_error: string | null };
  stats: { fps: number; ticks: number; max_late_us: number; avg_late_us: number };
  media_ms: number | null; // horloge maître (position du média), null hors lecture
  rec: RecView | null;
  live: LiveView;
}
export interface RecView {
  groups: string[];
  effects: boolean;
  overwrite: boolean;
  start_ms: number | null;
  blocks: number;
}
export interface LiveView {
  mode: LiveMode;
  state: MusicState;
  bpm: number;
  level: number;
  bass: number;
  beats: number;
  silent: boolean;
}

export type Command =
  | { type: "pad_press"; col: number; row: number }
  | { type: "pad_release"; col: number; row: number }
  | { type: "fader"; col: number; value: number }
  | { type: "mute"; col: number; on: boolean }
  | { type: "master"; value: number }
  | { type: "blackout"; on: boolean }
  | { type: "clear" }
  | { type: "page_set"; page: number }
  | { type: "effect_toggle"; slot: number }
  | { type: "effect_stop_all" }
  | { type: "effect_speed"; value: number }
  | { type: "effect_stack"; on: boolean }
  | { type: "tap" }
  | { type: "position_xy"; fixtures: string[]; pan: number; tilt: number; sym?: boolean }
  | { type: "flash"; down: boolean }
  | { type: "flash_kill"; down: boolean }
  | { type: "position_recall"; id: string }
  | { type: "seq_resume" };

export type Attr =
  | "dimmer" | "red" | "green" | "blue" | "white" | "amber" | "uv" | "strobe"
  | "pan" | "pan_fine" | "tilt" | "tilt_fine" | "color_wheel" | "gobo" | "shutter" | "special";

export interface Mode {
  name: string;
  channels: Channel[];
}
export interface Channel {
  attr: Attr;
  name: string;
  default: number;
  slots?: { value: number; color: Hex; name: string }[];
  range?: [number, number]; // plage utile (intensité et couleur)
}
export interface WizardRow {
  group_id: string;
  profile_id: string;
  mode_name: string | null;
  count: number;
}
export interface FixtureSettings {
  invert_pan: boolean;
  invert_tilt: boolean;
  swap: boolean;
  pan_min: number;
  pan_max: number;
  tilt_min: number;
  tilt_max: number;
}

export type Shape = "sine" | "flash" | "triangle" | "ramp_up" | "ramp_down" | "chase" | "random" | "fixed" | "circle" | "eight" | "pan_swing" | "tilt_swing" | "pendulum" | "square";
export type FxAttr = "dimmer" | "color" | "position";
export type Target = { kind: "all" } | { kind: "even" } | { kind: "odd" } | { kind: "group"; id: string };
export interface EffectLayer {
  attr: FxAttr;
  shape: Shape;
  target: Target;
  rate: number; // cycles par temps
  amp: number;
  spread: number;
  reverse: boolean;
  group: number; // paquets de N projecteurs en phase (0 = aucun)
  start: number; // décalage de départ, % d'un cycle
  min: number;
  max: number;
  color1: Hex;
  color2: Hex;
}
export interface Effect {
  id: string;
  name: string;
  layers: EffectLayer[];
  factory: boolean;
}
export interface EffectsState {
  effects: Effect[];
  slots: (string | null)[];
}
export interface Position {
  id: string;
  name: string;
  values: Record<string, { pan: number; tilt: number }>;
}
export interface Profile {
  id: string;
  manufacturer: string;
  model: string;
  kind: string;
  modes: Mode[];
  source: string;
  source_license: string | null;
}
export interface Fixture {
  id: string;
  profile_id: string;
  mode_name: string;
  name: string;
  patch_order: number;
  universe: number;
  address: number;
  footprint: number;
  pos2d_x: number;
  pos2d_y: number;
  settings: FixtureSettings;
}
export interface Group {
  id: string;
  code: string;
  name: string;
  sort_order: number;
  max_level: number;
  members: string[];
}
export interface Patch {
  profiles: Profile[];
  fixtures: Fixture[];
  groups: Group[];
}
export interface PatchView {
  patch: Patch;
  overlaps: [string, string][];
  can_undo: boolean;
  can_redo: boolean;
}
export interface ShowInfo {
  name: string;
  path: string | null;
  dirty: boolean;
}
export interface AddFixtures {
  profile_id: string;
  mode_name: string | null;
  count: number;
  universe: number;
  address: number | null;
  group_id: string | null;
  name: string | null;
}

// --- Sortie DMX (S02/S03) ---
export type UsbKind = "enttec_pro" | "open_dmx";
export interface ArtNetRoute {
  line: number;
  enabled: boolean;
  luma_universe: number;
  artnet_universe: number;
  node_ip: string | null;
}
export interface ArtNetConfig {
  node_ip: string;
  routes: ArtNetRoute[];
}
export type OutputChoice =
  | { kind: "simulation" }
  | { kind: "artnet"; config: ArtNetConfig }
  | { kind: "usb"; port: string; usb: UsbKind };
export interface OutputState {
  current: OutputChoice;
  settings: { artnet: ArtNetConfig; last_usb: [string, UsbKind] | null };
}
export interface PortInfo {
  name: string;
  description: string;
  ftdi: boolean;
  guess: UsbKind | null;
}
export interface ArtNode {
  ip: string;
  short_name: string;
  long_name: string;
  outputs: number[];
  seen_secs_ago: number;
}

// --- Contrôleur MIDI ---
export interface MidiPorts {
  inputs: string[];
  outputs: string[];
}
export interface MidiStatus {
  input: string;
  output: string;
  link: "connected" | "unconfirmed" | "disconnected";
  messages_in: number;
  last_error: string | null;
}

export interface RecoveryInfo {
  name: string;
  origin: string | null;
  saved_at: number;
}

export type MemBehavior = "toggle" | "flash" | "flash_solo";
export interface Memory {
  id: string;
  page: number;
  col: number;
  row: number;
  name: string;
  fade_ms: number;
  behavior: MemBehavior;
  pad_color: Hex | null;
  values: Record<string, { color: Hex | null; level: number | null }>;
}

// --- Playlist et transport (lot 10) ---
export type MediaKind = "audio" | "pause";
export interface PlaylistItem {
  id: string;
  kind: MediaKind;
  title: string;
  path_rel: string | null;
  path_abs: string | null;
  duration_ms: number | null; // pause : null = indéfinie
  volume: number; // 0..100
  loop: boolean;
  fade_in_ms: number;
  fade_out_ms: number;
  light_mode: LightMode;
  ai_settings: AiSettings | null; // null = réglages généraux du show
}
export interface PlaylistEntry extends PlaylistItem {
  missing: boolean;
}
export interface TransportView {
  index: number | null;
  item_id: string | null;
  playing: boolean;
  loading: boolean;
  position_ms: number;
  duration_ms: number;
  pause_remaining_ms: number | null;
  waiting: boolean;
  master: number;
  output: { device: string | null; error: string | null };
  error: string | null;
}

// --- Timeline (lot 11) ---
export type LightMode = "manual" | "ai" | "sequence";
export type Interp = "step" | "linear" | "smooth";
export type BlockKind =
  | { kind: "color"; color: Hex }
  | { kind: "bicolor"; color1: Hex; color2: Hex }
  | { kind: "memory"; memory_id: string }
  | { kind: "position"; position_id: string }
  | { kind: "effect"; effect_id: string }
  | { kind: "black" }
  | { kind: "recorded"; color: Hex; keyframes: [number, number][] };
export type Block = BlockKind & {
  id: string;
  start_ms: number;
  duration_ms: number;
  intensity: number; // 0..100
  fade_in_ms: number;
  fade_out_ms: number;
  interpolation: Interp;
  locked: boolean;
};
export type TrackTarget = { kind: "group"; group_id: string } | { kind: "fixture"; fixture_id: string } | { kind: "effect" };
export type SeqTrack = TrackTarget & { id: string; blocks: Block[] };
export interface Sequence {
  id: string;
  item_id: string;
  default_block_ms: number;
  tracks: SeqTrack[];
}
export interface TimelineData {
  item: PlaylistItem;
  missing: boolean;
  sequence: Sequence | null;
  memories: Memory[];
  positions: Position[];
  effects: Effect[];
}
export type MusicState = "calm" | "beat" | "rise" | "drop" | "peak";
export interface AnalysisView {
  status: "pending" | "ready" | "error";
  error: string | null;
  duration_ms: number;
  bpm: number | null;
  beats_ms: number[];
  sections: { start_ms: number; state: MusicState }[];
  peaks: number[]; // min, max… par 10 ms (×127)
}
export interface Imported {
  sequence: Sequence;
  dropped: number;
}
export interface GenOptions {
  rainbow: boolean;
  groups: string[];
  effects: boolean;
}

// --- IA lumière et mode Live (lot 12) ---
export type LiveMode = "musical" | "ambiance" | "manual";
export type StrobeMode = "off" | "auto" | "continuous";
export type DropFx = "white_flash" | "strobe" | "black_then_full" | "chase" | "complement" | "rainbow";
export interface AiSettings {
  palette: Hex[];
  colors_at_once: number; // 1..3
  nervousness: number; // 0..100
  move_speed: number;
  move_amp: number;
  strobe: StrobeMode;
  drop: DropFx;
}
export interface LiveConfig {
  mode: LiveMode;
  settings: AiSettings;
}
export type LiveSource = { kind: "system" } | { kind: "input"; name: string } | { kind: "midi_clock"; port: string };
export interface LiveState {
  config: LiveConfig;
  source: LiveSource | null;
  device: string | null;
  inputs: string[];
  midi_inputs: string[];
  error: string | null;
  media_ai: boolean;
}
