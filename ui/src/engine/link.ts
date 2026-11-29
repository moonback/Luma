// Lien interface ↔ moteur. Une seule interface, deux implémentations :
//  - Tauri : le vrai moteur Rust (commandes invoke + Channel d'instantanés) ;
//  - « aperçu navigateur » : réservé au développement (captures dans le navigateur intégré),
//    jamais inclus dans un build, toujours en statut Simulation.
import type { AddFixtures, ArtNode, Command, MemBehavior, Memory, MidiPorts, MidiStatus, RecoveryInfo, Fixture, OutputChoice, OutputState, PatchView, PortInfo, Profile, ShowInfo, Snapshot } from "./types";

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
  librarySearch(query: string, limit?: number): Promise<Profile[]>;
  libraryImportProfile(profile: Profile): Promise<Profile>;
  libraryImportQxf(xml: string): Promise<Profile>;
  libraryImportOfl(json: string): Promise<Profile>;
  libraryImportOflBatch(documents: string[]): Promise<Profile[]>;
  patchAdd(req: AddFixtures): Promise<PatchView>;
  patchUpdate(fixture: Fixture): Promise<PatchView>;
  patchSetGroups(fixtureId: string, groupIds: string[]): Promise<PatchView>;
  patchDelete(ids: string[]): Promise<PatchView>;
  patchUndo(): Promise<PatchView>;
  patchRedo(): Promise<PatchView>;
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
}

const FILTER = [{ name: "Show Luma", extensions: ["lumashow"] }];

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
    librarySearch: (query, limit = 50) => invoke("library_search", { query, limit }),
    libraryImportProfile: (profile) => invoke("library_import_profile", { profile }),
    libraryImportQxf: (xml) => invoke("library_import_qxf", { xml }),
    libraryImportOfl: (json) => invoke("library_import_ofl", { json }),
    libraryImportOflBatch: (documents) => invoke("library_import_ofl_batch", { documents }),
    patchAdd: (req) => invoke("patch_add", { req }),
    patchUpdate: (fixture) => invoke("patch_update_fixture", { fixture }),
    patchSetGroups: (fixtureId, groupIds) => invoke("patch_set_groups", { fixtureId, groupIds }),
    patchDelete: (ids) => invoke("patch_delete", { ids }),
    patchUndo: () => invoke("patch_undo"),
    patchRedo: () => invoke("patch_redo"),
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
