import { useCallback, useEffect, useState } from "react";
import { AudioLines, Cable, FolderOpen, GanttChart, ListMusic, Save, SlidersVertical, Sparkles, Spline } from "lucide-react";
import { Button } from "../components/Button";
import { ConfirmDialog, Menu, useToast } from "../components/Overlays";
import { SimBadge, StatusPill } from "../components/Status";
import { connect, type EngineLink } from "../engine/link";
import type { Command, PatchView as PV, RecoveryInfo, ShowInfo } from "../engine/types";
import { globalShortcutsAllowed } from "../lib/shortcuts";
import { Console } from "./Console";
import { EffectsView } from "./EffectsView";
import { FxPanel } from "./FxPanel";
import { LiveView } from "./LiveView";
import { PatchView } from "./PatchView";
import { PlaylistView } from "./PlaylistView";
import { OutputView } from "./OutputView";
import { Plan2D } from "./Plan2D";
import { TimelineView } from "./TimelineView";
import { useSnapshot } from "./useSnapshot";

type Screen = "console" | "patch" | "effects" | "playlist" | "timeline" | "live" | "output";

export function App() {
  const toast = useToast();
  const [link, setLink] = useState<EngineLink | null>(null);
  const [fatal, setFatal] = useState<string | null>(null);
  const [info, setInfo] = useState<ShowInfo | null>(null);
  const [view, setView] = useState<PV | null>(null);
  const [screen, setScreen] = useState<Screen>("console");
  const [recovery, setRecovery] = useState<RecoveryInfo | null>(null);
  const [timelineItem, setTimelineItem] = useState<string | null>(null);
  const snap = useSnapshot(link);

  useEffect(() => {
    connect().then(setLink, (e) => setFatal(String(e?.message ?? e)));
  }, []);

  /** Exécute une action ; toute erreur du moteur devient un message visible (jamais silencieuse). */
  const run = useCallback(
    async <T,>(p: Promise<T>, ok?: string): Promise<T | undefined> => {
      try {
        const r = await p;
        if (ok) toast("success", ok);
        return r;
      } catch (e) {
        toast("error", String((e as Error)?.message ?? e));
        return undefined;
      }
    },
    [toast],
  );

  // Change à chaque show chargé : les panneaux qui gardent des données du show se rechargent.
  const [epoch, setEpoch] = useState(0);
  const refresh = useCallback(async () => {
    if (!link) return;
    setInfo(await link.showInfo());
    setView(await link.patchGet());
    setEpoch((n) => n + 1);
  }, [link]);
  useEffect(() => {
    void refresh();
    // Un arrêt brutal a laissé une copie de secours : on propose de la récupérer avant tout.
    void link?.recoveryCheck().then(setRecovery, () => {});
  }, [refresh, link]);

  const send = useCallback((c: Command) => link && void run(link.command(c)), [link, run]);

  const fileOps = {
    async new() {
      if (!link) return;
      if (info?.dirty && !confirm("Le show actuel n'est pas enregistré. Le fermer quand même ?")) return;
      if (await run(link.showNew(), "Nouveau show")) await refresh();
    },
    async open() {
      if (!link) return;
      if (info?.dirty && !confirm("Le show actuel n'est pas enregistré. Le fermer quand même ?")) return;
      const path = await link.pickOpenPath();
      if (path && (await run(link.showOpen(path), "Show ouvert"))) await refresh();
    },
    async save(as = false) {
      if (!link || !info) return;
      let path: string | null = null;
      if (as || !info.path) {
        path = await link.pickSavePath(info.name);
        if (!path) return;
      }
      const i = await run(link.showSave(path), "Show enregistré");
      if (i) setInfo(i);
    },
  };

  // Raccourcis fichier (avec Ctrl : autorisés partout) ; le reste suit la règle globale.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey) return;
      const k = e.key.toLowerCase();
      if (k === "s") (e.preventDefault(), void fileOps.save(e.shiftKey));
      else if (k === "o") (e.preventDefault(), void fileOps.open());
      else if (k === "n") (e.preventDefault(), void fileOps.new());
      else if (globalShortcutsAllowed(e.target) && (e.key === "PageDown" || e.key === "PageUp") && snap) {
        e.preventDefault();
        const page = Math.min(20, Math.max(1, snap.surface.page + (e.key === "PageDown" ? 1 : -1)));
        send({ type: "page_set", page });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // Le patch a pu changer (ajout depuis l'écran Patch) : l'indicateur « non enregistré » suit.
  useEffect(() => {
    if (link && view) void link.showInfo().then(setInfo);
  }, [link, view]);

  if (fatal) {
    return (
      <main className="flex h-full items-center justify-center p-8">
        <div role="alert" className="max-w-md rounded-lg border border-danger/60 bg-surface p-6">
          <h1 className="text-lg font-semibold text-danger">Moteur indisponible</h1>
          <p className="mt-2 text-sm text-text-muted">{fatal}</p>
        </div>
      </main>
    );
  }

  const status = snap?.output.status;
  return (
    <div className="flex h-full flex-col overflow-hidden bg-bg">
      <header className="flex h-9 shrink-0 items-center gap-3 border-b border-border bg-surface px-3">
        <span className="text-sm font-bold tracking-wide">LUMA</span>
        <Menu
          trigger={<Button size="sm" variant="ghost">Fichier</Button>}
          items={[
            { label: "Nouveau show", shortcut: "Ctrl+N", onSelect: () => void fileOps.new() },
            { label: "Ouvrir…", shortcut: "Ctrl+O", onSelect: () => void fileOps.open() },
            { label: "Enregistrer", shortcut: "Ctrl+S", onSelect: () => void fileOps.save() },
            { label: "Enregistrer sous…", shortcut: "Ctrl+Maj+S", onSelect: () => void fileOps.save(true) },
          ]}
        />
        <nav aria-label="Écrans" className="flex gap-1">
          <Button size="sm" variant={screen === "console" ? "primary" : "ghost"} icon={<SlidersVertical size={14} />} aria-current={screen === "console" ? "page" : undefined} onClick={() => setScreen("console")}>
            Console
          </Button>
          <Button size="sm" variant={screen === "patch" ? "primary" : "ghost"} icon={<Spline size={14} />} aria-current={screen === "patch" ? "page" : undefined} onClick={() => setScreen("patch")}>
            Patch
          </Button>
          <Button size="sm" variant={screen === "effects" ? "primary" : "ghost"} icon={<Sparkles size={14} />} aria-current={screen === "effects" ? "page" : undefined} onClick={() => setScreen("effects")}>
            Effets
          </Button>
          <Button size="sm" variant={screen === "playlist" ? "primary" : "ghost"} icon={<ListMusic size={14} />} aria-current={screen === "playlist" ? "page" : undefined} onClick={() => setScreen("playlist")}>
            Playlist
          </Button>
          <Button size="sm" variant={screen === "timeline" ? "primary" : "ghost"} icon={<GanttChart size={14} />} aria-current={screen === "timeline" ? "page" : undefined} onClick={() => setScreen("timeline")}>
            Timeline
          </Button>
          <Button size="sm" variant={screen === "live" ? "primary" : "ghost"} icon={<AudioLines size={14} />} aria-current={screen === "live" ? "page" : undefined} onClick={() => setScreen("live")}>
            Live
          </Button>
          <Button size="sm" variant={screen === "output" ? "primary" : "ghost"} icon={<Cable size={14} />} aria-current={screen === "output" ? "page" : undefined} onClick={() => setScreen("output")}>
            Sortie
          </Button>
        </nav>
        <span className="ml-1 max-w-44 min-w-0 truncate text-sm" title={info?.path ?? undefined}>
          {info?.name ?? "…"}
          {info?.dirty && <span className="ml-1.5 text-xs text-warning">• non enregistré</span>}
        </span>
        <div className="ml-auto flex items-center gap-2">
          {status === "simulation" ? <SimBadge /> : status ? <StatusPill state={status} device={snap!.output.name} /> : null}
          {snap && (
            <span className="tabular whitespace-nowrap text-xs text-text-muted" title="Cadence du moteur et retard moyen du tick">
              {snap.stats.fps} i/s · {snap.stats.avg_late_us} µs
            </span>
          )}
          {link?.kind === "browser-preview" && (
            <span className="whitespace-nowrap rounded-pill border border-warning/60 px-2 py-0.5 text-xs text-warning" title="Aperçu navigateur (développement)">Aperçu</span>
          )}
          <Button size="sm" variant="ghost" icon={<FolderOpen size={14} />} onClick={() => void fileOps.open()}>Ouvrir</Button>
          <Button size="sm" variant="secondary" icon={<Save size={14} />} onClick={() => void fileOps.save()}>Enregistrer</Button>
        </div>
      </header>

      <ConfirmDialog
        open={recovery !== null}
        // Pas de fermeture implicite (Échap, clic à côté) : le choix doit être explicite.
        onOpenChange={() => {}}
        onCancel={() => {
          if (link) void run(link.recoveryDiscard());
          setRecovery(null);
        }}
        cancelLabel="Supprimer la copie"
        danger={false}
        title="Récupérer le travail non enregistré ?"
        description={
          recovery
            ? `Luma s'est arrêté sans que « ${recovery.name} » soit enregistré. Une copie de secours du ${new Date(recovery.saved_at * 1000).toLocaleString("fr-FR")} est disponible. « Supprimer la copie » l'efface définitivement.`
            : ""
        }
        confirmLabel="Récupérer"
        onConfirm={async () => {
          if (!link) return;
          setRecovery(null);
          if (await run(link.recoveryRestore(), "Show récupéré : pensez à l'enregistrer")) await refresh();
        }}
      />

      <main className="min-h-0 flex-1 p-1">
        {!snap || !view ? (
          <p className="p-6 text-sm text-text-muted" aria-live="polite">Connexion au moteur…</p>
        ) : screen === "console" ? (
          <div className="grid h-full min-h-0 grid-cols-[minmax(560px,640px)_1fr] gap-1">
            {link && <Console snap={snap} send={send} link={link} run={run} />}
            <div className="flex min-h-0 flex-col gap-1">
            {link && <FxPanel key={epoch} snap={snap} patch={view.patch} send={send} link={link} run={run} />}
            <section aria-label="Plan de scène" className="flex min-h-0 flex-1 flex-col gap-2 rounded-md bg-surface p-3">
              <div className="flex items-center justify-between">
                <h2 className="text-xs font-semibold tracking-wider text-text-muted uppercase">Plan de scène</h2>
                <span className="tabular text-xs text-text-muted">{snap.output.frames_sent} trames · {snap.output.name}</span>
              </div>
              <div className="min-h-0 flex-1">
                {view.patch.fixtures.length === 0 ? (
                  <div className="flex h-full flex-col items-center justify-center gap-2 text-center">
                    <p className="text-lg font-semibold">Le plan est vide</p>
                    <p className="text-sm text-text-muted">Ajoutez vos projecteurs dans l'écran Patch.</p>
                    <Button variant="primary" onClick={() => setScreen("patch")}>Ouvrir le patch</Button>
                  </div>
                ) : (
                  <Plan2D fixtures={view.patch.fixtures} views={snap.fixtures} />
                )}
              </div>
            </section>
            </div>
          </div>
        ) : screen === "output" ? (
          link && <OutputView link={link} snap={snap} run={run} />
        ) : screen === "playlist" ? (
          link && <PlaylistView key={epoch} link={link} run={run} onOpenTimeline={(id) => (setTimelineItem(id), setScreen("timeline"))} />
        ) : screen === "timeline" ? (
          link && <TimelineView key={epoch} link={link} run={run} snap={snap} patch={view.patch} itemId={timelineItem} setItemId={setTimelineItem} />
        ) : screen === "live" ? (
          link && <LiveView key={epoch} link={link} run={run} snap={snap} view={view} setView={setView} />
        ) : screen === "effects" ? (
          link && <EffectsView link={link} patch={view.patch} run={run} />
        ) : (
          link && <PatchView link={link} view={view} setView={setView} snap={snap} run={run} />
        )}
      </main>
    </div>
  );
}
