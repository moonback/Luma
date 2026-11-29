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

/**
 * Plan de scène 2D (canvas). Chaque projecteur = disque de sa couleur × intensité, en direct.
 * Positions normalisées 0..1 (x : jardin → cour, y : lointain → face).
 * En mode édition, glisser un projecteur le déplace ; la position est validée au relâchement.
 */
export function Plan2D({
  fixtures,
  views,
  editable = false,
  selected = null,
  onSelect,
  onMove,
}: {
  fixtures: Fixture[];
  views: FixtureView[];
  editable?: boolean;
  selected?: string | null;
  onSelect?: (id: string | null) => void;
  onMove?: (id: string, x: number, y: number) => void;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const drag = useRef<{ id: string; x: number; y: number } | null>(null);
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
      const byId = new Map(views.map((v) => [v.id, v]));
      const r = Math.max(9, Math.min(16, w / 40));
      for (const f of fixtures) {
        const d = drag.current?.id === f.id ? drag.current : null;
        const x = (d ? d.x : f.pos2d_x) * w;
        const y = (d ? d.y : f.pos2d_y) * h;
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
        ctx.strokeStyle = f.id === selected ? T.sel : T.edge;
        ctx.lineWidth = f.id === selected ? 2.5 : 1.5;
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = T.muted;
        ctx.font = `500 12px ${T.font}`;
        ctx.fillText(fit(ctx, f.name, Math.min(96, w / 6)), x, y + r + 14);
      }
      raf = requestAnimationFrame(draw);
    };
    raf = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(raf);
  }, []);

  const pick = (e: React.PointerEvent) => {
    const rect = canvas.current!.getBoundingClientRect();
    const px = e.clientX - rect.left, py = e.clientY - rect.top;
    const r = Math.max(9, Math.min(16, rect.width / 40)) + 4;
    const hit = [...fixtures].reverse().find((f) => Math.hypot(f.pos2d_x * rect.width - px, f.pos2d_y * rect.height - py) <= r);
    return { hit, x: px / rect.width, y: py / rect.height };
  };

  const lit = views.filter((v) => v.intensity > 0).length;
  return (
    <canvas
      ref={canvas}
      role="img"
      aria-label={`Plan de scène : ${fixtures.length} projecteurs, ${lit} allumés`}
      className={`h-full w-full rounded-md ${editable ? "cursor-grab" : ""}`}
      onPointerDown={(e) => {
        const { hit } = pick(e);
        onSelect?.(hit?.id ?? null);
        if (editable && hit) {
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { id: hit.id, x: hit.pos2d_x, y: hit.pos2d_y };
        }
      }}
      onPointerMove={(e) => {
        if (!drag.current) return;
        const { x, y } = pick(e);
        drag.current = { ...drag.current, x: Math.min(0.98, Math.max(0.02, x)), y: Math.min(0.96, Math.max(0.06, y)) };
      }}
      onPointerUp={() => {
        const d = drag.current;
        drag.current = null;
        if (d) onMove?.(d.id, d.x, d.y);
      }}
    />
  );
}
