import { useRef, useState, type KeyboardEvent } from "react";
import { labelOn } from "../lib/color";
import { ContextMenu, type MenuEntry } from "./Overlays";

export type PadState = "empty" | "idle" | "active" | "held";

export interface PadData {
  /** Couleur DMX réelle (remplissage). null = case vide. */
  color: string | null;
  label?: string;
  state: PadState;
  /** Comportement momentané (flash) : bordure en pointillés. */
  momentary?: boolean;
}

/**
 * Un pad. Le remplissage est TOUJOURS la couleur de sortie : les états passent par
 * l'anneau (actif), un liseré épais (maintenu) ou des pointillés (momentané).
 */
export function Pad({
  data,
  tabIndex,
  onPress,
  onRelease,
  name,
}: {
  data: PadData;
  tabIndex: number;
  onPress: () => void;
  onRelease?: () => void;
  name: string;
}) {
  const empty = data.color === null;
  const fill = data.color ?? "transparent";
  const ring =
    data.state === "active"
      ? "outline-2 outline-offset-1 outline-selection"
      : data.state === "held"
        ? "outline-[3px] outline-offset-1 outline-accent"
        : "";
  return (
    <button
      type="button"
      role="gridcell"
      tabIndex={tabIndex}
      aria-label={name}
      aria-pressed={data.state === "active" || data.state === "held"}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        onPress();
      }}
      onPointerUp={() => onRelease?.()}
      onPointerCancel={() => onRelease?.()}
      onKeyDown={(e) => {
        if ((e.key === "Enter" || e.key === " ") && !e.repeat) {
          e.preventDefault();
          onPress();
        }
      }}
      onKeyUp={(e) => {
        if (e.key === "Enter" || e.key === " ") onRelease?.();
      }}
      style={{ backgroundColor: fill, color: empty ? undefined : labelOn(fill) }}
      className={`relative flex min-h-11 min-w-11 items-end justify-start overflow-hidden rounded-xs border p-1 text-left text-xs leading-none font-semibold ${
        empty ? "border-dashed border-border-input text-text-muted" : data.momentary ? "border-2 border-dashed border-bg/70" : "border-black/30"
      } ${ring}`}
    >
      <span className="line-clamp-2">{data.label}</span>
    </button>
  );
}

/**
 * Grille de pads (role=grid) avec focus itinérant : Tab entre une fois, les flèches se déplacent,
 * Début/Fin vont au bord de la ligne.
 */
export function PadGrid({
  rows,
  cols,
  pads,
  onPress,
  onRelease,
  label,
  menu,
}: {
  /** Menu contextuel (clic droit / Maj+F10) d'un pad, ou null s'il n'en a pas. */
  menu?: (index: number) => MenuEntry[] | null;
  rows: number;
  cols: number;
  pads: PadData[]; // rangée par rangée, longueur rows*cols
  onPress: (index: number) => void;
  onRelease?: (index: number) => void;
  label: string;
}) {
  const [focus, setFocus] = useState(0);
  const ref = useRef<HTMLDivElement>(null);

  const move = (next: number) => {
    const clamped = Math.max(0, Math.min(rows * cols - 1, next));
    setFocus(clamped);
    ref.current?.querySelectorAll<HTMLElement>('[role="gridcell"]')[clamped]?.focus();
  };

  const onKey = (e: KeyboardEvent) => {
    const r = Math.floor(focus / cols);
    const map: Record<string, number> = {
      ArrowRight: focus + 1,
      ArrowLeft: focus - 1,
      ArrowDown: focus + cols,
      ArrowUp: focus - cols,
      Home: r * cols,
      End: r * cols + cols - 1,
    };
    if (e.key in map) {
      e.preventDefault();
      move(map[e.key]);
    }
  };

  return (
    <div
      ref={ref}
      role="grid"
      aria-label={label}
      onKeyDown={onKey}
      className="grid gap-1"
      style={{ gridTemplateColumns: `repeat(${cols}, minmax(44px, 1fr))` }}
    >
      {Array.from({ length: rows }, (_, r) => (
        <div role="row" key={r} className="contents">
          {Array.from({ length: cols }, (_, c) => {
            const i = r * cols + c;
            const items = menu?.(i);
            const pad = (
              <Pad
                key={i}
                name={`Colonne ${c + 1}, ligne ${r + 1}${pads[i].label ? ` : ${pads[i].label}` : ""}`}
                data={pads[i]}
                tabIndex={i === focus ? 0 : -1}
                onPress={() => {
                  setFocus(i);
                  onPress(i);
                }}
                onRelease={() => onRelease?.(i)}
              />
            );
            return items ? (
              <ContextMenu key={i} items={items}>
                {pad}
              </ContextMenu>
            ) : (
              pad
            );
          })}
        </div>
      ))}
    </div>
  );
}
