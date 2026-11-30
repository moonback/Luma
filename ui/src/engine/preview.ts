// APERÇU NAVIGATEUR, DÉVELOPPEMENT UNIQUEMENT (import dynamique sous import.meta.env.DEV).
// Sert à capturer les écrans dans le navigateur intégré, sans l'application de bureau.
// Ce n'est PAS le moteur : il reproduit grossièrement la couche « pads/faders » pour l'affichage.
// La vérité (fusion, DMX, enregistrement) est le moteur Rust, testé par cargo test.
import type { EngineLink } from "./link";
import type { AddFixtures, AiSettings, AnalysisView, ArtNetConfig, Command, Effect, EffectLayer, EffectsState, Fixture, FixtureSettings, Group, LiveConfig, OutputState, Patch, PatchView, PlaylistEntry, Position, Profile, Sequence, Snapshot, TransportView } from "./types";

const IDLE: TransportView = { index: null, item_id: null, playing: false, loading: false, position_ms: 0, duration_ms: 0, pause_remaining_ms: null, waiting: false, master: 100, output: { device: null, error: null }, error: null };

const PALETTE = ["#ffffff", "#ff0000", "#ff6000", "#ffc800", "#00ff00", "#0040ff", "#a000ff", "#ff008c"];
const NOT_HERE = "Disponible seulement dans l'application de bureau (aperçu navigateur).";

const PROFILES: Profile[] = [
  { id: "generic-rgb", manufacturer: "Générique", model: "PAR RGB", kind: "par", source: "user", source_license: null,
    modes: [{ name: "3 canaux", channels: ["red", "green", "blue"].map((a) => ({ attr: a as never, name: a, default: 0 })) }] },
  { id: "generic-drgb", manufacturer: "Générique", model: "PAR Dimmer + RGB", kind: "par", source: "user", source_license: null,
    modes: [{ name: "4 canaux", channels: ["dimmer", "red", "green", "blue"].map((a) => ({ attr: a as never, name: a, default: 0 })) }] },
  { id: "generic-rgbw", manufacturer: "Générique", model: "PAR RGBW", kind: "par", source: "user", source_license: null,
    modes: [{ name: "4 canaux", channels: ["red", "green", "blue", "white"].map((a) => ({ attr: a as never, name: a, default: 0 })) }] },
  { id: "generic-dimmer", manufacturer: "Générique", model: "Gradateur", kind: "dimmer", source: "user", source_license: null,
    modes: [{ name: "1 canal", channels: [{ attr: "dimmer", name: "dimmer", default: 0 }] }] },
  { id: "generic-mover", manufacturer: "Générique", model: "Lyre wash RGBW", kind: "moving_head", source: "user", source_license: null,
    modes: [{ name: "8 canaux", channels: ["pan", "tilt", "dimmer", "red", "green", "blue", "white", "shutter"].map((a) => ({ attr: a as never, name: a, default: 0 })) }] },
];

const SETTINGS: FixtureSettings = { invert_pan: false, invert_tilt: false, swap: false, pan_min: 0, pan_max: 100, tilt_min: 0, tilt_max: 100 };
const LAYER: EffectLayer = { attr: "dimmer", shape: "sine", target: { kind: "all" }, rate: 1, amp: 100, spread: 0, reverse: false, group: 0, start: 0, min: 0, max: 100, color1: "#ff0000", color2: "#0040ff" };
// Noms seulement (affichage) : les vrais effets d'usine et leur rendu sont dans le moteur Rust.
const FACTORY: Effect[] = ["Respiration", "Vague", "Chenillard", "Stroboscope", "Scintillement", "Bicolore", "Cercle", "Balancier"].map((name, i) => ({
  id: `fx-usine-${i}`, name, factory: true, layers: [{ ...LAYER, attr: i >= 6 ? "position" : i === 5 ? "color" : "dimmer", shape: i === 6 ? "circle" : i === 7 ? "pan_swing" : "sine" }],
}));

const DEFAULT_ARTNET: ArtNetConfig = {
  node_ip: "2.0.0.15",
  routes: [1, 2, 3, 4].map((l) => ({ line: l, enabled: l === 1, luma_universe: l, artnet_universe: l - 1, node_ip: null })),
};

const AI_DEFAULT: AiSettings = { palette: ["#ff0000", "#0040ff", "#a000ff", "#ff6000"], colors_at_once: 2, nervousness: 50, move_speed: 40, move_amp: 40, strobe: "auto", drop: "white_flash" };
// Morceau fictif : la forme d'onde et l'analyse sont synthétiques (aucun fichier n'est lu dans le navigateur).
const DEMO_MS = 96_000;
const DEMO_ITEM: PlaylistEntry = { id: "demo-song", kind: "audio", title: "Morceau de démonstration", path_rel: null, path_abs: "demo.wav", duration_ms: DEMO_MS, volume: 100, loop: false, fade_in_ms: 0, fade_out_ms: 0, light_mode: "manual", ai_settings: null, missing: false };
function demoAnalysis(): AnalysisView {
  const state = (ms: number) => (ms < 16_000 ? "calm" : ms < 32_000 ? "rise" : ms < 36_000 ? "drop" : ms < 64_000 ? "peak" : ms < 80_000 ? "beat" : "calm") as AnalysisView["sections"][number]["state"];
  const peaks: number[] = [];
  for (let i = 0; i < DEMO_MS / 10; i++) {
    const ms = i * 10;
    const env = { calm: 0.25, rise: 0.25 + 0.5 * ((ms - 16_000) / 16_000), drop: 1, peak: 0.9, beat: 0.65 }[state(ms)];
    const kick = Math.exp(-((ms % 500) / 60));
    const a = Math.min(1, env * (0.45 + 0.55 * kick) * (0.85 + 0.15 * Math.sin(i * 1.7)));
    peaks.push(Math.round(-a * 127), Math.round(a * 127));
  }
  return {
    status: "ready", error: null, duration_ms: DEMO_MS, bpm: 120,
    beats_ms: Array.from({ length: DEMO_MS / 500 }, (_, k) => k * 500),
    sections: [0, 16_000, 32_000, 36_000, 64_000, 80_000].map((start_ms) => ({ start_ms, state: state(start_ms) })),
    peaks,
  };
}

const GROUPS: [string, string][] = [["A", "Face"], ["B", "Latéraux"], ["C", "Contre"], ["D", "Douche 1"], ["E", "Douche 2"], ["F", "Douche 3"]];
const ROW_Y: Record<string, number> = { "grp-A": 0.85, "grp-B": 0.55, "grp-C": 0.15, "grp-D": 0.35, "grp-E": 0.5, "grp-F": 0.65, "grp-G": 0.25, "grp-H": 0.75 };

export function browserPreviewLink(): EngineLink {
  let patch: Patch = {
    profiles: [],
    fixtures: [],
    groups: GROUPS.map(([code, name], i) => ({ id: `grp-${code}`, code, name, sort_order: i, max_level: 100, members: [] })),
  };
  const st = new Map<string, { level: number; muted: boolean; color: string; seq: number }>();
  let seq = 0, page = 1, master = 100, blackout = false, ticks = 0, n = 0;
  let fx: EffectsState = { effects: structuredClone(FACTORY), slots: FACTORY.map((e) => e.id) };
  let fxOn: number[] = [], speed = 50, stack = false, positions: Position[] = [], playlist: PlaylistEntry[] = [structuredClone(DEMO_ITEM)];
  const sequences = new Map<string, Sequence>();
  let live: LiveConfig = { mode: "manual", settings: structuredClone(AI_DEFAULT) };
  const pos = new Map<string, { pan: number; tilt: number }>();
  const g = (id: string) => st.get(id) ?? (st.set(id, { level: 0, muted: false, color: "#ffffff", seq: 0 }), st.get(id)!);
  const colGroup = (col: number): Group | undefined => (page === 1 ? [...patch.groups].sort((a, b) => a.sort_order - b.sort_order).slice(0, 6)[col - 1] : undefined);
  const view = (): PatchView => ({ patch: structuredClone(patch), overlaps: [], can_undo: false, can_redo: false });
  const fxState = async () => structuredClone(fx);

  const snapshot = (): Snapshot => ({
    surface: {
      page, master, blackout,
      columns: Array.from({ length: 8 }, (_, i) => {
        const grp = colGroup(i + 1);
        const s = grp ? g(grp.id) : null;
        return {
          col: i + 1, role: grp ? "group" as const : "memory" as const, group_id: grp?.id ?? null,
          label: grp?.name ?? "Mémoires", level: s?.level ?? 100, muted: !!s?.muted,
          pads: grp
            ? PALETTE.map((c) => ({ color: c, active: !!s && s.seq > 0 && s.color === c, empty: false, momentary: false, label: null }))
            : PALETTE.map(() => ({ color: "#000000", active: false, empty: true, momentary: false, label: null })),
        };
      }),
      fx: {
        slots: fx.slots.map((id, i) => ({ effect_id: id, name: fx.effects.find((e) => e.id === id)?.name ?? null, active: fxOn.includes(i + 1) })),
        speed, bpm: 120, stack,
      },
    },
    fixtures: patch.fixtures.map((f) => {
      let level = 0, color = "#ffffff", best = 0;
      for (const grp of patch.groups.filter((x) => x.members.includes(f.id))) {
        const s = g(grp.id);
        level = Math.max(level, s.muted ? 0 : s.level);
        if (s.seq >= best) { best = s.seq; color = s.color; }
      }
      const p = pos.get(f.id) ?? { pan: 0.5, tilt: 0.5 };
      return { id: f.id, color, intensity: blackout ? 0 : (level / 100) * (master / 100), ...p };
    }),
    output: { name: "Simulation", status: "simulation", frames_sent: ticks, last_error: null },
    stats: { fps: 40, ticks, max_late_us: 0, avg_late_us: 0 },
    media_ms: null,
    rec: null,
    live: { mode: live.mode, state: "calm", bpm: 0, level: 0, bass: 0, beats: 0, silent: true },
  });

  const apply = (c: Command) => {
    switch (c.type) {
      case "pad_press": { const grp = colGroup(c.col); if (grp) { const s = g(grp.id); s.color = PALETTE[c.row - 1]; s.seq = ++seq; } break; }
      case "fader": { const grp = colGroup(c.col); if (grp) g(grp.id).level = c.value; break; }
      case "mute": { const grp = colGroup(c.col); if (grp) g(grp.id).muted = c.on; break; }
      case "master": master = c.value; break;
      case "blackout": blackout = c.on; break;
      case "clear": st.forEach((s) => { s.level = 0; s.color = "#ffffff"; s.seq = 0; }); fxOn = []; pos.clear(); break;
      case "page_set": page = c.page; break;
      case "effect_toggle":
        if (fxOn.includes(c.slot)) fxOn = fxOn.filter((s) => s !== c.slot);
        else if (fx.slots[c.slot - 1]) fxOn = stack ? [...fxOn, c.slot] : [c.slot];
        break;
      case "effect_stop_all": fxOn = []; break;
      case "effect_speed": speed = c.value; break;
      case "effect_stack": stack = c.on; if (!c.on) fxOn = fxOn.slice(-1); break;
      case "position_xy": c.fixtures.forEach((id, i) => pos.set(id, { pan: c.sym && i >= Math.ceil(c.fixtures.length / 2) ? 1 - c.pan : c.pan, tilt: c.tilt })); break;
      case "position_recall": Object.entries(positions.find((p) => p.id === c.id)?.values ?? {}).forEach(([k, v]) => pos.set(k, v)); break;
    }
  };

  return {
    kind: "browser-preview",
    command: async (c) => apply(c),
    subscribe(cb) {
      const t = setInterval(() => { ticks += 1; cb(snapshot()); }, 33);
      return () => clearInterval(t);
    },
    showInfo: async () => ({ name: "Aperçu navigateur", path: null, dirty: false }),
    showNew: async () => { throw new Error(NOT_HERE); },
    showOpen: async () => { throw new Error(NOT_HERE); },
    showSave: async () => { throw new Error(NOT_HERE); },
    pickOpenPath: async () => null,
    pickSavePath: async () => null,
    patchGet: async () => view(),
    profiles: async () => PROFILES,
    async patchAdd(req: AddFixtures) {
      const p = PROFILES.find((x) => x.id === req.profile_id)!;
      const fp = p.modes[0].channels.length;
      const used = patch.fixtures.filter((f) => f.universe === req.universe).map((f) => f.address + f.footprint);
      const start = req.address ?? Math.max(1, ...used);
      if (start + fp * req.count - 1 > 512) throw new Error("Dépasse la fin de l'univers (512).");
      const ids: string[] = [];
      const y = ROW_Y[req.group_id ?? ""] ?? 0.5;
      const rowEnd = Math.max(0, ...patch.fixtures.filter((f) => Math.abs(f.pos2d_y - y) < 0.05).map((f) => f.pos2d_x));
      const span = Math.max(0.1, 0.98 - rowEnd);
      for (let i = 0; i < req.count; i++) {
        const id = `fx-${++n}`;
        ids.push(id);
        patch.fixtures.push({
          id, profile_id: p.id, mode_name: p.modes[0].name, name: `${req.name || p.model} ${patch.fixtures.length + 1}`,
          patch_order: patch.fixtures.length, universe: req.universe, address: start + i * fp, footprint: fp,
          pos2d_x: Math.min(0.98, rowEnd + (span * (i + 1)) / (req.count + 1)), pos2d_y: y, settings: { ...SETTINGS },
        });
      }
      if (!patch.profiles.some((x) => x.id === p.id)) patch.profiles.push(p);
      if (req.group_id) patch.groups.find((x) => x.id === req.group_id)!.members.push(...ids);
      return view();
    },
    async patchUpdate(f: Fixture) {
      if (f.address < 1 || f.address + f.footprint - 1 > 512) throw new Error("Adresse hors de l'univers.");
      patch.fixtures = patch.fixtures.map((x) => (x.id === f.id ? f : x));
      return view();
    },
    async patchSetGroups(id, groupIds) {
      for (const grp of patch.groups) {
        grp.members = grp.members.filter((m) => m !== id);
        if (groupIds.includes(grp.id)) grp.members.push(id);
      }
      return view();
    },
    outputState: async (): Promise<OutputState> => ({ current: { kind: "simulation" }, settings: { artnet: DEFAULT_ARTNET, last_usb: null } }),
    outputPorts: async () => [],
    async outputConnect(choice) {
      if (choice.kind !== "simulation") throw new Error(NOT_HERE);
      return { current: choice, settings: { artnet: DEFAULT_ARTNET, last_usb: null } };
    },
    artnetDiscover: async () => { throw new Error(NOT_HERE); },
    midiPorts: async () => ({ inputs: [], outputs: [] }),
    midiConnect: async () => { throw new Error(NOT_HERE); },
    midiDisconnect: async () => {},
    midiStatus: async () => null,
    recoveryCheck: async () => null,
    recoveryRestore: async () => { throw new Error(NOT_HERE); },
    recoveryDiscard: async () => {},
    memoryRecord: async () => { throw new Error(NOT_HERE); },
    memoryUpdate: async () => { throw new Error(NOT_HERE); },
    memoryDelete: async () => { throw new Error(NOT_HERE); },
    memoryColor: async () => { throw new Error(NOT_HERE); },
    memoryMove: async () => { throw new Error(NOT_HERE); },
    async patchDelete(ids) {
      patch.fixtures = patch.fixtures.filter((f) => !ids.includes(f.id));
      patch.groups.forEach((grp) => (grp.members = grp.members.filter((m) => !ids.includes(m))));
      return view();
    },
    pickFile: async () => null,
    pickExportPath: async () => null,
    async profileSave(p) {
      const saved = { ...p, id: p.id || `user-${p.manufacturer}-${p.model}`.toLowerCase().replace(/[^a-z0-9]+/g, "-"), source: "user" };
      const i = PROFILES.findIndex((x) => x.id === saved.id);
      if (i >= 0) PROFILES[i] = saved;
      else PROFILES.push(saved);
      return saved;
    },
    async profileDelete(id) {
      const i = PROFILES.findIndex((x) => x.id === id && x.source === "user");
      if (i >= 0) PROFILES.splice(i, 1);
    },
    async patchWizard(rows) {
      patch.fixtures = [];
      patch.profiles = [];
      patch.groups.forEach((g) => (g.members = []));
      for (const r of rows.filter((x) => x.count > 0)) await this.patchAdd({ profile_id: r.profile_id, mode_name: null, count: r.count, universe: 1, address: null, group_id: r.group_id, name: null });
      return view();
    },
    async patchDemo() {
      if (!patch.groups.some((g) => g.id === "grp-G")) patch.groups.push({ id: "grp-G", code: "G", name: "Lyres", sort_order: 6, max_level: 100, members: [] });
      const row = (group_id: string, profile_id: string, count: number) => ({ group_id, profile_id, mode_name: null, count });
      return this.patchWizard([row("grp-A", "generic-drgb", 6), row("grp-B", "generic-rgbw", 4), row("grp-C", "generic-rgbw", 4), row("grp-D", "generic-dimmer", 2), row("grp-G", "generic-mover", 4)]);
    },
    async patchMove(moves) {
      for (const [id, x, y] of moves) Object.assign(patch.fixtures.find((f) => f.id === id)!, { pos2d_x: x, pos2d_y: y });
      return view();
    },
    patchExportCsv: async () => { throw new Error(NOT_HERE); },
    importQxf: async () => { throw new Error(NOT_HERE); },
    patchUndo: async () => { throw new Error(NOT_HERE); },
    patchRedo: async () => { throw new Error(NOT_HERE); },
    patchDuplicate: async () => { throw new Error(NOT_HERE); },
    async patchRename(ids, base) {
      patch.fixtures.filter((f) => ids.includes(f.id)).forEach((f, i) => (f.name = `${base} ${i + 1}`));
      return view();
    },
    async groupAdd(name) {
      const code = ["G", "H"].find((c) => !patch.groups.some((x) => x.code === c));
      if (!code) throw new Error("les 8 groupes (A à H) existent déjà");
      patch.groups.push({ id: `grp-${code}`, code, name: name || `Groupe ${code}`, sort_order: patch.groups.length, max_level: 100, members: [] });
      return view();
    },
    async groupRename(id, name) { patch.groups.find((x) => x.id === id)!.name = name; return view(); },
    async groupDelete(id) { patch.groups = patch.groups.filter((x) => x.id !== id); return view(); },
    patchExport: async () => { throw new Error(NOT_HERE); },
    patchImport: async () => { throw new Error(NOT_HERE); },
    effects: fxState,
    async effectSave(e) {
      const id = e.id || `fx-${++n}`;
      fx.effects = [...fx.effects.filter((x) => x.id !== id), { ...e, id }];
      return fxState();
    },
    async effectDelete(id) {
      fx = { effects: fx.effects.filter((e) => e.id !== id), slots: fx.slots.map((s) => (s === id ? null : s)) };
      return fxState();
    },
    async effectSlotSet(slot, id) { fx.slots[slot - 1] = id; return fxState(); },
    async effectsRestoreFactory() { fx = { effects: structuredClone(FACTORY), slots: FACTORY.map((e) => e.id) }; return fxState(); },
    positions: async () => structuredClone(positions),
    async positionRecord(name, fixtures) {
      const ids = fixtures.length ? fixtures : patch.fixtures.filter((f) => f.profile_id === "generic-mover").map((f) => f.id);
      if (!ids.length) throw new Error("aucune lyre (canal pan ou tilt) dans la sélection");
      positions.push({ id: `pos-${++n}`, name: name || `Position ${positions.length + 1}`, values: Object.fromEntries(ids.map((id) => [id, pos.get(id) ?? { pan: 0.5, tilt: 0.5 }])) });
      return structuredClone(positions);
    },
    async positionDelete(id) { positions = positions.filter((p) => p.id !== id); return structuredClone(positions); },
    // Playlist : pas d'accès aux fichiers dans le navigateur ; seules les pauses s'ajoutent, rien ne se joue.
    pickAudioFiles: async () => [],
    playlist: async () => structuredClone(playlist),
    playlistAdd: async () => { throw new Error(NOT_HERE); },
    async playlistAddPause(durationMs) {
      playlist.push({ id: `pause-${++n}`, kind: "pause", title: durationMs === null ? "Pause (attend Continuer)" : `Pause ${durationMs / 1000} s`, path_rel: null, path_abs: null, duration_ms: durationMs, volume: 100, loop: false, fade_in_ms: 0, fade_out_ms: 0, light_mode: "manual", ai_settings: null, missing: false });
      return structuredClone(playlist);
    },
    async playlistUpdate(item) { playlist = playlist.map((p) => (p.id === item.id ? { ...p, ...item, missing: p.missing } : p)); return structuredClone(playlist); },
    async playlistDelete(id) { playlist = playlist.filter((p) => p.id !== id); return structuredClone(playlist); },
    async playlistMove(id, to) { const i = playlist.findIndex((p) => p.id === id); const [it] = playlist.splice(i, 1); playlist.splice(to, 0, it); return structuredClone(playlist); },
    playlistLocate: async () => { throw new Error(NOT_HERE); },
    transport: async () => IDLE,
    transportGo: async () => { throw new Error(NOT_HERE); },
    transportStep: async () => { throw new Error(NOT_HERE); },
    transportToggle: async () => { throw new Error(NOT_HERE); },
    transportStop: async () => IDLE,
    transportSeek: async () => IDLE,
    transportMaster: async () => IDLE,
    // Timeline : édition réelle en mémoire ; lecture, REC et fichiers seulement dans l'application de bureau.
    async timeline(itemId) {
      const item = playlist.find((p) => p.id === itemId);
      if (!item) throw new Error("média introuvable dans la playlist");
      const { missing, ...rest } = item;
      return { item: rest, missing, sequence: structuredClone(sequences.get(itemId) ?? null), memories: [], positions: structuredClone(positions), effects: structuredClone(fx.effects) };
    },
    analysis: async () => demoAnalysis(),
    async sequenceSave(itemId, seq) {
      if (seq) sequences.set(itemId, { ...structuredClone(seq), item_id: itemId });
      else sequences.delete(itemId);
      playlist = playlist.map((p) => (p.id === itemId ? { ...p, light_mode: seq && seq.tracks.some((t) => t.blocks.length) ? "sequence" : p.light_mode === "sequence" ? "manual" : p.light_mode } : p));
      return structuredClone(sequences.get(itemId) ?? null);
    },
    pickSeqPath: async () => null,
    sequenceExport: async () => { throw new Error(NOT_HERE); },
    sequenceImport: async () => { throw new Error(NOT_HERE); },
    async sequenceGenerate(itemId, o) {
      if (!o.groups.length) throw new Error("choisissez au moins un groupe");
      const colors = o.rainbow ? PALETTE.slice(1) : live.settings.palette;
      return {
        id: `seq-${++n}`, item_id: itemId, default_block_ms: 2000,
        tracks: o.groups.map((group_id, gi) => ({
          id: `trk-${++n}`, kind: "group" as const, group_id,
          blocks: Array.from({ length: DEMO_MS / 2000 }, (_, k) => ({
            id: `blk-${++n}`, kind: "color" as const, color: colors[(k + gi) % colors.length], start_ms: k * 2000, duration_ms: 2000,
            intensity: k < 8 ? 40 : 90, fade_in_ms: k < 8 ? 1000 : 0, fade_out_ms: 0, interpolation: "smooth" as const, locked: false,
          })),
        })),
      };
    },
    recStart: async () => { throw new Error(NOT_HERE); },
    recStop: async () => { throw new Error(NOT_HERE); },
    live: async () => ({ config: structuredClone(live), source: null, device: null, inputs: ["Microphone (aperçu)"], midi_inputs: [], error: null, media_ai: false }),
    async liveSet(config) { live = structuredClone(config); return this.live(); },
    liveSource: async (src) => { if (src) throw new Error(NOT_HERE); return { config: structuredClone(live), source: null, device: null, inputs: [], midi_inputs: [], error: null, media_ai: false }; },
    async groupSetMax(id, level) { patch.groups.find((x) => x.id === id)!.max_level = level; return view(); },
  };
}
