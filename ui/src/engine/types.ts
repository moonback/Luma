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
  | { type: "position_recall"; id: string };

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
