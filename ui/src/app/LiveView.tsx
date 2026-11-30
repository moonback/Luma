import { useCallback, useEffect, useRef, useState } from "react";
import { AudioLines, Power } from "lucide-react";
import { Button, Toggle } from "../components/Button";
import { Meter, NumberField, Select } from "../components/Controls";
import type { EngineLink } from "../engine/link";
import type { AiSettings, DropFx, LiveMode, LiveSource, LiveState, MusicState, PatchView, Snapshot, StrobeMode } from "../engine/types";

type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

const STATE: Record<MusicState, { label: string; tone: string }> = {
  calm: { label: "CALME", tone: "border-border-input text-text-muted" },
  beat: { label: "BEAT", tone: "border-success text-success" },
  rise: { label: "MONTÉE", tone: "border-warning text-warning" },
  drop: { label: "DROP", tone: "border-danger text-danger" },
  peak: { label: "PIC", tone: "border-accent text-accent" },
};
const MODES: { id: LiveMode; label: string; hint: string }[] = [
  { id: "musical", label: "Musical", hint: "Couleurs et intensités suivent le rythme, effet sur les drops" },
  { id: "ambiance", label: "Ambiance", hint: "Changements lents, sans strobe ni drop" },
  { id: "manual", label: "Manuel", hint: "IA coupée : la console seule" },
];
const DROPS: { value: DropFx; label: string }[] = [
  { value: "white_flash", label: "Flash blanc" },
  { value: "strobe", label: "Stroboscope" },
  { value: "black_then_full", label: "Noir puis plein feu" },
  { value: "chase", label: "Chenillard des groupes" },
  { value: "complement", label: "Couleur complémentaire" },
  { value: "rainbow", label: "Arc-en-ciel" },
];

/** Réglages des règles de l'IA (S35) : palette, couleurs simultanées, nervosité, lyres, strobe, DROP. */
export function AiSettingsForm({ value, onChange }: { value: AiSettings; onChange: (v: AiSettings) => void }) {
  const set = (c: Partial<AiSettings>) => onChange({ ...value, ...c });
  const slider = (label: string, key: "nervousness" | "move_speed" | "move_amp", hint: string) => (
    <label className="flex flex-col gap-1 text-xs text-text-muted">
      <span className="flex justify-between">
        {label}
        <span className="tabular text-text">{value[key]}</span>
      </span>
      <input type="range" min={0} max={100} value={value[key]} aria-valuetext={`${value[key]} sur 100, ${hint}`} onChange={(e) => set({ [key]: Number(e.target.value) })} className="accent-[var(--luma-accent)]" />
    </label>
  );
  return (
    <div className="flex flex-col gap-3">
      <fieldset className="flex flex-col gap-1">
        <legend className="mb-1 text-xs text-text-muted">Palette ({value.palette.length} couleur{value.palette.length > 1 ? "s" : ""}, 1 à 8)</legend>
        <div className="flex flex-wrap items-center gap-1">
          {value.palette.map((c, i) => (
            <span key={i} className="inline-flex items-center">
              <input type="color" aria-label={`Couleur ${i + 1} de la palette`} value={c} onChange={(e) => set({ palette: value.palette.map((x, j) => (j === i ? e.target.value : x)) })} className="h-8 w-9" />
              <button type="button" aria-label={`Retirer la couleur ${i + 1}`} disabled={value.palette.length <= 1} onClick={() => set({ palette: value.palette.filter((_, j) => j !== i) })} className="px-1 text-xs text-text-muted hover:text-text disabled:opacity-30">
                ×
              </button>
            </span>
          ))}
          <Button size="sm" variant="ghost" disabled={value.palette.length >= 8} onClick={() => set({ palette: [...value.palette, "#ffffff"] })}>
            + Couleur
          </Button>
        </div>
      </fieldset>
      <div className="grid grid-cols-2 gap-3">
        <NumberField label="Couleurs simultanées" value={value.colors_at_once} min={1} max={3} onChange={(v) => set({ colors_at_once: Math.round(v) })} />
        <Select label="Strobe" value={value.strobe} onChange={(v) => set({ strobe: v as StrobeMode })} options={[{ value: "off", label: "Jamais" }, { value: "auto", label: "Auto (pics)" }, { value: "continuous", label: "Continu" }]} />
      </div>
      {slider("Nervosité (rythme des changements)", "nervousness", "0 : toutes les 16 mesures, 100 : à chaque temps")}
      {slider("Lyres : vitesse", "move_speed", "50 : une figure en 8 temps")}
      {slider("Lyres : amplitude", "move_amp", "0 : immobiles")}
      <Select label="Effet DROP" value={value.drop} onChange={(v) => set({ drop: v as DropFx })} options={DROPS} />
    </div>
  );
}

/** Mode Live (S37) : lumière réactive à n'importe quelle source (son de l'ordinateur, entrée, MIDI Clock). */
export function LiveView({ link, run, snap, view, setView }: { link: EngineLink; run: Run; snap: Snapshot; view: PatchView; setView: (v: PatchView) => void }) {
  const [st, setSt] = useState<LiveState | null>(null);
  const [choice, setChoice] = useState("system");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void run(link.live()).then((s) => s && setSt(s));
  }, [link, run]);

  // Les réglages s'enregistrent un instant après le dernier geste (pas à chaque pas d'un curseur).
  const pending = useRef<ReturnType<typeof setTimeout>>(undefined);
  const save = useCallback(
    (mode: LiveMode, settings: AiSettings) => {
      setSt((s) => (s ? { ...s, config: { mode, settings } } : s));
      clearTimeout(pending.current);
      // La réponse ne relit pas les périphériques : on garde les listes déjà affichées.
      pending.current = setTimeout(() => void run(link.liveSet({ mode, settings })).then((s) => s && setSt((prev) => ({ ...s, inputs: prev?.inputs ?? [], midi_inputs: prev?.midi_inputs ?? [] }))), 250);
    },
    [link, run],
  );

  // Clignotant de temps : change de couleur à chaque temps reçu.
  const beatDot = useRef<HTMLSpanElement>(null);
  const lastBeats = useRef(0);
  useEffect(() => {
    if (snap.live.beats !== lastBeats.current && beatDot.current) {
      lastBeats.current = snap.live.beats;
      beatDot.current.animate([{ opacity: 1 }, { opacity: 0.15 }], { duration: 220, easing: "ease-out" });
    }
  }, [snap.live.beats]);

  if (!st) return <p className="p-6 text-sm text-text-muted" aria-live="polite">Chargement du mode Live…</p>;

  const sourceOf = (v: string): LiveSource => (v === "system" ? { kind: "system" } : v.startsWith("in:") ? { kind: "input", name: v.slice(3) } : { kind: "midi_clock", port: v.slice(5) });
  const options = [
    { value: "system", label: "Son de l'ordinateur" },
    ...st.inputs.map((n) => ({ value: `in:${n}`, label: `Entrée : ${n}` })),
    ...st.midi_inputs.map((n) => ({ value: `midi:${n}`, label: `MIDI Clock : ${n}` })),
  ];
  const live = snap.live;
  const groups = [...view.patch.groups].sort((a, b) => a.sort_order - b.sort_order);

  return (
    <div className="grid h-full min-h-0 grid-cols-[320px_1fr_300px] gap-1">
      <section aria-label="Source" className="flex min-h-0 flex-col gap-3 overflow-auto rounded-md bg-surface p-3">
        <h2 className="text-xs font-semibold tracking-wider text-text-muted uppercase">Entrée</h2>
        <Select label="Source" value={choice} onChange={setChoice} options={options} />
        <div className="flex gap-1">
          <Button
            variant="primary"
            icon={<AudioLines size={14} />}
            loading={busy}
            onClick={async () => {
              setBusy(true);
              const s = await run(link.liveSource(sourceOf(choice)), "Source ouverte");
              setBusy(false);
              if (s) setSt(s);
            }}
          >
            Écouter
          </Button>
          <Button variant="ghost" icon={<Power size={14} />} disabled={!st.source} onClick={async () => setSt((await run(link.liveSource(null))) ?? st)}>
            Couper
          </Button>
        </div>
        <p className="text-xs text-text-muted" role="status">
          {st.device ? `Écoute : ${st.device}` : "Aucune source ouverte."}
          {st.error && <span className="mt-1 block text-danger">{st.error}</span>}
        </p>
        <div className="flex items-end gap-4">
          <Meter level={live.level} label="Niveau de la source" />
          <Meter level={live.bass} label="Graves" />
          <div className="flex flex-col gap-2">
            <span className={`rounded-sm border px-2 py-1 text-center text-sm font-bold tracking-wider ${STATE[live.state].tone}`} aria-live="polite">
              {STATE[live.state].label}
            </span>
            <span className="tabular flex items-center gap-2 text-lg font-semibold">
              <span ref={beatDot} aria-hidden className="inline-block size-3 rounded-full bg-accent opacity-15" />
              {live.bpm > 0 ? `${Math.round(live.bpm)} BPM` : "— BPM"}
            </span>
            <span className="text-xs text-text-muted">{live.beats} temps</span>
          </div>
        </div>
        {live.silent && live.mode !== "manual" && <p className="text-xs text-warning">Pas de son reçu : l'IA reste au calme. Ouvrez une source ou lancez un média en mode IA.</p>}
        {st.media_ai && <p className="text-xs text-accent">Un média en mode IA pilote la lumière avec sa propre analyse ; le mode Live reprend à la fin du média.</p>}
        <p className="mt-auto text-xs text-text-muted">
          Le son de l'ordinateur est capté en loopback (ce que joue la sortie audio par défaut). MIDI Clock : 24 impulsions par temps depuis un logiciel DJ ; il donne le tempo, pas le volume.
        </p>
      </section>

      <section aria-label="Mode et réglages IA" className="flex min-h-0 flex-col gap-3 overflow-auto rounded-md bg-surface p-3">
        <h2 className="text-xs font-semibold tracking-wider text-text-muted uppercase">Mode</h2>
        <div className="grid grid-cols-3 gap-1" role="group" aria-label="Mode Live">
          {MODES.map((m) => (
            <Toggle key={m.id} pressed={st.config.mode === m.id} onPressedChange={() => save(m.id, st.config.settings)} className="h-12 flex-col" title={m.hint}>
              {m.label}
            </Toggle>
          ))}
        </div>
        <p className="text-xs text-text-muted">{MODES.find((m) => m.id === st.config.mode)?.hint}. Toucher un fader ou un pad de groupe reprend la main sur ce groupe jusqu'au changement suivant de l'IA.</p>
        <h2 className="mt-2 text-xs font-semibold tracking-wider text-text-muted uppercase">Réglages de l'IA (règles, pas d'apprentissage)</h2>
        <AiSettingsForm value={st.config.settings} onChange={(s) => save(st.config.mode, s)} />
      </section>

      <section aria-label="Plafonds par groupe" className="flex min-h-0 flex-col gap-2 overflow-auto rounded-md bg-surface p-3">
        <h2 className="text-xs font-semibold tracking-wider text-text-muted uppercase">Plafond de l'IA par groupe</h2>
        <p className="text-xs text-text-muted">L'IA ne dépasse jamais ce niveau sur le groupe (la console, elle, n'est pas bridée).</p>
        {groups.map((g) => (
          <label key={g.id} className="flex items-center gap-2 text-sm">
            <span className="w-28 truncate" title={g.name}>
              {g.code} · {g.name}
            </span>
            <input
              type="range"
              min={0}
              max={100}
              defaultValue={g.max_level}
              key={`${g.id}-${g.max_level}`}
              aria-label={`Plafond de ${g.name}`}
              onPointerUp={(e) => void run(link.groupSetMax(g.id, Number(e.currentTarget.value))).then((v) => v && setView(v))}
              onKeyUp={(e) => void run(link.groupSetMax(g.id, Number(e.currentTarget.value))).then((v) => v && setView(v))}
              className="flex-1 accent-[var(--luma-accent)]"
            />
            <span className="tabular w-12 whitespace-nowrap text-right text-xs">{g.max_level} %</span>
          </label>
        ))}
      </section>
    </div>
  );
}
