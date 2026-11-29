import { useEffect, useRef } from "react";
import type { Fixture, FixtureView } from "../engine/types";
import { dim } from "../lib/color";

/** Tronque un libellé à `max` px avec « … » (noms longs sur un plan chargé). */
function fit(ctx: CanvasRenderingContext2D, text: string, max: number): string {
  if (ctx.measureText(text).width <= max) return text;
  let t = text;
  while (t.length > 1 && ctx.measureText(`${t}…`).width > max) t = t.slice(0, -1);
  return `${t}…`;
}

export type Move = [id: string, x: number, y: number];
const clampX = (x: number) => Math.min(0.98, Math.max(0.02, x));
const clampY = (y: number) => Math.min(0.96, Math.max(0.06, y));

/**
 * Plan de scène 2D (canvas). Chaque projecteur = disque de sa couleur × intensité, en direct.
 * Positions normalisées 0..1 (x : jardin → cour, y : lointain → face).
 * En mode édition : clic = sélection, Ctrl/Maj+clic = ajouter/retirer, glisser sur le vide = rectangle,
 * glisser un projecteur sélectionné = déplacer la sélection ; au clavier : Ctrl+A, flèches (Maj = ×5), Échap.
 * Les déplacements sont validés au relâchement, en une seule modification annulable.
 */
export function Plan2D({
  fixtures,
  views,
  editable = false,
  selected = [],
  onSelect,
  onMove,
}: {
  fixtures: Fixture[];
  views: FixtureView[];
  editable?: boolean;
  selected?: string[];
  onSelect?: (ids: string[]) => void;
  onMove?: (moves: Move[]) => void;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const drag = useRef<{ ids: string[]; x0: number; y0: number; dx: number; dy: number } | null>(null);
  const rect = useRef<{ x0: number; y0: number; x1: number; y1: number; add: boolean } | null>(null);
  const data = useRef({ fixtures, views, selected });
  data.current = { fixtures, views, selected };

  // Boucle de dessin : lit les dernières données à chaque image (pas de re-render React).
  useEffect(() => {
    const c = canvas.current!;
    const ctx = c.getContext("2d")!;
    const css = getComputedStyle(document.documentElement);
    const tok = (n: string) => css.getPropertyValue(`--luma-${n}`).trim();
    const T = {
      bg: tok("surface"), grid: tok("border"), edge: tok("border-input"),
      muted: tok("text-muted"), sel: tok("selection"), font: tok("font-sans"),
    };
    let raf = 0;
    const draw = () => {
      const dpr = window.devicePixelRatio || 1;
      const w = c.clientWidth, h = c.clientHeight;
      if (c.width !== Math.round(w * dpr) || c.height !== Math.round(h * dpr)) {
        c.width = Math.round(w * dpr);
        c.height = Math.round(h * dpr);
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.fillStyle = T.bg;
      ctx.fillRect(0, 0, w, h);
      ctx.strokeStyle = T.grid;
      ctx.lineWidth = 1;
      for (let i = 1; i < 10; i++) {
        ctx.beginPath();
        ctx.moveTo((w * i) / 10, 0);
        ctx.lineTo((w * i) / 10, h);
        ctx.moveTo(0, (h * i) / 10);
        ctx.lineTo(w, (h * i) / 10);
        ctx.stroke();
      }
      ctx.fillStyle = T.muted;
      ctx.font = `600 11px ${T.font}`;
      ctx.textAlign = "center";
      ctx.fillText("LOINTAIN", w / 2, 14);
      ctx.fillText("FACE · PUBLIC", w / 2, h - 6);

      const { fixtures, views, selected } = data.current;
      const sel = new Set(selected);
      const d = drag.current;
      const byId = new Map(views.map((v) => [v.id, v]));
      const r = Math.max(9, Math.min(16, w / 40));
      for (const f of fixtures) {
        const moving = d?.ids.includes(f.id);
        const x = (moving ? clampX(f.pos2d_x + d!.dx) : f.pos2d_x) * w;
        const y = (moving ? clampY(f.pos2d_y + d!.dy) : f.pos2d_y) * h;
        const v = byId.get(f.id);
        const lvl = v?.intensity ?? 0;
        const fill = v ? dim(v.color, lvl) : "#000000";
        if (lvl > 0.02) {
          const g = ctx.createRadialGradient(x, y, r * 0.5, x, y, r * 3);
          g.addColorStop(0, `${fill}99`);
          g.addColorStop(1, `${fill}00`);
          ctx.fillStyle = g;
          ctx.beginPath();
          ctx.arc(x, y, r * 3, 0, Math.PI * 2);
          ctx.fill();
        }
        ctx.fillStyle = fill;
        ctx.strokeStyle = sel.has(f.id) ? T.sel : T.edge;
        ctx.lineWidth = sel.has(f.id) ? 2.5 : 1.5;
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = T.muted;
        ctx.font = `500 12px ${T.font}`;
        ctx.fillText(fit(ctx, f.name, Math.min(96, w / 6)), x, y + r + 14);
      }
      const q = rect.current;
      if (q) {
        ctx.strokeStyle = T.sel;
        ctx.lineWidth = 1;
        ctx.setLineDash([4, 3]);
        ctx.strokeRect(Math.min(q.x0, q.x1) * w, Math.min(q.y0, q.y1) * h, Math.abs(q.x1 - q.x0) * w, Math.abs(q.y1 - q.y0) * h);
        ctx.setLineDash([]);
      }
      raf = requestAnimationFrame(draw);
    };
    raf = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(raf);
  }, []);

  const pick = (e: React.PointerEvent) => {
    const box = canvas.current!.getBoundingClientRect();
    const px = e.clientX - box.left, py = e.clientY - box.top;
    const r = Math.max(9, Math.min(16, box.width / 40)) + 4;
    const hit = [...fixtures].reverse().find((f) => Math.hypot(f.pos2d_x * box.width - px, f.pos2d_y * box.height - py) <= r);
    return { hit, x: px / box.width, y: py / box.height };
  };

  const nudge = (dx: number, dy: number) => {
    if (!selected.length) return;
    onMove?.(fixtures.filter((f) => selected.includes(f.id)).map((f) => [f.id, clampX(f.pos2d_x + dx), clampY(f.pos2d_y + dy)]));
  };

  const lit = views.filter((v) => v.intensity > 0).length;
  return (
    <canvas
      ref={canvas}
      role="img"
      tabIndex={editable ? 0 : undefined}
      aria-label={`Plan de scène : ${fixtures.length} projecteurs, ${lit} allumés${editable ? `, ${selected.length} sélectionnés. Ctrl+A : tout sélectionner, flèches : déplacer, Échap : désélectionner` : ""}`}
      className={`h-full w-full rounded-md outline-none focus-visible:ring-2 focus-visible:ring-[var(--luma-accent)] ${editable ? "cursor-grab" : ""}`}
      onKeyDown={(e) => {
        if (!editable) return;
        const s = e.shiftKey ? 0.05 : 0.01;
        const k: Record<string, [number, number]> = { ArrowLeft: [-s, 0], ArrowRight: [s, 0], ArrowUp: [0, -s], ArrowDown: [0, s] };
        if (e.ctrlKey && e.key.toLowerCase() === "a") onSelect?.(fixtures.map((f) => f.id));
        else if (e.key === "Escape") onSelect?.([]);
        else if (k[e.key]) nudge(...k[e.key]);
        else return;
        e.preventDefault();
      }}
      onPointerDown={(e) => {
        const { hit, x, y } = pick(e);
        const add = e.ctrlKey || e.shiftKey || e.metaKey;
        if (!editable) {
          onSelect?.(hit ? [hit.id] : []);
          return;
        }
        e.currentTarget.setPointerCapture(e.pointerId);
        if (!hit) {
          if (!add) onSelect?.([]);
          rect.current = { x0: x, y0: y, x1: x, y1: y, add };
          return;
        }
        if (add) {
          onSelect?.(selected.includes(hit.id) ? selected.filter((i) => i !== hit.id) : [...selected, hit.id]);
          return;
        }
        const ids = selected.includes(hit.id) ? selected : [hit.id];
        if (!selected.includes(hit.id)) onSelect?.(ids);
        drag.current = { ids, x0: x, y0: y, dx: 0, dy: 0 };
      }}
      onPointerMove={(e) => {
        const { x, y } = pick(e);
        if (drag.current) drag.current = { ...drag.current, dx: x - drag.current.x0, dy: y - drag.current.y0 };
        else if (rect.current) rect.current = { ...rect.current, x1: x, y1: y };
      }}
      onPointerUp={() => {
        const d = drag.current;
        const q = rect.current;
        drag.current = null;
        rect.current = null;
        if (d && (Math.abs(d.dx) > 0.002 || Math.abs(d.dy) > 0.002)) {
          onMove?.(fixtures.filter((f) => d.ids.includes(f.id)).map((f) => [f.id, clampX(f.pos2d_x + d.dx), clampY(f.pos2d_y + d.dy)]));
        }
        if (q && (Math.abs(q.x1 - q.x0) > 0.01 || Math.abs(q.y1 - q.y0) > 0.01)) {
          const [xa, xb, ya, yb] = [Math.min(q.x0, q.x1), Math.max(q.x0, q.x1), Math.min(q.y0, q.y1), Math.max(q.y0, q.y1)];
          const inside = fixtures.filter((f) => f.pos2d_x >= xa && f.pos2d_x <= xb && f.pos2d_y >= ya && f.pos2d_y <= yb).map((f) => f.id);
          onSelect?.(q.add ? [...new Set([...selected, ...inside])] : inside);
        }
      }}
    />
  );
}
