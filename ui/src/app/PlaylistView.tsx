import { useCallback, useEffect, useState } from "react";
import { ArrowDown, ArrowUp, FilePlus2, FolderSearch, GanttChart, Pause, Play, SkipBack, SkipForward, SlidersHorizontal, Square, Trash2 } from "lucide-react";
import { Button, IconButton } from "../components/Button";
import { NumberField } from "../components/Controls";
import { FormDialog, Menu } from "../components/Overlays";
import type { EngineLink } from "../engine/link";
import type { AiSettings, LightMode, PlaylistEntry, TransportView } from "../engine/types";
import { AiSettingsForm } from "./LiveView";
import { globalShortcutsAllowed } from "../lib/shortcuts";

type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

const clock = (ms: number) => {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

/** Playlist et transport (S04/S05) : médias audio, pauses, enchaînement automatique. */
export function PlaylistView({ link, run, onOpenTimeline }: { link: EngineLink; run: Run; onOpenTimeline: (itemId: string) => void }) {
  const [list, setList] = useState<PlaylistEntry[] | null>(null);
  const [t, setT] = useState<TransportView | null>(null);
  const [aiFor, setAiFor] = useState<PlaylistEntry | null>(null);
  // Brouillon des réglages IA du média ouvert : `null` = réglages généraux du show.
  const [aiDraft, setAiDraft] = useState<AiSettings | null>(null);

  useEffect(() => {
    void run(link.playlist()).then((l) => l && setList(l));
  }, [link, run]);

  // Position et état du transport : rafraîchis 5 fois par seconde tant que l'écran est ouvert.
  useEffect(() => {
    let alive = true;
    const poll = () => void link.transport().then((v) => alive && setT(v), () => {});
    poll();
    const id = setInterval(poll, 200);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, [link]);

  const apply = (l: PlaylistEntry[] | undefined) => l && setList(l);
  const act = useCallback(
    async (p: Promise<TransportView>) => {
      const v = await run(p);
      if (v) setT(v);
    },
    [run],
  );

  // Espace = lecture / pause (hors champs de saisie, comme les autres raccourcis globaux).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== " " || e.repeat || e.ctrlKey || e.altKey || !globalShortcutsAllowed(e.target)) return;
      if (e.target instanceof HTMLButtonElement) return; // un bouton focalisé garde son propre Espace
      e.preventDefault();
      void act(link.transportToggle());
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [act, link]);

  if (!list) return <p className="p-6 text-sm text-text-muted" aria-live="polite">Chargement de la playlist…</p>;

  const current = t?.index ?? null;
  const cur = current !== null ? list[current] : undefined;
  const update = async (e: PlaylistEntry, change: Partial<PlaylistEntry>) => {
    const { missing: _missing, ...item } = { ...e, ...change };
    apply(await run(link.playlistUpdate(item)));
  };
  const inPause = !!t?.waiting || t?.pause_remaining_ms != null;
  const status = t?.waiting
    ? "Pause : attend « Continuer »"
    : t?.pause_remaining_ms != null
      ? `Pause : reprise dans ${Math.ceil(t.pause_remaining_ms / 1000)} s`
      : t?.loading
        ? "Chargement…"
        : t?.playing
          ? "Lecture"
          : cur
            ? "En pause"
            : "Arrêté";

  return (
    <div className="flex h-full min-h-0 flex-col gap-1">
      <section aria-label="Transport" className="flex flex-wrap items-center gap-3 rounded-md bg-surface p-3">
        <span className="inline-flex gap-1">
          <IconButton label="Précédent" icon={<SkipBack size={16} />} disabled={!list.length} onClick={() => void act(link.transportStep(-1))} />
          <Button variant="primary" icon={t?.playing ? <Pause size={16} /> : <Play size={16} />} disabled={!list.length} onClick={() => void act(link.transportToggle())} title="Espace">
            {t?.playing ? "Pause" : inPause ? "Continuer" : "Lecture"}
          </Button>
          <IconButton label="Suivant" icon={<SkipForward size={16} />} disabled={!list.length} onClick={() => void act(link.transportStep(1))} />
          <IconButton label="Arrêter" icon={<Square size={16} />} disabled={current === null} onClick={() => void act(link.transportStop())} />
        </span>
        <div className="flex min-w-64 flex-1 flex-col gap-1">
          <span className="flex justify-between gap-2 text-sm">
            <span className="truncate font-semibold">{cur ? `${(current ?? 0) + 1}. ${cur.title}` : "Aucun média en cours"}</span>
            <span className="shrink-0 text-xs text-text-muted" aria-live="polite">{status}</span>
          </span>
          <span className="flex items-center gap-2">
            <span className="tabular w-10 text-right text-xs text-text-muted">{clock(t?.position_ms ?? 0)}</span>
            <input
              type="range"
              aria-label="Position dans le morceau"
              min={0}
              max={Math.max(1, t?.duration_ms ?? 0)}
              step={100}
              value={t?.position_ms ?? 0}
              disabled={!t?.duration_ms}
              aria-valuetext={`${clock(t?.position_ms ?? 0)} sur ${clock(t?.duration_ms ?? 0)}`}
              onChange={(e) => void act(link.transportSeek(Number(e.target.value)))}
              className="flex-1 accent-[var(--luma-accent)]"
            />
            <span className="tabular w-10 text-xs text-text-muted">{clock(t?.duration_ms ?? 0)}</span>
          </span>
        </div>
        <label className="inline-flex items-center gap-2 text-xs text-text-muted">
          Volume général
          <input
            type="range"
            min={0}
            max={100}
            value={t?.master ?? 100}
            aria-valuetext={`${t?.master ?? 100} %`}
            onChange={(e) => void act(link.transportMaster(Number(e.target.value)))}
            className="w-28 accent-[var(--luma-accent)]"
          />
          <span className="tabular w-9 text-text">{t?.master ?? 100} %</span>
        </label>
        <p className="w-full text-xs text-text-muted" role="status">
          Sortie audio : {t?.output.device ?? "ouverte à la première lecture"}
          {(t?.error || t?.output.error) && <span className="ml-2 text-danger">{t?.error ?? t?.output.error}</span>}
        </p>
      </section>

      <section aria-label="Playlist" className="flex min-h-0 flex-1 flex-col gap-2 rounded-md bg-surface p-3">
        <div className="flex flex-wrap gap-1">
          <Button
            variant="secondary"
            icon={<FilePlus2 size={14} />}
            onClick={async () => {
              const paths = await link.pickAudioFiles(true);
              if (paths.length) apply(await run(link.playlistAdd(paths), `${paths.length} média${paths.length > 1 ? "s" : ""} ajouté${paths.length > 1 ? "s" : ""}`));
            }}
          >
            Ajouter des fichiers audio…
          </Button>
          <Menu
            trigger={<Button variant="ghost">Ajouter une pause</Button>}
            items={[
              { label: "Pause indéfinie (attend Continuer)", onSelect: async () => apply(await run(link.playlistAddPause(null))) },
              ...[5, 10, 30, 60].map((s) => ({ label: `Pause de ${s} s`, onSelect: async () => apply(await run(link.playlistAddPause(s * 1000))) })),
            ]}
          />
          <span className="ml-auto self-center text-xs text-text-muted">Espace : lecture / pause · fin de morceau : ligne suivante automatiquement</span>
        </div>

        <div className="min-h-0 flex-1 overflow-auto rounded-md border border-border">
          {list.length === 0 ? (
            <div className="flex h-full min-h-40 flex-col items-center justify-center gap-1 p-6 text-center">
              <p className="text-lg font-semibold">Playlist vide</p>
              <p className="text-sm text-text-muted">Ajoutez des fichiers audio (MP3, WAV, FLAC, OGG, M4A). Rangez-les à côté du show pour qu'il les retrouve s'il est déplacé.</p>
            </div>
          ) : (
            <table className="w-full border-collapse text-sm">
              <thead className="sticky top-0 z-10 bg-surface-2 text-left text-xs text-text-muted uppercase">
                <tr>
                  <th className="w-10 px-2 py-2 font-semibold">N°</th>
                  <th className="px-2 py-2 font-semibold">Titre</th>
                  <th className="px-2 py-2 font-semibold">Durée</th>
                  <th className="px-2 py-2 font-semibold">Volume</th>
                  <th className="px-2 py-2 font-semibold">Fondus entrée / sortie (s)</th>
                  <th className="px-2 py-2 font-semibold">Boucle</th>
                  <th className="px-2 py-2 font-semibold">Lumière</th>
                  <th className="px-2 py-2"><span className="sr-only">Actions</span></th>
                </tr>
              </thead>
              <tbody>
                {list.map((e, i) => (
                  <tr key={e.id} aria-current={i === current} className={`border-t border-border ${i === current ? "bg-surface-3" : ""}`}>
                    <td className="tabular px-2 py-1 text-text-muted">{i + 1}</td>
                    <td className="px-2 py-1">
                      <input
                        aria-label={`Titre de la ligne ${i + 1}`}
                        defaultValue={e.title}
                        key={e.title}
                        maxLength={80}
                        onBlur={(ev) => ev.target.value.trim() && ev.target.value !== e.title && void update(e, { title: ev.target.value })}
                        onKeyDown={(ev) => ev.key === "Enter" && ev.currentTarget.blur()}
                        className="h-8 w-full min-w-40 rounded-sm border border-transparent bg-transparent px-1.5 text-text hover:border-border-input focus:border-border-input"
                      />
                      {e.missing && (
                        <span className="flex items-center gap-2 px-1.5 text-xs text-warning">
                          Fichier introuvable
                          <Button
                            size="sm"
                            variant="ghost"
                            icon={<FolderSearch size={12} />}
                            onClick={async () => {
                              const [p] = await link.pickAudioFiles(false);
                              if (p) apply(await run(link.playlistLocate(e.id, p), "Fichier retrouvé"));
                            }}
                          >
                            Localiser
                          </Button>
                        </span>
                      )}
                    </td>
                    <td className="tabular whitespace-nowrap px-2 py-1 text-text-muted">
                      {e.kind === "pause" ? (
                        <select
                          aria-label={`Durée de la pause ligne ${i + 1}`}
                          value={e.duration_ms ?? ""}
                          onChange={(ev) => void update(e, { duration_ms: ev.target.value === "" ? null : Number(ev.target.value) })}
                          className="h-8 rounded-sm border border-border-input bg-surface-3 px-1.5 text-text"
                        >
                          <option value="">indéfinie</option>
                          {[5, 10, 15, 30, 60, 120, 300].map((s) => (
                            <option key={s} value={s * 1000}>{s} s</option>
                          ))}
                        </select>
                      ) : e.duration_ms ? (
                        clock(e.duration_ms)
                      ) : (
                        "—"
                      )}
                    </td>
                    <td className="px-2 py-1">
                      {e.kind === "audio" && (
                        <NumberField label={`Volume de ${e.title}`} hideLabel unit="%" value={e.volume} min={0} max={100} onChange={(volume) => volume !== e.volume && void update(e, { volume })} />
                      )}
                    </td>
                    <td className="px-2 py-1">
                      {e.kind === "audio" && (
                        <span className="inline-flex gap-1">
                          <NumberField label={`Fondu d'entrée de ${e.title} (secondes)`} hideLabel value={e.fade_in_ms / 1000} min={0} max={60} onChange={(s) => void update(e, { fade_in_ms: s * 1000 })} />
                          <NumberField label={`Fondu de sortie de ${e.title} (secondes)`} hideLabel value={e.fade_out_ms / 1000} min={0} max={60} onChange={(s) => void update(e, { fade_out_ms: s * 1000 })} />
                        </span>
                      )}
                    </td>
                    <td className="px-2 py-1">
                      {e.kind === "audio" && (
                        <input type="checkbox" aria-label={`Boucler ${e.title}`} checked={e.loop} onChange={(ev) => void update(e, { loop: ev.target.checked })} className="size-4 accent-[var(--luma-accent)]" />
                      )}
                    </td>
                    <td className="whitespace-nowrap px-2 py-1">
                      {e.kind === "audio" && (
                        <span className="inline-flex items-center gap-1">
                          <select
                            aria-label={`Lumière pendant ${e.title}`}
                            value={e.light_mode}
                            onChange={(ev) => void update(e, { light_mode: ev.target.value as LightMode })}
                            className="h-8 rounded-sm border border-border-input bg-surface-3 px-1.5 text-text"
                          >
                            <option value="manual">Manuel</option>
                            <option value="ai">IA</option>
                            <option value="sequence">Séquence</option>
                          </select>
                          <IconButton label={`Réglages IA de ${e.title}`} icon={<SlidersHorizontal size={14} />} onClick={() => (setAiFor(e), setAiDraft(e.ai_settings))} />
                          <IconButton label={`Timeline de ${e.title}`} icon={<GanttChart size={14} />} onClick={() => onOpenTimeline(e.id)} />
                        </span>
                      )}
                    </td>
                    <td className="whitespace-nowrap px-2 py-1 text-right">
                      <IconButton label={`Lire la ligne ${i + 1}`} icon={<Play size={14} />} onClick={() => void act(link.transportGo(i))} />
                      <IconButton label={`Monter la ligne ${i + 1}`} icon={<ArrowUp size={14} />} disabled={i === 0} onClick={async () => apply(await run(link.playlistMove(e.id, i - 1)))} />
                      <IconButton label={`Descendre la ligne ${i + 1}`} icon={<ArrowDown size={14} />} disabled={i === list.length - 1} onClick={async () => apply(await run(link.playlistMove(e.id, i + 1)))} />
                      <IconButton label={`Retirer la ligne ${i + 1}`} icon={<Trash2 size={14} />} onClick={async () => apply(await run(link.playlistDelete(e.id)))} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </section>

      <FormDialog
        open={aiFor !== null}
        onOpenChange={(o) => !o && (setAiFor(null), setAiDraft(null))}
        title={`Réglages IA : ${aiFor?.title ?? ""}`}
        description="Utilisés quand ce média est en mode lumière « IA ». Sinon, les réglages généraux de l'écran Live s'appliquent."
        width={520}
      >
        {aiFor && (
          <div className="flex flex-col gap-3 text-sm">
            <label className="inline-flex items-center gap-2">
              <input
                type="checkbox"
                checked={aiDraft === null}
                onChange={async (ev) => setAiDraft(ev.target.checked ? null : (aiFor.ai_settings ?? (await link.live()).config.settings))}
                className="size-4 accent-[var(--luma-accent)]"
              />
              Réglages généraux du show
            </label>
            {aiDraft && <AiSettingsForm value={aiDraft} onChange={setAiDraft} />}
            <div className="flex justify-end">
              <Button
                variant="primary"
                onClick={async () => {
                  await update(aiFor, { ai_settings: aiDraft });
                  setAiFor(null);
                  setAiDraft(null);
                }}
              >
                Enregistrer
              </Button>
            </div>
          </div>
        )}
      </FormDialog>
    </div>
  );
}
