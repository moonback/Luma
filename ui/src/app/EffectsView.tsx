import { useEffect, useState } from "react";
import { Plus, RotateCcw, Save, Trash2 } from "lucide-react";
import { Button, IconButton } from "../components/Button";
import { NumberField, Select } from "../components/Controls";
import type { EngineLink } from "../engine/link";
import type { Effect, EffectLayer, EffectsState, FxAttr, Patch, Shape } from "../engine/types";

type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

const SHAPES: { value: Shape; label: string }[] = [
  { value: "sine", label: "Sinus" },
  { value: "flash", label: "Flash" },
  { value: "triangle", label: "Triangle" },
  { value: "ramp_up", label: "Montée" },
  { value: "ramp_down", label: "Descente" },
  { value: "chase", label: "Un par un" },
  { value: "random", label: "Aléatoire" },
  { value: "fixed", label: "Fixe" },
  { value: "circle", label: "Cercle (lyres)" },
  { value: "eight", label: "Huit (lyres)" },
  { value: "pan_swing", label: "Balancier pan (lyres)" },
  { value: "tilt_swing", label: "Balancier tilt (lyres)" },
  { value: "pendulum", label: "Pendule (lyres)" },
  { value: "square", label: "Carré (lyres)" },
];
const ATTRS: { value: FxAttr; label: string }[] = [
  { value: "dimmer", label: "Intensité" },
  { value: "color", label: "Couleur (2 couleurs)" },
  { value: "position", label: "Position (lyres)" },
];
const RATES = [0.125, 0.25, 0.5, 1, 2, 4, 8];
const rateLabel = (r: number) => (r >= 1 ? `${r} par temps` : `1 tous les ${1 / r} temps`);

const NEW_LAYER: EffectLayer = { attr: "dimmer", shape: "sine", target: { kind: "all" }, rate: 1, amp: 100, spread: 0, reverse: false, group: 0, start: 0, min: 0, max: 100, color1: "#ff0000", color2: "#0040ff" };

/** Écran Effets (S19) : bibliothèque d'effets du show, éditeur à couches, boutons E1–E8. */
export function EffectsView({ link, patch, run }: { link: EngineLink; patch: Patch; run: Run }) {
  const [state, setState] = useState<EffectsState | null>(null);
  const [draft, setDraft] = useState<Effect | null>(null);

  useEffect(() => {
    void run(link.effects()).then((s) => s && setState(s));
  }, [link, run]);

  if (!state) return <p className="p-6 text-sm text-text-muted" aria-live="polite">Chargement des effets…</p>;

  const apply = (s: EffectsState | undefined, keepId?: string) => {
    if (!s) return;
    setState(s);
    setDraft(keepId ? (structuredClone(s.effects.find((e) => e.id === keepId || e.name === draft?.name.trim())) ?? null) : null);
  };
  const targetValue = (l: EffectLayer) => (l.target.kind === "group" ? `group:${l.target.id}` : l.target.kind);
  const setLayer = (i: number, l: Partial<EffectLayer>) => draft && setDraft({ ...draft, layers: draft.layers.map((x, j) => (j === i ? { ...x, ...l } : x)) });
  const sorted = [...state.effects].sort((a, b) => a.name.localeCompare(b.name, "fr"));

  return (
    <div className="grid h-full min-h-0 grid-cols-[300px_minmax(0,1fr)] gap-1">
      <section aria-label="Effets du show" className="flex min-h-0 flex-col gap-2 rounded-md bg-surface p-3">
        <div className="flex flex-wrap gap-1">
          <Button size="sm" variant="primary" icon={<Plus size={14} />} onClick={() => setDraft({ id: "", name: "Nouvel effet", layers: [{ ...NEW_LAYER }], factory: false })}>
            Nouvel effet
          </Button>
          <Button
            size="sm"
            variant="ghost"
            icon={<RotateCcw size={14} />}
            onClick={async () => {
              if (!confirm("Remettre les 8 effets d'usine dans leur état d'origine ? Vos effets personnels sont conservés.")) return;
              apply(await run(link.effectsRestoreFactory(), "Effets d'usine restaurés"));
            }}
          >
            Restaurer l'usine
          </Button>
        </div>
        <ul className="min-h-0 flex-1 overflow-auto rounded-md border border-border" aria-label="Liste des effets">
          {sorted.length === 0 && <li className="p-3 text-sm text-text-muted">Aucun effet. Créez-en un ou restaurez les effets d'usine.</li>}
          {sorted.map((e) => (
            <li key={e.id}>
              <button
                type="button"
                aria-current={draft?.id === e.id}
                onClick={() => setDraft(structuredClone(e))}
                className={`flex w-full items-center justify-between gap-2 border-b border-border px-3 py-2 text-left text-sm hover:bg-surface-2 ${draft?.id === e.id ? "bg-surface-3" : ""}`}
              >
                <span className="truncate">{e.name}</span>
                <span className="shrink-0 text-xs text-text-muted">
                  {e.factory ? "usine" : "perso"}
                  {state.slots.includes(e.id) && ` · E${state.slots.indexOf(e.id) + 1}`}
                </span>
              </button>
            </li>
          ))}
        </ul>
        <h2 className="text-xs font-semibold tracking-wider text-text-muted uppercase">Boutons E1 à E8</h2>
        <div className="grid grid-cols-2 gap-1">
          {state.slots.map((id, i) => (
            <Select
              key={i}
              label={`E${i + 1}`}
              value={id ?? ""}
              onChange={async (v) => {
                const s = await run(link.effectSlotSet(i + 1, v || null));
                if (s) setState(s); // le brouillon en cours reste ouvert
              }}
              options={[{ value: "", label: "— vide —" }, ...sorted.map((e) => ({ value: e.id, label: e.name }))]}
            />
          ))}
        </div>
      </section>

      <section aria-label="Éditeur d'effet" className="flex min-h-0 flex-col gap-3 overflow-auto rounded-md bg-surface p-3">
        {!draft ? (
          <div className="flex h-full flex-col items-center justify-center gap-1 text-center">
            <p className="text-lg font-semibold">Aucun effet sélectionné</p>
            <p className="text-sm text-text-muted">Choisissez un effet dans la liste ou créez-en un.</p>
          </div>
        ) : (
          <form
            className="flex flex-col gap-3"
            onSubmit={async (e) => {
              e.preventDefault();
              apply(await run(link.effectSave(draft), `« ${draft.name.trim()} » enregistré`), draft.id || "new");
            }}
          >
            <div className="flex flex-wrap items-end gap-2">
              <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
                Nom
                <input
                  value={draft.name}
                  maxLength={40}
                  required
                  onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                  className="h-8 w-56 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text"
                />
              </label>
              {draft.factory && <span className="pb-2 text-xs text-text-muted">Effet d'usine : modifiable, restaurable à tout moment.</span>}
              <span className="ml-auto flex gap-1">
                <Button type="submit" variant="primary" icon={<Save size={14} />}>Enregistrer</Button>
                {draft.id && (
                  <Button
                    type="button"
                    variant="danger"
                    icon={<Trash2 size={14} />}
                    onClick={async () => {
                      if (!confirm(`Supprimer l'effet « ${draft.name} » ? Son bouton sera vidé.`)) return;
                      apply(await run(link.effectDelete(draft.id), "Effet supprimé"));
                    }}
                  >
                    Supprimer
                  </Button>
                )}
              </span>
            </div>

            {draft.layers.map((l, i) => (
              <fieldset key={i} className="flex flex-wrap items-end gap-2 rounded-md border border-border p-3">
                <legend className="px-1 text-xs font-semibold text-text-muted">Couche {i + 1}</legend>
                <Select label="Agit sur" value={l.attr} onChange={(v) => setLayer(i, { attr: v as FxAttr })} options={ATTRS} />
                <Select label="Forme" value={l.shape} onChange={(v) => setLayer(i, { shape: v as Shape })} options={SHAPES} />
                <Select
                  label="Cible"
                  value={targetValue(l)}
                  onChange={(v) => setLayer(i, { target: v.startsWith("group:") ? { kind: "group", id: v.slice(6) } : ({ kind: v } as EffectLayer["target"]) })}
                  options={[
                    { value: "all", label: "Tous" },
                    { value: "odd", label: "Impairs" },
                    { value: "even", label: "Pairs" },
                    ...patch.groups.map((g) => ({ value: `group:${g.id}`, label: `${g.code} · ${g.name}` })),
                  ]}
                />
                <Select label="Vitesse" value={String(l.rate)} onChange={(v) => setLayer(i, { rate: Number(v) })} options={RATES.map((r) => ({ value: String(r), label: rateLabel(r) }))} />
                <NumberField label="Amplitude" unit="%" value={l.amp} min={0} max={100} onChange={(amp) => setLayer(i, { amp })} />
                <NumberField label="Décalage" unit="%" value={l.spread} min={0} max={100} onChange={(spread) => setLayer(i, { spread })} />
                <NumberField label="Grouper par" value={l.group ?? 0} min={0} max={32} onChange={(group) => setLayer(i, { group })} />
                <NumberField label="Départ" unit="%" value={l.start ?? 0} min={0} max={100} onChange={(start) => setLayer(i, { start })} />
                {l.attr === "dimmer" && (
                  <>
                    <NumberField label="Min" unit="%" value={l.min} min={0} max={l.max} onChange={(min) => setLayer(i, { min })} />
                    <NumberField label="Max" unit="%" value={l.max} min={l.min} max={100} onChange={(max) => setLayer(i, { max })} />
                  </>
                )}
                {l.attr === "color" && (
                  <>
                    <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
                      Couleur 1
                      <input type="color" value={l.color1} onChange={(e) => setLayer(i, { color1: e.target.value })} className="h-8 w-12 rounded-sm border border-border-input bg-surface-3" />
                    </label>
                    <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
                      Couleur 2
                      <input type="color" value={l.color2} onChange={(e) => setLayer(i, { color2: e.target.value })} className="h-8 w-12 rounded-sm border border-border-input bg-surface-3" />
                    </label>
                  </>
                )}
                <label className="inline-flex items-center gap-1.5 pb-2 text-xs text-text-muted">
                  <input type="checkbox" checked={l.reverse} onChange={(e) => setLayer(i, { reverse: e.target.checked })} className="size-4 accent-[var(--luma-accent)]" />
                  Sens inverse
                </label>
                <IconButton
                  label={`Retirer la couche ${i + 1}`}
                  icon={<Trash2 size={14} />}
                  disabled={draft.layers.length === 1}
                  onClick={() => setDraft({ ...draft, layers: draft.layers.filter((_, j) => j !== i) })}
                  className="ml-auto"
                />
              </fieldset>
            ))}
            <Button
              type="button"
              variant="ghost"
              icon={<Plus size={14} />}
              disabled={draft.layers.length >= 8}
              onClick={() => setDraft({ ...draft, layers: [...draft.layers, { ...NEW_LAYER }] })}
              className="self-start"
            >
              Ajouter une couche
            </Button>
            <p className="text-xs text-text-muted">
              L'intensité multiplie le niveau déjà présent (un projecteur éteint reste éteint). La couleur et la position remplacent ou décalent l'état du dessous.
              Lancez l'effet depuis la console (E1 à E8) après l'avoir enregistré.
            </p>
          </form>
        )}
      </section>
    </div>
  );
}
