import type { PadData } from "../components/Pad";
import { PadGrid } from "../components/Pad";
import { Fader } from "../components/Fader";
import { Toggle, Button } from "../components/Button";
import { Pager } from "../components/Controls";
import type { Command, Snapshot } from "../engine/types";

/** Surface de jeu (S01, partie gauche) : 8 colonnes × 8 pads couleur, faders, mute, master, noir. */
export function Console({ snap, send }: { snap: Snapshot; send: (c: Command) => void }) {
  const cols = snap.surface.columns;
  const pads: PadData[] = [];
  for (let r = 0; r < 8; r++) {
    for (const col of cols) {
      const p = col.pads[r];
      pads.push(col.group_id ? { color: p.color, state: p.active ? "active" : "idle" } : { color: null, state: "empty" });
    }
  }
  const empty = cols.every((c) => !c.group_id);

  return (
    <section aria-label="Surface de jeu" className="flex flex-col gap-3 rounded-md bg-surface p-3">
      <div className="flex items-center gap-2">
        <Pager page={snap.surface.page} total={20} onChange={(page) => send({ type: "page_set", page })} />
        <Button size="sm" variant="ghost" onClick={() => send({ type: "clear" })}>
          Remettre à zéro
        </Button>
        <span className="ml-auto text-xs text-text-muted">Pads : couleur du groupe · faders : niveau</span>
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
          onPress={(i) => send({ type: "pad_press", col: (i % 8) + 1, row: Math.floor(i / 8) + 1 })}
          onRelease={(i) => send({ type: "pad_release", col: (i % 8) + 1, row: Math.floor(i / 8) + 1 })}
        />
      </div>
      {empty && (
        <p className="text-sm text-text-muted">Page sans groupe affecté. La page 1 porte les groupes du patch.</p>
      )}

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
