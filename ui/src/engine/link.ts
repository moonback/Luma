// Lien interface ↔ moteur. Une seule interface, deux implémentations :
//  - Tauri : le vrai moteur Rust (commandes invoke + Channel d'instantanés) ;
//  - « aperçu navigateur » : réservé au développement (captures dans le navigateur intégré),
//    jamais inclus dans un build, toujours en statut Simulation.
import type { AddFixtures, AnalysisView, ArtNode, Command, Effect, EffectsState, GenOptions, Imported, LiveConfig, LiveSource, LiveState, MemBehavior, Memory, MidiPorts, MidiStatus, PlaylistEntry, PlaylistItem, Position, RecoveryInfo, Fixture, OutputChoice, OutputState, PatchView, PortInfo, Profile, Sequence, ShowInfo, Snapshot, TimelineData, TransportView, WizardRow } from "./types";

export interface EngineLink {
  readonly kind: "tauri" | "browser-preview";
  command(cmd: Command): Promise<void>;
  subscribe(cb: (s: Snapshot) => void): () => void;
  showInfo(): Promise<ShowInfo>;
  showNew(): Promise<ShowInfo>;
  showOpen(path: string): Promise<ShowInfo>;
  showSave(path: string | null): Promise<ShowInfo>;
  pickOpenPath(): Promise<string | null>;
  pickSavePath(suggested: string): Promise<string | null>;
  patchGet(): Promise<PatchView>;
  profiles(): Promise<Profile[]>;
  patchAdd(req: AddFixtures): Promise<PatchView>;
  patchUpdate(fixture: Fixture): Promise<PatchView>;
  patchSetGroups(fixtureId: string, groupIds: string[]): Promise<PatchView>;
  patchDelete(ids: string[]): Promise<PatchView>;
  outputState(): Promise<OutputState>;
  outputPorts(): Promise<PortInfo[]>;
  outputConnect(choice: OutputChoice): Promise<OutputState>;
  artnetDiscover(also: string[]): Promise<ArtNode[]>;
  midiPorts(): Promise<MidiPorts>;
  midiConnect(input: string, output: string): Promise<MidiStatus>;
  midiDisconnect(): Promise<void>;
  midiStatus(): Promise<MidiStatus | null>;
  recoveryCheck(): Promise<RecoveryInfo | null>;
  recoveryRestore(): Promise<ShowInfo>;
  recoveryDiscard(): Promise<void>;
  memoryRecord(page: number, col: number, row: number): Promise<Memory[]>;
  memoryUpdate(page: number, col: number, row: number, change: { name?: string; behavior?: MemBehavior; fadeMs?: number }): Promise<Memory[]>;
  memoryDelete(page: number, col: number, row: number): Promise<Memory[]>;
  memoryColor(page: number, col: number, row: number, color: string | null): Promise<Memory[]>;
  memoryMove(from: [number, number, number], to: [number, number, number]): Promise<Memory[]>;
  // Lot 7 : bibliothèque et patch
  pickFile(kind: "qxf" | "lumapatch"): Promise<string | null>;
  pickExportPath(kind: "lumapatch" | "csv", suggested: string): Promise<string | null>;
  profileSave(profile: Profile): Promise<Profile>;
  profileDelete(id: string): Promise<void>;
  patchWizard(rows: WizardRow[]): Promise<PatchView>;
  patchDemo(): Promise<PatchView>;
  patchMove(moves: [string, number, number][]): Promise<PatchView>;
  patchExportCsv(path: string): Promise<void>;
  importQxf(path: string): Promise<Profile>;
  patchUndo(): Promise<PatchView>;
  patchRedo(): Promise<PatchView>;
  patchDuplicate(ids: string[]): Promise<PatchView>;
  patchRename(ids: string[], base: string): Promise<PatchView>;
  groupAdd(name: string): Promise<PatchView>;
  groupRename(id: string, name: string): Promise<PatchView>;
  groupDelete(id: string): Promise<PatchView>;
  patchExport(path: string): Promise<void>;
  patchImport(path: string): Promise<PatchView>;
  // Lot 8 : effets et lyres
  effects(): Promise<EffectsState>;
  effectSave(effect: Effect): Promise<EffectsState>;
  effectDelete(id: string): Promise<EffectsState>;
  effectSlotSet(slot: number, effectId: string | null): Promise<EffectsState>;
  effectsRestoreFactory(): Promise<EffectsState>;
  positions(): Promise<Position[]>;
  positionRecord(name: string, fixtures: string[]): Promise<Position[]>;
  positionDelete(id: string): Promise<Position[]>;
  // Lot 10 : playlist et transport
  pickAudioFiles(multiple: boolean): Promise<string[]>;
  playlist(): Promise<PlaylistEntry[]>;
  playlistAdd(paths: string[]): Promise<PlaylistEntry[]>;
  playlistAddPause(durationMs: number | null): Promise<PlaylistEntry[]>;
  playlistUpdate(item: PlaylistItem): Promise<PlaylistEntry[]>;
  playlistDelete(id: string): Promise<PlaylistEntry[]>;
  playlistMove(id: string, to: number): Promise<PlaylistEntry[]>;
  playlistLocate(id: string, path: string): Promise<PlaylistEntry[]>;
  transport(): Promise<TransportView>;
  transportGo(index: number): Promise<TransportView>;
  transportStep(delta: number): Promise<TransportView>;
  transportToggle(): Promise<TransportView>;
  transportStop(): Promise<TransportView>;
  transportSeek(ms: number): Promise<TransportView>;
  transportMaster(value: number): Promise<TransportView>;
  // Lot 11 : timeline et REC Lumière
  timeline(itemId: string): Promise<TimelineData>;
  analysis(itemId: string, retry?: boolean): Promise<AnalysisView>;
  sequenceSave(itemId: string, sequence: Sequence | null): Promise<Sequence | null>;
  pickSeqPath(mode: "open" | "save", suggested: string): Promise<string | null>;
  sequenceExport(itemId: string, path: string): Promise<void>;
  sequenceImport(itemId: string, path: string): Promise<Imported>;
  sequenceGenerate(itemId: string, options: GenOptions): Promise<Sequence>;
  recStart(itemId: string, groups: string[], effects: boolean, overwrite: boolean): Promise<void>;
  recStop(itemId: string): Promise<Sequence | null>;
  // Lot 12 : IA lumière et mode Live
  live(): Promise<LiveState>;
  liveSet(config: LiveConfig): Promise<LiveState>;
  liveSource(source: LiveSource | null): Promise<LiveState>;
  groupSetMax(id: string, level: number): Promise<PatchView>;
}

const FILTER = [{ name: "Show Luma", extensions: ["lumashow"] }];
const FILE_FILTERS = {
  qxf: [{ name: "Projecteur QLC+", extensions: ["qxf"] }],
  lumapatch: [{ name: "Patch Luma", extensions: ["lumapatch"] }],
  csv: [{ name: "Tableau CSV", extensions: ["csv"] }],
  audio: [{ name: "Audio", extensions: ["mp3", "wav", "flac", "ogg", "m4a", "aac", "aif"] }],
  lumaseq: [{ name: "Séquence Luma", extensions: ["lumaseq"] }],
};

async function tauriLink(): Promise<EngineLink> {
  const { invoke, Channel } = await import("@tauri-apps/api/core");
  const dialog = await import("@tauri-apps/plugin-dialog");
  return {
    kind: "tauri",
    command: (cmd) => invoke("engine_command", { cmd }),
    subscribe(cb) {
      const ch = new Channel<Snapshot>();
      ch.onmessage = cb;
      let id: number | null = null;
      let closed = false;
      invoke<number>("subscribe", { onSnapshot: ch }).then((i) => {
        id = i;
        if (closed) void invoke("unsubscribe", { id });
      });
      // StrictMode monte deux fois : chaque abonnement se ferme proprement.
      return () => {
        closed = true;
        ch.onmessage = () => {};
        if (id !== null) void invoke("unsubscribe", { id });
      };
    },
    showInfo: () => invoke("show_info"),
    showNew: () => invoke("show_new"),
    showOpen: (path) => invoke("show_open", { path }),
    showSave: (path) => invoke("show_save", { path }),
    pickOpenPath: async () => (await dialog.open({ multiple: false, directory: false, filters: FILTER })) as string | null,
    pickSavePath: async (suggested) => await dialog.save({ defaultPath: `${suggested}.lumashow`, filters: FILTER }),
    patchGet: () => invoke("patch_get"),
    profiles: () => invoke("profiles_list"),
    patchAdd: (req) => invoke("patch_add", { req }),
    patchUpdate: (fixture) => invoke("patch_update_fixture", { fixture }),
    patchSetGroups: (fixtureId, groupIds) => invoke("patch_set_groups", { fixtureId, groupIds }),
    patchDelete: (ids) => invoke("patch_delete", { ids }),
    outputState: () => invoke("output_state"),
    outputPorts: () => invoke("output_ports"),
    outputConnect: (choice) => invoke("output_connect", { choice }),
    artnetDiscover: (also) => invoke("artnet_discover", { also }),
    midiPorts: () => invoke("midi_ports"),
    midiConnect: (input, output) => invoke("midi_connect", { input, output }),
    midiDisconnect: () => invoke("midi_disconnect"),
    midiStatus: () => invoke("midi_status"),
    recoveryCheck: () => invoke("recovery_check"),
    recoveryRestore: () => invoke("recovery_restore"),
    recoveryDiscard: () => invoke("recovery_discard"),
    memoryRecord: (page, col, row) => invoke("memory_record", { page, col, row }),
    memoryUpdate: (page, col, row, c) =>
      invoke("memory_update", { page, col, row, name: c.name ?? null, behavior: c.behavior ?? null, fadeMs: c.fadeMs ?? null }),
    memoryDelete: (page, col, row) => invoke("memory_delete", { page, col, row }),
    memoryColor: (page, col, row, color) => invoke("memory_color", { page, col, row, color }),
    memoryMove: (from, to) => invoke("memory_move", { from, to }),
    pickFile: async (kind) => (await dialog.open({ multiple: false, directory: false, filters: FILE_FILTERS[kind] })) as string | null,
    pickExportPath: async (kind, suggested) => await dialog.save({ defaultPath: `${suggested}.${kind}`, filters: FILE_FILTERS[kind] }),
    profileSave: (profile) => invoke("profile_save", { profile }),
    profileDelete: (id) => invoke("profile_delete", { id }),
    patchWizard: (rows) => invoke("patch_wizard", { rows }),
    patchDemo: () => invoke("patch_demo"),
    patchMove: (moves) => invoke("patch_move", { moves }),
    patchExportCsv: (path) => invoke("patch_export_csv", { path }),
    importQxf: (path) => invoke("library_import_qxf", { path }),
    patchUndo: () => invoke("patch_undo"),
    patchRedo: () => invoke("patch_redo"),
    patchDuplicate: (ids) => invoke("patch_duplicate", { ids }),
    patchRename: (ids, base) => invoke("patch_rename", { ids, base }),
    groupAdd: (name) => invoke("group_add", { name }),
    groupRename: (id, name) => invoke("group_rename", { id, name }),
    groupDelete: (id) => invoke("group_delete", { id }),
    patchExport: (path) => invoke("patch_export", { path }),
    patchImport: (path) => invoke("patch_import", { path }),
    effects: () => invoke("effects_get"),
    effectSave: (effect) => invoke("effect_save", { effect }),
    effectDelete: (id) => invoke("effect_delete", { id }),
    effectSlotSet: (slot, effectId) => invoke("effect_slot_set", { slot, effectId }),
    effectsRestoreFactory: () => invoke("effects_restore_factory"),
    positions: () => invoke("positions_list"),
    positionRecord: (name, fixtures) => invoke("position_record", { name, fixtures }),
    positionDelete: (id) => invoke("position_delete", { id }),
    pickAudioFiles: async (multiple) => {
      const r = await dialog.open({ multiple, directory: false, filters: FILE_FILTERS.audio });
      return r === null ? [] : Array.isArray(r) ? r : [r];
    },
    playlist: () => invoke("playlist_get"),
    playlistAdd: (paths) => invoke("playlist_add", { paths }),
    playlistAddPause: (durationMs) => invoke("playlist_add_pause", { durationMs }),
    playlistUpdate: (item) => invoke("playlist_update", { item }),
    playlistDelete: (id) => invoke("playlist_delete", { id }),
    playlistMove: (id, to) => invoke("playlist_move", { id, to }),
    playlistLocate: (id, path) => invoke("playlist_locate", { id, path }),
    transport: () => invoke("transport_get"),
    transportGo: (index) => invoke("transport_go", { index }),
    transportStep: (delta) => invoke("transport_step", { delta }),
    transportToggle: () => invoke("transport_toggle"),
    transportStop: () => invoke("transport_stop"),
    transportSeek: (ms) => invoke("transport_seek", { ms }),
    transportMaster: (value) => invoke("transport_master", { value }),
    timeline: (itemId) => invoke("timeline_get", { itemId }),
    analysis: (itemId, retry = false) => invoke("analysis_get", { itemId, retry }),
    sequenceSave: (itemId, sequence) => invoke("sequence_save", { itemId, sequence }),
    pickSeqPath: async (mode, suggested) =>
      mode === "open"
        ? ((await dialog.open({ multiple: false, directory: false, filters: FILE_FILTERS.lumaseq })) as string | null)
        : await dialog.save({ defaultPath: `${suggested}.lumaseq`, filters: FILE_FILTERS.lumaseq }),
    sequenceExport: (itemId, path) => invoke("sequence_export", { itemId, path }),
    sequenceImport: (itemId, path) => invoke("sequence_import", { itemId, path }),
    sequenceGenerate: (itemId, options) => invoke("sequence_generate", { itemId, options }),
    recStart: (itemId, groups, effects, overwrite) => invoke("rec_start", { itemId, groups, effects, overwrite }),
    recStop: (itemId) => invoke("rec_stop", { itemId }),
    live: () => invoke("live_get"),
    liveSet: (config) => invoke("live_set", { config }),
    liveSource: (source) => invoke("live_source", { source }),
    groupSetMax: (id, level) => invoke("group_set_max", { id, level }),
  };
}

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function connect(): Promise<EngineLink> {
  if (isTauri) return tauriLink();
  if (import.meta.env.DEV) {
    const { browserPreviewLink } = await import("./preview");
    return browserPreviewLink();
  }
  throw new Error("Luma doit être lancé comme application de bureau : moteur introuvable.");
}
