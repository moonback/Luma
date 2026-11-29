import { useEffect, useRef, useState, type ReactNode, type WheelEvent } from "react";
import { ChevronLeft, ChevronRight, SkipBack, SkipForward, Play, Pause } from "lucide-react";
import { IconButton } from "./Button";

/** Pagineur de layout (1..total). Changer de page ne change jamais la lumière. */
export function Pager({ page, total, onChange }: { page: number; total: number; onChange: (p: number) => void }) {
  return (
    <div className="inline-flex items-center gap-1" role="group" aria-label="Page de la surface">
      <IconButton size="sm" label="Page précédente" icon={<ChevronLeft size={16} />} disabled={page <= 1} onClick={() => onChange(page - 1)} />
      <span className="tabular min-w-12 text-center text-xs text-text" aria-live="polite">
        {page}/{total}
      </span>
      <IconButton size="sm" label="Page suivante" icon={<ChevronRight size={16} />} disabled={page >= total} onClick={() => onChange(page + 1)} />
    </div>
  );
}

/** Champ numérique : molette = pas fin (Maj = ×10), flèches haut/bas idem, bornes respectées. */
export function NumberField({
  label,
  value,
  onChange,
  min,
  max,
  step = 1,
  unit,
  invalid,
  hideLabel = false,
}: {
  hideLabel?: boolean;
  label: string;
  value: number;
  onChange: (v: number) => void;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  invalid?: string;
}) {
  const [draft, setDraft] = useState(String(value));
  useEffect(() => setDraft(String(value)), [value]);
  const clamp = (v: number) => Math.max(min, Math.min(max, v));
  const id = useRef(`nf-${Math.random().toString(36).slice(2)}`).current;
  const commit = () => {
    const n = Number(draft.replace(",", "."));
    if (Number.isFinite(n)) onChange(clamp(n));
    else setDraft(String(value));
  };
  const nudge = (dir: number, big: boolean) => onChange(clamp(+(value + dir * step * (big ? 10 : 1)).toFixed(4)));
  return (
    <label htmlFor={id} className="inline-flex flex-col gap-1 text-xs text-text-muted">
      <span className={hideLabel ? "sr-only" : undefined}>{label}</span>
      <span className="inline-flex items-center gap-1">
        <input
          id={id}
          inputMode="decimal"
          value={draft}
          aria-invalid={invalid ? true : undefined}
          aria-describedby={invalid ? `${id}-err` : undefined}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter") commit();
            if (e.key === "ArrowUp" || e.key === "ArrowDown") {
              e.preventDefault();
              nudge(e.key === "ArrowUp" ? 1 : -1, e.shiftKey);
            }
          }}
          onWheel={(e: WheelEvent) => {
            if (document.activeElement === e.currentTarget) nudge(e.deltaY < 0 ? 1 : -1, e.shiftKey);
          }}
          className={`tabular h-8 w-20 rounded-sm border bg-surface-3 px-2 text-sm text-text ${
            invalid ? "border-danger" : "border-border-input"
          }`}
        />
        {unit && <span className="text-xs">{unit}</span>}
      </span>
      {invalid && (
        <span id={`${id}-err`} className="text-xs text-danger">
          {invalid}
        </span>
      )}
    </label>
  );
}

/** Liste déroulante native (clavier et lecteur d'écran gérés par le système). */
export function Select({
  label,
  value,
  onChange,
  options,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  options: { value: string; label: string }[];
}) {
  return (
    <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
      {label}
      <select
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="h-8 rounded-sm border border-border-input bg-surface-3 px-2 text-sm text-text"
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.label}
          </option>
        ))}
      </select>
    </label>
  );
}

/** Vu-mètre : la hauteur est écrite dans une variable CSS via ref (pas de re-render React par image). */
export function Meter({ level, label, peakAt = 0.9 }: { level: number; label: string; peakAt?: number }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    ref.current?.style.setProperty("--lvl", String(Math.max(0, Math.min(1, level))));
  }, [level]);
  return (
    <div
      ref={ref}
      role="meter"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(level * 100)}
      className="relative h-24 w-2 overflow-hidden rounded-pill bg-surface-3"
    >
      <div
        className={`absolute inset-x-0 bottom-0 ${level >= peakAt ? "bg-danger" : "bg-success"}`}
        style={{ height: "calc(var(--lvl, 0) * 100%)" }}
      />
    </div>
  );
}

function fmt(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  return `${String(Math.floor(s / 60)).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
}

/** Transport : temps écoulé / restant, précédent, lecture/pause, suivant, barre de position. */
export function Transport({
  playing,
  positionMs,
  durationMs,
  onToggle,
  onPrev,
  onNext,
  onSeek,
  title,
}: {
  playing: boolean;
  positionMs: number;
  durationMs: number;
  onToggle: () => void;
  onPrev: () => void;
  onNext: () => void;
  onSeek: (ms: number) => void;
  title: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-2 rounded-md bg-surface-2 p-3">
      <div className="truncate text-sm font-semibold">{title}</div>
      <div className="flex items-center gap-2">
        <span className="tabular w-12 text-xs text-text">{fmt(positionMs)}</span>
        <input
          type="range"
          aria-label="Position dans le média"
          min={0}
          max={durationMs}
          value={positionMs}
          onChange={(e) => onSeek(Number(e.target.value))}
          className="h-6 flex-1 accent-[var(--luma-accent)]"
        />
        <span className="tabular w-14 text-right text-xs text-text-muted">-{fmt(durationMs - positionMs)}</span>
      </div>
      <div className="flex items-center justify-center gap-2">
        <IconButton label="Média précédent" icon={<SkipBack size={18} />} onClick={onPrev} size="lg" />
        <IconButton
          label={playing ? "Pause" : "Lecture"}
          variant="primary"
          size="lg"
          className="rounded-pill"
          icon={playing ? <Pause size={20} /> : <Play size={20} />}
          onClick={onToggle}
        />
        <IconButton label="Média suivant" icon={<SkipForward size={18} />} onClick={onNext} size="lg" />
      </div>
    </div>
  );
}
