import { useState } from "react";
import { ArrowDown, ArrowUp, Plus, Save, Trash2 } from "lucide-react";
import { Button, IconButton } from "../components/Button";
import { NumberField, Select } from "../components/Controls";
import type { Attr, Channel, Profile } from "../engine/types";

const ATTRS: { value: Attr; label: string }[] = [
  { value: "dimmer", label: "Intensité" },
  { value: "red", label: "Rouge" },
  { value: "green", label: "Vert" },
  { value: "blue", label: "Bleu" },
  { value: "white", label: "Blanc" },
  { value: "amber", label: "Ambre" },
  { value: "uv", label: "UV" },
  { value: "strobe", label: "Strobe" },
  { value: "shutter", label: "Obturateur" },
  { value: "pan", label: "Pan" },
  { value: "pan_fine", label: "Pan fin" },
  { value: "tilt", label: "Tilt" },
  { value: "tilt_fine", label: "Tilt fin" },
  { value: "color_wheel", label: "Roue de couleurs" },
  { value: "gobo", label: "Gobo" },
  { value: "special", label: "Autre (valeur fixe)" },
];
const KINDS = ["par", "wash", "spot", "beam", "moving_head", "bar", "matrix", "strobe", "laser", "smoke", "dimmer", "other"];
const KIND_LABEL: Record<string, string> = {
  par: "PAR", wash: "Wash", spot: "Spot", beam: "Beam", moving_head: "Lyre", bar: "Barre LED", matrix: "Matrice",
  strobe: "Stroboscope", laser: "Laser", smoke: "Fumée", dimmer: "Gradateur", other: "Autre",
};
const RANGED: Attr[] = ["dimmer", "red", "green", "blue", "white", "amber", "uv"];
const label = (a: Attr) => ATTRS.find((x) => x.value === a)?.label ?? a;

/** Éditeur manuel de profil (« Mes projecteurs ») : modes, canaux typés, valeur par défaut, plage utile. */
export function ProfileEditor({ initial, onSave, onCancel }: { initial: Profile; onSave: (p: Profile) => void; onCancel: () => void }) {
  const [p, setP] = useState<Profile>(() => structuredClone(initial));
  const [m, setM] = useState(0);
  const mode = p.modes[m];
  const setMode = (ch: Channel[]) => setP({ ...p, modes: p.modes.map((x, i) => (i === m ? { ...x, channels: ch } : x)) });
  const setCh = (i: number, c: Partial<Channel>) => setMode(mode.channels.map((x, j) => (j === i ? { ...x, ...c } : x)));
  const swap = (i: number, j: number) => {
    const ch = [...mode.channels];
    [ch[i], ch[j]] = [ch[j], ch[i]];
    setMode(ch);
  };

  return (
    <form
      className="flex flex-col gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        onSave(p);
      }}
    >
      <div className="flex flex-wrap items-end gap-2">
        <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
          Fabricant
          <input required maxLength={60} value={p.manufacturer} onChange={(e) => setP({ ...p, manufacturer: e.target.value })} className="h-8 w-44 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text" />
        </label>
        <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
          Modèle
          <input required maxLength={60} value={p.model} onChange={(e) => setP({ ...p, model: e.target.value })} className="h-8 w-44 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text" />
        </label>
        <Select label="Type" value={p.kind} onChange={(kind) => setP({ ...p, kind })} options={KINDS.map((k) => ({ value: k, label: KIND_LABEL[k] }))} />
      </div>

      <div className="flex flex-wrap items-end gap-1" role="group" aria-label="Modes">
        {p.modes.map((x, i) => (
          <Button key={i} type="button" size="sm" variant={i === m ? "primary" : "secondary"} aria-current={i === m} onClick={() => setM(i)}>
            {x.name || "(sans nom)"} · {x.channels.length} can.
          </Button>
        ))}
        <Button
          type="button"
          size="sm"
          variant="ghost"
          icon={<Plus size={12} />}
          onClick={() => {
            setP({ ...p, modes: [...p.modes, { name: `Mode ${p.modes.length + 1}`, channels: structuredClone(mode.channels) }] });
            setM(p.modes.length);
          }}
        >
          Dupliquer le mode
        </Button>
        {p.modes.length > 1 && (
          <Button
            type="button"
            size="sm"
            variant="ghost"
            icon={<Trash2 size={12} />}
            onClick={() => {
              setP({ ...p, modes: p.modes.filter((_, i) => i !== m) });
              setM(0);
            }}
          >
            Retirer ce mode
          </Button>
        )}
      </div>

      <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
        Nom du mode
        <input
          required
          maxLength={40}
          value={mode.name}
          onChange={(e) => setP({ ...p, modes: p.modes.map((x, i) => (i === m ? { ...x, name: e.target.value } : x)) })}
          className="h-8 w-56 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text"
        />
      </label>

      <table className="w-full border-collapse text-sm">
        <thead className="text-left text-xs text-text-muted uppercase">
          <tr>
            <th className="w-10 px-1 py-1 font-semibold">Can.</th>
            <th className="px-1 py-1 font-semibold">Nom</th>
            <th className="px-1 py-1 font-semibold">Fonction</th>
            <th className="px-1 py-1 font-semibold">Défaut</th>
            <th className="px-1 py-1 font-semibold">Plage utile</th>
            <th className="px-1 py-1"><span className="sr-only">Ordre et retrait</span></th>
          </tr>
        </thead>
        <tbody>
          {mode.channels.map((c, i) => (
            <tr key={i} className="border-t border-border">
              <td className="tabular px-1 py-1 text-text-muted">{i + 1}</td>
              <td className="px-1 py-1">
                <input
                  aria-label={`Nom du canal ${i + 1}`}
                  required
                  maxLength={40}
                  value={c.name}
                  onChange={(e) => setCh(i, { name: e.target.value })}
                  className="h-8 w-36 rounded-sm border border-border-input bg-surface-3 px-2 text-text"
                />
              </td>
              <td className="px-1 py-1">
                <select
                  aria-label={`Fonction du canal ${i + 1}`}
                  value={c.attr}
                  onChange={(e) => {
                    const attr = e.target.value as Attr;
                    setCh(i, { attr, range: RANGED.includes(attr) ? c.range : undefined, default: attr === "pan" || attr === "tilt" ? 128 : c.default });
                  }}
                  className="h-8 rounded-sm border border-border-input bg-surface-3 px-1.5 text-text"
                >
                  {ATTRS.map((a) => (
                    <option key={a.value} value={a.value}>{a.label}</option>
                  ))}
                </select>
              </td>
              <td className="px-1 py-1">
                <NumberField label={`Valeur par défaut du canal ${i + 1}`} hideLabel value={c.default} min={0} max={255} onChange={(v) => setCh(i, { default: v })} />
              </td>
              <td className="px-1 py-1">
                {RANGED.includes(c.attr) ? (
                  <span className="inline-flex items-center gap-1">
                    <input
                      type="checkbox"
                      aria-label={`Limiter la plage utile du canal ${i + 1}`}
                      checked={!!c.range}
                      onChange={(e) => setCh(i, { range: e.target.checked ? [0, 255] : undefined })}
                      className="size-4 accent-[var(--luma-accent)]"
                    />
                    {c.range && (
                      <>
                        <NumberField label={`Bas de plage du canal ${i + 1}`} hideLabel value={c.range[0]} min={0} max={254} onChange={(v) => setCh(i, { range: [v, c.range![1]] })} />
                        <NumberField
                          label={`Haut de plage du canal ${i + 1}`}
                          hideLabel
                          value={c.range[1]}
                          min={1}
                          max={255}
                          invalid={c.range[0] >= c.range[1] ? "bas ≥ haut" : undefined}
                          onChange={(v) => setCh(i, { range: [c.range![0], v] })}
                        />
                      </>
                    )}
                  </span>
                ) : (
                  <span className="text-xs text-text-muted">—</span>
                )}
              </td>
              <td className="whitespace-nowrap px-1 py-1 text-right">
                <IconButton size="sm" label={`Monter ${label(c.attr)} (canal ${i + 1})`} icon={<ArrowUp size={12} />} disabled={i === 0} onClick={() => swap(i, i - 1)} />
                <IconButton size="sm" label={`Descendre ${label(c.attr)} (canal ${i + 1})`} icon={<ArrowDown size={12} />} disabled={i === mode.channels.length - 1} onClick={() => swap(i, i + 1)} />
                <IconButton size="sm" label={`Retirer le canal ${i + 1}`} icon={<Trash2 size={12} />} disabled={mode.channels.length === 1} onClick={() => setMode(mode.channels.filter((_, j) => j !== i))} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <div className="flex items-center gap-2">
        <Button type="button" size="sm" variant="ghost" icon={<Plus size={12} />} disabled={mode.channels.length >= 512} onClick={() => setMode([...mode.channels, { attr: "dimmer", name: `Canal ${mode.channels.length + 1}`, default: 0 }])}>
          Ajouter un canal
        </Button>
        <span className="ml-auto flex gap-2">
          <Button type="button" onClick={onCancel}>Annuler</Button>
          <Button type="submit" variant="primary" icon={<Save size={14} />}>Enregistrer dans « Mes projecteurs »</Button>
        </span>
      </div>
      <p className="text-xs text-text-muted">Les shows qui utilisent déjà ce profil gardent leur copie : rajoutez les projecteurs pour profiter des changements.</p>
    </form>
  );
}
