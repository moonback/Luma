import { useState } from "react";
import { Circle } from "lucide-react";
import type { PadData } from "../components/Pad";
import type { EngineLink } from "../engine/link";
import type { MemBehavior } from "../engine/types";
import { PadGrid } from "../components/Pad";
import { Fader } from "../components/Fader";
import { Toggle, Button } from "../components/Button";
import { Pager } from "../components/Controls";
import type { Command, Snapshot } from "../engine/types";

/** Surface de jeu (S01, partie gauche) : 8 colonnes × 8 pads couleur, faders, mute, master, noir. */
type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

/** Couleurs proposées pour un pad mémoire (mêmes teintes que les pads de groupe). */
const PAD_COLORS: [string, string][] = [
  ["#ffffff", "blanc"], ["#ff0000", "rouge"], ["#ff6000", "orange"], ["#ffc800", "jaune"],
  ["#00ff00", "vert"], ["#0040ff", "bleu"], ["#a000ff", "violet"], ["#ff008c", "rose"],
];

export function Console({ snap, send, link, run }: { snap: Snapshot; send: (c: Command) => void; link: EngineLink; run: Run }) {
  const [rec, setRec] = useState(false);
  // Mémoire en cours de déplacement : le prochain pad mémoire touché la reçoit.
  const [moving, setMoving] = useState<[number, number, number] | null>(null);
  const cols = snap.surface.columns;
  const page = snap.surface.page;
  const pads: PadData[] = [];
  for (let r = 0; r < 8; r++) {
    for (const col of cols) {
      const p = col.pads[r];
      pads.push(
        p.empty
          ? { color: null, state: "empty", label: rec && col.role === "memory" ? "REC" : undefined }
          : { color: p.color, state: p.active ? "active" : "idle", momentary: p.momentary, label: p.label ?? undefined },
      );
    }
  }
  const at = (i: number) => ({ col: (i % 8) + 1, row: Math.floor(i / 8) + 1 });
  const press = (i: number) => {
    const { col, row } = at(i);
    if (moving) {
      const from = moving;
      setMoving(null);
      if (cols[col - 1].role === "memory") void run(link.memoryMove(from, [page, col, row]), `Mémoire déplacée en ${page}·${col}.${row}`);
      return;
    }
    if (rec && cols[col - 1].role === "memory") {
      setRec(false);
      void run(link.memoryRecord(page, col, row), `Mémoire ${col}.${row} enregistrée`);
      return;
    }
    send({ type: "pad_press", col, row });
  };
  const behavior = (b: MemBehavior, i: number) => {
    const { col, row } = at(i);
    void run(link.memoryUpdate(page, col, row, { behavior: b }));
  };
  const fade = (ms: number, i: number) => {
    const { col, row } = at(i);
    void run(link.memoryUpdate(page, col, row, { fadeMs: ms }), `Fondu : ${ms / 1000} s`);
  };
  const menu = (i: number) => {
    const { col, row } = at(i);
    if (cols[col - 1].role !== "memory" || cols[col - 1].pads[row - 1].empty) return null;
    return [
      { label: "Comportement : interrupteur", onSelect: () => behavior("toggle", i) },
      { label: "Comportement : flash (tenir)", onSelect: () => behavior("flash", i) },
      { label: "Comportement : flash solo", onSelect: () => behavior("flash_solo", i) },
      { label: "", separator: true },
      { label: "Fondu : instantané", onSelect: () => fade(0, i) },
      { label: "Fondu : 1 s", onSelect: () => fade(1000, i) },
      { label: "Fondu : 3 s", onSelect: () => fade(3000, i) },
      { label: "", separator: true },
      {
        label: "Renommer…",
        onSelect: () => {
          const name = prompt("Nom de la mémoire", cols[col - 1].pads[row - 1].label ?? "");
          if (name?.trim()) void run(link.memoryUpdate(page, col, row, { name }));
        },
      },
      ...PAD_COLORS.map(([hex, name]) => ({ label: `Couleur du pad : ${name}`, onSelect: () => void run(link.memoryColor(page, col, row, hex)) })),
      { label: "Couleur du pad : automatique", onSelect: () => void run(link.memoryColor(page, col, row, null)) },
      { label: "Déplacer… (touchez ensuite un pad mémoire vide)", onSelect: () => setMoving([page, col, row]) },
      { label: "", separator: true },
      { label: "Effacer la mémoire", danger: true, onSelect: () => void run(link.memoryDelete(page, col, row), `Mémoire ${col}.${row} effacée`) },
    ];
  };

  return (
    <section aria-label="Surface de jeu" className="flex flex-col gap-3 rounded-md bg-surface p-3">
      <div className="flex items-center gap-2">
        <Pager page={snap.surface.page} total={20} onChange={(page) => send({ type: "page_set", page })} />
        <Toggle pressed={rec} tone="danger" className="whitespace-nowrap" onPressedChange={setRec} title="Enregistre l'état actuel sur le prochain pad mémoire touché">
          <Circle size={12} fill="currentColor" aria-hidden /> REC mémoire
        </Toggle>
        <Button size="sm" variant="ghost" onClick={() => send({ type: "clear" })}>
          Remettre à zéro
        </Button>
        <span className="ml-auto text-xs text-text-muted" aria-live="polite">
          {moving
            ? `Touchez un pad mémoire vide pour y déplacer la mémoire ${moving[1]}.${moving[2]}`
            : rec
              ? "Touchez un pad mémoire pour y enregistrer l'état actuel"
              : "Clic droit sur une mémoire : nom, couleur, comportement, fondu, déplacer"}
        </span>
      </div>

      <div className="grid gap-1 text-center" style={{ gridTemplateColumns: "repeat(8, minmax(44px, 1fr))" }}>
        {cols.map((c) => (
          <span key={c.col} className="truncate text-xs font-semibold text-text-muted uppercase" title={c.label}>
            {c.label || "—"}
          </span>
        ))}
      </div>
      <div data-surface-home tabIndex={-1} className="outline-none">
        <PadGrid
          label="Pads couleur par groupe"
          rows={8}
          cols={8}
          pads={pads}
          onPress={press}
          menu={menu}
          onRelease={(i) => send({ type: "pad_release", col: (i % 8) + 1, row: Math.floor(i / 8) + 1 })}
        />
      </div>

      <div className="flex items-end gap-1">
        <div className="grid flex-1 gap-1" style={{ gridTemplateColumns: "repeat(8, minmax(44px, 1fr))" }}>
          {cols.map((c) => (
            <div key={c.col} className="flex flex-col items-center gap-1.5">
              <Fader
                label={`Niveau ${c.label || `colonne ${c.col}`}`}
                value={c.level}
                muted={c.muted}
                height={112}
                onChange={(value) => send({ type: "fader", col: c.col, value })}
              />
              <Toggle
                pressed={c.muted}
                tone="danger"
                aria-label={`Couper ${c.label || `colonne ${c.col}`}`}
                disabled={!c.group_id}
                onPressedChange={(on) => send({ type: "mute", col: c.col, on })}
              >
                M
              </Toggle>
            </div>
          ))}
        </div>
        <div className="ml-3 flex flex-col items-center gap-1.5 border-l border-border pl-3">
          <Fader label="Master" tone="text" height={112} value={snap.surface.master} onChange={(value) => send({ type: "master", value })} />
          <Toggle pressed={snap.surface.blackout} tone="danger" onPressedChange={(on) => send({ type: "blackout", on })}>
            Noir
          </Toggle>
        </div>
      </div>
    </section>
  );
}
