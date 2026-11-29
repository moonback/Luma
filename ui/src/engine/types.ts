// Miroir TypeScript des types sérialisés par le moteur Rust (luma-model, luma-engine, luma-app).
// shortcut: écrit à la main ; à générer depuis Rust (ts-rs / specta) quand l'API grandira.

export type Hex = string; // "#rrggbb"

export interface FixtureView {
  id: string;
  color: Hex;
  intensity: number; // 0..1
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
  | { type: "page_set"; page: number };

export type Attr =
  | "dimmer" | "red" | "green" | "blue" | "white" | "amber" | "uv" | "strobe"
  | "pan" | "pan_fine" | "tilt" | "tilt_fine" | "special";

export interface ChannelRange { from: number; to: number; name: string }
export interface WheelSlot { name: string; color: Hex | null; from: number; to: number }
export interface Mode {
  name: string;
  channels: { attr: Attr; name: string; default: number; ranges?: ChannelRange[]; fine_of?: string | null }[];
}
export interface Profile {
  id: string;
  manufacturer: string;
  model: string;
  kind: string;
  modes: Mode[];
  wheels?: Record<string, WheelSlot[]>;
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
}
export interface ShowInfo {
  name: string;
  path: string | null;
  dirty: boolean;
}
export interface AddFixtures {
  profile_id: string;
  profile?: Profile | null;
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
  values: Record<string, { color: Hex | null; level: number | null }>;
}
