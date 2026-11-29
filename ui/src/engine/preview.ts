// APERÇU NAVIGATEUR, DÉVELOPPEMENT UNIQUEMENT (import dynamique sous import.meta.env.DEV).
// Sert à capturer les écrans dans le navigateur intégré, sans l'application de bureau.
// Ce n'est PAS le moteur : il reproduit grossièrement la couche « pads/faders » pour l'affichage.
// La vérité (fusion, DMX, enregistrement) est le moteur Rust, testé par cargo test.
import type { EngineLink } from "./link";
import type { AddFixtures, ArtNetConfig, Command, Fixture, Group, OutputState, Patch, PatchView, Profile, Snapshot } from "./types";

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
];

const DEFAULT_ARTNET: ArtNetConfig = {
  node_ip: "2.0.0.15",
  routes: [1, 2, 3, 4].map((l) => ({ line: l, enabled: l === 1, luma_universe: l, artnet_universe: l - 1, node_ip: null })),
};

const GROUPS: [string, string][] = [["A", "Face"], ["B", "Latéraux"], ["C", "Contre"], ["D", "Douche 1"], ["E", "Douche 2"], ["F", "Douche 3"]];
const ROW_Y: Record<string, number> = { "grp-A": 0.85, "grp-B": 0.55, "grp-C": 0.15, "grp-D": 0.35, "grp-E": 0.5, "grp-F": 0.65 };

export function browserPreviewLink(): EngineLink {
  let patch: Patch = {
    profiles: [],
    fixtures: [],
    groups: GROUPS.map(([code, name], i) => ({ id: `grp-${code}`, code, name, sort_order: i, max_level: 100, members: [] })),
  };
  const undoStack: Patch[] = [], redoStack: Patch[] = [];
  const record = () => { undoStack.push(structuredClone(patch)); if (undoStack.length > 100) undoStack.shift(); redoStack.length = 0; };
  const st = new Map<string, { level: number; muted: boolean; color: string; seq: number }>();
  let seq = 0, page = 1, master = 100, blackout = false, ticks = 0, n = 0;
  const g = (id: string) => st.get(id) ?? (st.set(id, { level: 0, muted: false, color: "#ffffff", seq: 0 }), st.get(id)!);
  const colGroup = (col: number): Group | undefined => (page === 1 ? [...patch.groups].sort((a, b) => a.sort_order - b.sort_order)[col - 1] : undefined);
  const view = (): PatchView => ({ patch: structuredClone(patch), overlaps: [] });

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
    },
    fixtures: patch.fixtures.map((f) => {
      let level = 0, color = "#ffffff", best = 0;
      for (const grp of patch.groups.filter((x) => x.members.includes(f.id))) {
        const s = g(grp.id);
        level = Math.max(level, s.muted ? 0 : s.level);
        if (s.seq >= best) { best = s.seq; color = s.color; }
      }
      return { id: f.id, color, intensity: blackout ? 0 : (level / 100) * (master / 100) };
    }),
    output: { name: "Simulation", status: "simulation", frames_sent: ticks, last_error: null },
    stats: { fps: 40, ticks, max_late_us: 0, avg_late_us: 0 },
  });

  const apply = (c: Command) => {
    switch (c.type) {
      case "pad_press": { const grp = colGroup(c.col); if (grp) { const s = g(grp.id); s.color = PALETTE[c.row - 1]; s.seq = ++seq; } break; }
      case "fader": { const grp = colGroup(c.col); if (grp) g(grp.id).level = c.value; break; }
      case "mute": { const grp = colGroup(c.col); if (grp) g(grp.id).muted = c.on; break; }
      case "master": master = c.value; break;
      case "blackout": blackout = c.on; break;
      case "clear": st.forEach((s) => { s.level = 0; s.color = "#ffffff"; s.seq = 0; }); break;
      case "page_set": page = c.page; break;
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
    librarySearch: async (query, limit = 50) => PROFILES.filter((p) =>
      [p.manufacturer, p.model, p.kind].join(" ").toLocaleLowerCase().includes(query.toLocaleLowerCase().trim())
    ).slice(0, limit),
    libraryImportProfile: async (profile) => {
      const index = PROFILES.findIndex((p) => p.id === profile.id);
      if (index >= 0) PROFILES[index] = structuredClone(profile);
      else PROFILES.push(structuredClone(profile));
      return profile;
    },
    libraryImportQxf: async () => { throw new Error(NOT_HERE); },
    libraryImportOfl: async () => { throw new Error(NOT_HERE); },
    libraryImportOflBatch: async () => { throw new Error(NOT_HERE); },
    async patchAdd(req: AddFixtures) {
      record();
      const p = req.profile ?? PROFILES.find((x) => x.id === req.profile_id)!;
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
          pos2d_x: Math.min(0.98, rowEnd + (span * (i + 1)) / (req.count + 1)), pos2d_y: y,
        });
      }
      if (!patch.profiles.some((x) => x.id === p.id)) patch.profiles.push(p);
      if (req.group_id) patch.groups.find((x) => x.id === req.group_id)!.members.push(...ids);
      return view();
    },
    async patchUpdate(f: Fixture) {
      if (f.address < 1 || f.address + f.footprint - 1 > 512) throw new Error("Adresse hors de l'univers.");
      record();
      patch.fixtures = patch.fixtures.map((x) => (x.id === f.id ? f : x));
      return view();
    },
    async patchSetGroups(id, groupIds) {
      record();
      for (const grp of patch.groups) {
        grp.members = grp.members.filter((m) => m !== id);
        if (groupIds.includes(grp.id)) grp.members.push(id);
      }
      return view();
    },
    async patchUndo() { const prev = undoStack.pop(); if (!prev) throw new Error("Aucune modification à annuler."); redoStack.push(structuredClone(patch)); patch = prev; return view(); },
    async patchRedo() { const next = redoStack.pop(); if (!next) throw new Error("Aucune modification à rétablir."); undoStack.push(structuredClone(patch)); patch = next; return view(); },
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
    async patchDelete(ids) {
      record();
      patch.fixtures = patch.fixtures.filter((f) => !ids.includes(f.id));
      patch.groups.forEach((grp) => (grp.members = grp.members.filter((m) => !ids.includes(m))));
      return view();
    },
  };
}
