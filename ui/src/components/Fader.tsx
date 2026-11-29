import { useRef, type KeyboardEvent, type PointerEvent } from "react";

/**
 * Fader vertical 0..100 (role=slider). Clavier : flèches ±1 (Maj ±10), PageUp/PageDown ±10,
 * Début = 100, Fin = 0. Pointeur : glisser n'importe où sur la piste (valeur absolue).
 * La valeur suit le geste instantanément (aucune animation : c'est une sortie).
 */
export function Fader({
  value,
  onChange,
  label,
  muted = false,
  height = 168,
  tone = "accent",
}: {
  value: number;
  onChange: (v: number) => void;
  label: string;
  muted?: boolean;
  height?: number;
  tone?: "accent" | "text";
}) {
  const track = useRef<HTMLDivElement>(null);
  const clamp = (v: number) => Math.max(0, Math.min(100, Math.round(v)));
  // Dernière valeur envoyée : la valeur affichée revient du moteur avec ~1 image de retard,
  // les appuis rapides (répétition clavier) doivent s'enchaîner depuis la valeur demandée.
  const sent = useRef(value);
  const lastProp = useRef(value);
  if (value !== lastProp.current) {
    lastProp.current = value;
    sent.current = value;
  }
  const emit = (v: number) => {
    sent.current = clamp(v);
    onChange(sent.current);
  };

  const fromPointer = (e: PointerEvent) => {
    const rect = track.current!.getBoundingClientRect();
    emit(((rect.bottom - e.clientY) / rect.height) * 100);
  };

  const onKey = (e: KeyboardEvent) => {
    const step = e.shiftKey ? 10 : 1;
    const base = sent.current;
    const next: Record<string, number> = {
      ArrowUp: base + step,
      ArrowRight: base + step,
      ArrowDown: base - step,
      ArrowLeft: base - step,
      PageUp: base + 10,
      PageDown: base - 10,
      Home: 100,
      End: 0,
    };
    if (e.key in next) {
      e.preventDefault();
      emit(next[e.key]);
    }
  };

  const fill = tone === "accent" ? "bg-accent" : "bg-text-muted";

  return (
    <div className="flex w-11 flex-col items-center gap-1">
      <span className={`tabular text-xs ${muted ? "text-danger" : "text-text-muted"}`} aria-hidden>
        {muted ? "MUTE" : value}
      </span>
      <div
        ref={track}
        role="slider"
        tabIndex={0}
        aria-label={label}
        aria-orientation="vertical"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={value}
        aria-valuetext={muted ? `${value} %, coupé` : `${value} %`}
        onKeyDown={onKey}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          fromPointer(e);
        }}
        onPointerMove={(e) => {
          if (e.currentTarget.hasPointerCapture(e.pointerId)) fromPointer(e);
        }}
        className="relative w-8 cursor-ns-resize touch-none rounded-xs bg-surface-3"
        style={{ height }}
      >
        {/* piste : 3:1 contre la surface via border-input */}
        <div className="absolute inset-y-2 left-1/2 w-1 -translate-x-1/2 rounded-pill bg-border-input" />
        <div
          className={`absolute bottom-2 left-1/2 w-1 -translate-x-1/2 rounded-pill ${muted ? "bg-danger/50" : fill}`}
          style={{ height: `calc((100% - 16px) * ${value / 100})` }}
        />
        {/* curseur ≥ 32 px de large */}
        <div
          className="absolute left-0 h-4 w-8 rounded-xs border border-border-input bg-text shadow-inset"
          style={{ bottom: `calc((100% - 16px) * ${value / 100})` }}
        >
          <div className="mx-auto mt-[7px] h-0.5 w-5 bg-bg" />
        </div>
      </div>
    </div>
  );
}
