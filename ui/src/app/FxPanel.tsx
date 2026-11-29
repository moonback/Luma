import { useEffect, useRef, useState } from "react";
import { Crosshair, Square, X } from "lucide-react";
import { Button, IconButton, Toggle } from "../components/Button";
import { Select } from "../components/Controls";
import type { EngineLink } from "../engine/link";
import type { Command, Patch, Position, Snapshot } from "../engine/types";

type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

/** Projecteurs qui ont un canal pan ou tilt dans leur mode patché. */
export function moverIds(patch: Patch): string[] {
  return patch.fixtures
    .filter((f) => patch.profiles.find((p) => p.id === f.profile_id)?.modes.find((m) => m.name === f.mode_name)?.channels.some((c) => c.attr === "pan" || c.attr === "tilt"))
    .map((f) => f.id);
}

type Multi = "tap" | "flash" | "flash_kill" | "page";
const MULTI: Record<Multi, string> = { tap: "TAP", flash: "FLASH", flash_kill: "FLASH KILL", page: "PAGE +1" };
const MULTI_HELP: Record<Multi, string> = {
  tap: "Tapez en rythme pour régler le tempo",
  flash: "Tenu : les mémoires actives passent à 100 %",
  flash_kill: "Tenu, puis touchez un pad de groupe : seul ce groupe reste allumé",
  page: "Page suivante de la surface (20 → 1)",
};

const speedLabel = (v: number) => `×${Number((2 ** ((v - 50) / 25)).toFixed(2))}`;

/** Jeu en direct (S16/S19) : boutons E1–E8, vitesse, TAP, pad XY des lyres et positions. */
export function FxPanel({ snap, patch, send, link, run }: { snap: Snapshot; patch: Patch; send: (c: Command) => void; link: EngineLink; run: Run }) {
  const fx = snap.surface.fx;
  const movers = moverIds(patch);
  const groups = patch.groups.filter((g) => g.members.some((m) => movers.includes(m)));
  const [target, setTarget] = useState("all");
  const [positions, setPositions] = useState<Position[]>([]);
  const [sym, setSym] = useState(false);
  // Rôle du bouton multifonction : réglage de ce poste, gardé d'une session à l'autre.
  const [multi, setMulti] = useState<Multi>(() => {
    const v = localStorage.getItem("luma.multi");
    return v && v in MULTI ? (v as Multi) : "tap";
  });
  const targets = target === "all" ? movers : (patch.groups.find((g) => g.id === target)?.members.filter((m) => movers.includes(m)) ?? []);

  useEffect(() => {
    void run(link.positions()).then((p) => p && setPositions(p));
  }, [link, run]);

  // Le pad affiche la position du premier projecteur visé (moteur = vérité, effets compris).
  const first = snap.fixtures.find((f) => f.id === targets[0]);
  const move = (pan: number, tilt: number) => {
    if (targets.length) send({ type: "position_xy", fixtures: targets, pan: Math.min(1, Math.max(0, pan)), tilt: Math.min(1, Math.max(0, tilt)), sym });
  };
  const multiDown = () => {
    if (multi === "tap") send({ type: "tap" });
    else if (multi === "flash") send({ type: "flash", down: true });
    else if (multi === "flash_kill") send({ type: "flash_kill", down: true });
    else send({ type: "page_set", page: (snap.surface.page % 20) + 1 });
  };
  const multiUp = () => {
    if (multi === "flash") send({ type: "flash", down: false });
    else if (multi === "flash_kill") send({ type: "flash_kill", down: false });
  };

  return (
    <section aria-label="Effets et lyres" className="flex flex-col gap-2 rounded-md bg-surface p-3">
      <div className="grid grid-cols-4 gap-1">
        {fx.slots.map((s, i) => (
          <Toggle
            key={i}
            pressed={s.active}
            disabled={!s.name}
            title={s.name ? `E${i + 1} : ${s.name}` : `E${i + 1} : aucun effet (écran Effets)`}
            onPressedChange={() => send({ type: "effect_toggle", slot: i + 1 })}
            className="min-w-0 justify-start overflow-hidden"
          >
            <span className="tabular text-xs text-text-muted">E{i + 1}</span>
            <span className="truncate">{s.name ?? "—"}</span>
          </Toggle>
        ))}
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" variant="secondary" onClick={() => send({ type: "tap" })} title="Tapez au moins deux fois en rythme">
          TAP <span className="tabular">{Math.round(fx.bpm)} BPM</span>
        </Button>
        <label className="inline-flex items-center gap-2 text-xs text-text-muted">
          Vitesse
          <input
            type="range"
            min={0}
            max={100}
            value={fx.speed}
            aria-valuetext={speedLabel(fx.speed)}
            title="Double-clic : vitesse du tempo"
            onChange={(e) => send({ type: "effect_speed", value: Number(e.target.value) })}
            onDoubleClick={() => send({ type: "effect_speed", value: 50 })}
            className="w-24 accent-[var(--luma-accent)]"
          />
          <span className="tabular w-10 text-text">{speedLabel(fx.speed)}</span>
        </label>
        <Toggle pressed={fx.stack} onPressedChange={(on) => send({ type: "effect_stack", on })} title="Sinon, lancer un effet arrête les autres">
          Superposer
        </Toggle>
        <Button size="sm" variant="ghost" icon={<Square size={12} />} disabled={!fx.slots.some((s) => s.active)} onClick={() => send({ type: "effect_stop_all" })}>
          Stop
        </Button>
        <span className="ml-auto inline-flex items-center gap-1">
          <select
            aria-label="Rôle du bouton multifonction"
            value={multi}
            onChange={(e) => {
              setMulti(e.target.value as Multi);
              localStorage.setItem("luma.multi", e.target.value);
            }}
            className="h-7 rounded-sm border border-border-input bg-surface-3 px-1 text-xs text-text"
          >
            {Object.entries(MULTI).map(([v, l]) => (
              <option key={v} value={v}>{l}</option>
            ))}
          </select>
          <Button
            size="sm"
            variant="secondary"
            title={MULTI_HELP[multi]}
            onPointerDown={multiDown}
            onPointerUp={multiUp}
            onPointerLeave={multiUp}
            onKeyDown={(e) => {
              if ((e.key === " " || e.key === "Enter") && !e.repeat) {
                e.preventDefault();
                multiDown();
              }
            }}
            onKeyUp={(e) => (e.key === " " || e.key === "Enter") && multiUp()}
          >
            {MULTI[multi]}
          </Button>
        </span>
      </div>

      {movers.length > 0 && (
        <div className="flex gap-3 border-t border-border pt-2">
          <XyPad pan={first?.pan ?? 0.5} tilt={first?.tilt ?? 0.5} disabled={!targets.length} onMove={move} />
          <div className="flex min-w-0 flex-1 flex-col gap-2">
            <span className="flex items-end gap-2">
              <Select
                label="Lyres pilotées"
                value={target}
                onChange={setTarget}
                options={[{ value: "all", label: `Toutes (${movers.length})` }, ...groups.map((g) => ({ value: g.id, label: `${g.code} · ${g.name}` }))]}
              />
              <Toggle pressed={sym} onPressedChange={setSym} title="La seconde moitié des lyres visées reçoit le pan en miroir">
                SYM
              </Toggle>
            </span>
            <div className="flex max-h-16 flex-wrap gap-1 overflow-auto" role="group" aria-label="Positions mémorisées">
              {positions.length === 0 && <span className="text-xs text-text-muted">Aucune position : placez les lyres puis « Mémoriser ».</span>}
              {positions.map((p) => (
                <span key={p.id} className="inline-flex items-center">
                  <Button size="sm" variant="secondary" onClick={() => send({ type: "position_recall", id: p.id })}>{p.name}</Button>
                  <IconButton
                    size="sm"
                    label={`Supprimer la position ${p.name}`}
                    icon={<X size={12} />}
                    onClick={async () => {
                      const v = await run(link.positionDelete(p.id));
                      if (v) setPositions(v);
                    }}
                  />
                </span>
              ))}
            </div>
            <Button
              size="sm"
              variant="ghost"
              disabled={!targets.length}
              onClick={async () => {
                const name = prompt("Nom de la position", `Position ${positions.length + 1}`);
                if (name === null) return;
                const v = await run(link.positionRecord(name, targets), "Position mémorisée");
                if (v) setPositions(v);
              }}
            >
              Mémoriser la position
            </Button>
          </div>
        </div>
      )}
    </section>
  );
}

/**
 * Pad XY : clic/glisser, ou clavier (flèches = 1 %, Maj+flèches = 10 %, Origine = centre).
 * x = pan (gauche → droite), y = tilt (haut = 1).
 */
function XyPad({ pan, tilt, disabled, onMove }: { pan: number; tilt: number; disabled: boolean; onMove: (pan: number, tilt: number) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const dragging = useRef(false);
  const at = (e: React.PointerEvent) => {
    const r = ref.current!.getBoundingClientRect();
    onMove((e.clientX - r.left) / r.width, 1 - (e.clientY - r.top) / r.height);
  };
  return (
    <div className="flex flex-col items-center gap-1">
      <div
        ref={ref}
        role="slider"
        tabIndex={disabled ? -1 : 0}
        aria-label="Position des lyres (pan et tilt)"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(pan * 100)}
        aria-valuetext={`pan ${Math.round(pan * 100)} %, tilt ${Math.round(tilt * 100)} %`}
        aria-disabled={disabled}
        onPointerDown={(e) => {
          if (disabled) return;
          dragging.current = true;
          e.currentTarget.setPointerCapture(e.pointerId);
          at(e);
        }}
        onPointerMove={(e) => dragging.current && at(e)}
        onPointerUp={() => (dragging.current = false)}
        onKeyDown={(e) => {
          const s = e.shiftKey ? 0.1 : 0.01;
          const k: Record<string, [number, number]> = { ArrowLeft: [-s, 0], ArrowRight: [s, 0], ArrowUp: [0, s], ArrowDown: [0, -s] };
          if (e.key === "Home") onMove(0.5, 0.5);
          else if (k[e.key]) onMove(pan + k[e.key][0], tilt + k[e.key][1]);
          else return;
          e.preventDefault();
        }}
        className="relative size-28 cursor-crosshair touch-none rounded-sm border border-border-input bg-surface-3 outline-none focus-visible:ring-2 focus-visible:ring-[var(--luma-accent)] aria-disabled:opacity-50"
      >
        <span aria-hidden className="absolute top-1/2 left-0 h-px w-full bg-border" />
        <span aria-hidden className="absolute top-0 left-1/2 h-full w-px bg-border" />
        <span aria-hidden className="absolute size-3 -translate-x-1/2 translate-y-1/2 rounded-full bg-accent" style={{ left: `${pan * 100}%`, bottom: `${tilt * 100}%` }} />
      </div>
      <Button size="sm" variant="ghost" icon={<Crosshair size={12} />} disabled={disabled} onClick={() => onMove(0.5, 0.5)}>
        Centre
      </Button>
    </div>
  );
}
