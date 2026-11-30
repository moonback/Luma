import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent as RKeyboardEvent, type PointerEvent as RPointerEvent, type WheelEvent as RWheelEvent } from "react";
import { Brush, CircleDot, Copy, Download, Lock, LockOpen, MousePointer2, Pause, Play, Redo2, RotateCcw, Scissors, Sparkles, Square, Trash2, Undo2, Upload, ZoomIn, ZoomOut } from "lucide-react";
import { Button, IconButton, Toggle } from "../components/Button";
import { NumberField, Select } from "../components/Controls";
import { FormDialog, useToast } from "../components/Overlays";
import type { EngineLink } from "../engine/link";
import type { AnalysisView, Block, BlockKind, Hex, Interp, Patch, PlaylistEntry, SeqTrack, Sequence, Snapshot, TimelineData, TrackTarget, TransportView } from "../engine/types";

type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

const RULER = 22;
const WAVE = 56;
const ROW = 34;
const EDGE = 6; // px : zone d'étirement au bord d'un bloc
const UNDO_DEPTH = 100;
const PALETTE: Hex[] = ["#ffffff", "#ff0000", "#ff6000", "#ffc800", "#00ff00", "#0040ff", "#a000ff", "#ff008c"];
const STATE_LABEL = { calm: "Calme", beat: "Beat", rise: "Montée", drop: "Drop", peak: "Pic" } as const;
const STATE_TINT = { calm: "#3b4a63", beat: "#3f6b55", rise: "#7a6a2c", drop: "#8a3044", peak: "#8b4bb8" } as const;
const KIND_LABEL: Record<BlockKind["kind"], string> = { color: "Couleur", bicolor: "Bicouleur", memory: "Mémoire", position: "Position", effect: "Effet", black: "Noir", recorded: "Enregistré" };

let counter = 0;
const uid = (p: string) => `${p}-${Date.now().toString(16)}-${(++counter).toString(16)}`;
const clock = (ms: number, precise = false) => {
  const s = Math.floor(Math.max(0, ms) / 1000);
  const base = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
  return precise ? `${base}.${String(Math.floor(Math.max(0, ms) % 1000)).padStart(3, "0")}` : base;
};
const targetOf = (t: SeqTrack): TrackTarget => (t.kind === "group" ? { kind: "group", group_id: t.group_id } : t.kind === "fixture" ? { kind: "fixture", fixture_id: t.fixture_id } : { kind: "effect" });
const keyOf = (t: TrackTarget) => (t.kind === "group" ? `g:${t.group_id}` : t.kind === "fixture" ? `f:${t.fixture_id}` : "fx");

/** Coupe un bloc à l'instant `at` : deux blocs, fondus et points d'enregistrement recalés. */
function split(b: Block, at: number): [Block, Block] | null {
  if (at <= b.start_ms || at >= b.start_ms + b.duration_ms) return null;
  const leftDur = at - b.start_ms;
  const left: Block = { ...structuredClone(b), duration_ms: leftDur, fade_out_ms: 0, fade_in_ms: Math.min(b.fade_in_ms, leftDur) };
  const right: Block = { ...structuredClone(b), id: uid("blk"), start_ms: at, duration_ms: b.duration_ms - leftDur, fade_in_ms: 0, fade_out_ms: Math.min(b.fade_out_ms, b.duration_ms - leftDur) };
  if (b.kind === "recorded" && left.kind === "recorded" && right.kind === "recorded") {
    const k = b.keyframes;
    const a = [...k].reverse().find((p) => p[0] <= leftDur);
    const c = k.find((p) => p[0] >= leftDur);
    const lvl = a && c && c[0] > a[0] ? Math.round(a[1] + ((c[1] - a[1]) * (leftDur - a[0])) / (c[0] - a[0])) : (a ?? c ?? [0, 0])[1];
    left.keyframes = [...k.filter((p) => p[0] < leftDur), [leftDur, lvl]];
    right.keyframes = [[0, lvl], ...k.filter((p) => p[0] > leftDur).map(([t, l]) => [t - leftDur, l] as [number, number])];
  }
  return [left, right];
}

/** Garde les fondus dans la durée du bloc (règle du moteur : fondu d'entrée + sortie ≤ durée). */
function fit(b: Block): Block {
  const fin = Math.min(b.fade_in_ms, b.duration_ms);
  const fout = Math.min(b.fade_out_ms, b.duration_ms - fin);
  if (b.kind === "recorded") {
    const keys = b.keyframes.filter((p) => p[0] <= b.duration_ms);
    b = { ...b, keyframes: keys.length ? keys : [[0, 100]] };
  }
  return { ...b, fade_in_ms: fin, fade_out_ms: fout };
}

type Drag =
  | { mode: "move" | "left" | "right"; x0: number; before: Sequence; ids: string[] }
  | { mode: "paint"; trackKey: string; until: number; before: Sequence }
  | { mode: "seek" };

/** Éditeur de timeline (S32) : pistes par groupe, projecteur et effets ; forme d'onde et temps ; REC Lumière. */
export function TimelineView({
  link,
  run,
  snap,
  patch,
  itemId,
  setItemId,
}: {
  link: EngineLink;
  run: Run;
  snap: Snapshot;
  patch: Patch;
  itemId: string | null;
  setItemId: (id: string | null) => void;
}) {
  const toast = useToast();
  const [playlist, setPlaylist] = useState<PlaylistEntry[] | null>(null);
  useEffect(() => {
    void run(link.playlist()).then((l) => setPlaylist(l ?? []));
  }, [link, run]);
  const audio = useMemo(() => (playlist ?? []).filter((p) => p.kind === "audio"), [playlist]);
  const [data, setData] = useState<TimelineData | null>(null);
  const [seq, setSeq] = useState<Sequence | null>(null);
  const [undo, setUndo] = useState<Sequence[]>([]);
  const [redo, setRedo] = useState<Sequence[]>([]);
  const [analysis, setAnalysis] = useState<AnalysisView | null>(null);
  const [t, setT] = useState<TransportView | null>(null);
  const [sel, setSel] = useState<string[]>([]);
  const [activeRow, setActiveRow] = useState(0);
  const [cursor, setCursor] = useState(0);
  const [pxPerMs, setPxPerMs] = useState(0.05);
  const [viewStart, setViewStart] = useState(0);
  const [tool, setTool] = useState<"select" | "paint">("select");
  const [brush, setBrush] = useState<BlockKind>({ kind: "color", color: "#ff0000" });
  const [snapBeats, setSnapBeats] = useState(true);
  const [clip, setClip] = useState<{ key: string; block: Block }[]>([]);
  const [armed, setArmed] = useState<string[]>([]);
  const [recFx, setRecFx] = useState(false);
  const [overwrite, setOverwrite] = useState(true);
  const [genOpen, setGenOpen] = useState(false);
  const canvas = useRef<HTMLCanvasElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(800);
  const drag = useRef<Drag | null>(null);

  // Média par défaut : le premier audio de la playlist.
  useEffect(() => {
    if ((!itemId || !audio.some((a) => a.id === itemId)) && audio[0]) setItemId(audio[0].id);
  }, [itemId, audio, setItemId]);

  const load = useCallback(async () => {
    if (!itemId) return;
    const d = await run(link.timeline(itemId));
    if (!d) return;
    setData(d);
    setSeq(d.sequence ?? { id: uid("seq"), item_id: itemId, default_block_ms: 2000, tracks: [] });
    setUndo([]);
    setRedo([]);
    setSel([]);
    setAnalysis(null);
  }, [itemId, link, run]);
  useEffect(() => void load(), [load]);

  // Analyse du morceau (forme d'onde, temps, sections) : relue tant qu'elle est en cours.
  useEffect(() => {
    if (!itemId || !data || data.missing) return;
    let alive = true;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const a = await link.analysis(itemId);
        if (!alive) return;
        setAnalysis(a);
        if (a.status === "pending") timer = setTimeout(poll, 500);
      } catch (e) {
        if (alive) setAnalysis({ status: "error", error: String((e as Error)?.message ?? e), duration_ms: 0, bpm: null, beats_ms: [], sections: [], peaks: [] });
      }
    };
    void poll();
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [itemId, link, data]);

  useEffect(() => {
    let alive = true;
    const poll = () => void link.transport().then((v) => alive && setT(v), () => {});
    poll();
    const id = setInterval(poll, 250);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, [link]);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setWidth(Math.max(200, el.clientWidth)));
    ro.observe(el);
    return () => ro.disconnect();
  }, [data]);

  const duration = analysis?.duration_ms || data?.item.duration_ms || 60_000;
  // Vue d'ensemble au premier affichage d'un morceau.
  const fitted = useRef<string | null>(null);
  useEffect(() => {
    const key = `${itemId}:${duration}:${width > 200}`;
    if (itemId && fitted.current !== key) {
      fitted.current = key;
      setPxPerMs(width / duration);
      setViewStart(0);
    }
  }, [itemId, duration, width]);

  const isCurrent = !!itemId && t?.item_id === itemId;
  const playhead = isCurrent && snap.media_ms !== null ? snap.media_ms : cursor;
  const recording = !!snap.rec;

  const groups = useMemo(() => [...patch.groups].filter((g) => g.members.length).sort((a, b) => a.sort_order - b.sort_order), [patch.groups]);
  const rows = useMemo(() => {
    const r: { key: string; label: string; target: TrackTarget }[] = groups.map((g) => ({ key: `g:${g.id}`, label: `${g.code} · ${g.name}`, target: { kind: "group", group_id: g.id } }));
    for (const tr of seq?.tracks ?? []) {
      const key = keyOf(targetOf(tr));
      if (r.some((x) => x.key === key) || tr.kind === "effect") continue;
      const label = tr.kind === "fixture" ? (patch.fixtures.find((f) => f.id === tr.fixture_id)?.name ?? "Projecteur") : (patch.groups.find((g) => g.id === tr.group_id)?.name ?? "Groupe");
      r.push({ key, label, target: targetOf(tr) });
    }
    r.push({ key: "fx", label: "Effets", target: { kind: "effect" } });
    return r;
  }, [groups, seq?.tracks, patch.fixtures, patch.groups]);
  const trackOf = useCallback((key: string) => seq?.tracks.find((tr) => keyOf(targetOf(tr)) === key), [seq]);
  const allBlocks = useMemo(() => (seq?.tracks ?? []).flatMap((tr) => tr.blocks.map((b) => ({ b, key: keyOf(targetOf(tr)) }))), [seq]);
  const selected = allBlocks.filter((x) => sel.includes(x.b.id));
  const one = selected.length === 1 ? selected[0] : null;

  // ---------- Édition : chaque modification est enregistrée et annulable ----------
  // Enregistrement différé (~300 ms après la dernière édition) : un glissé de couleur ou une flèche maintenue
  // ne fait qu'une écriture. Purgé avant lecture, REC, export, import, au changement de morceau et en quittant.
  const pending = useRef<{ itemId: string; next: Sequence; prev: Sequence } | null>(null);
  const saveTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const flush = useCallback(async () => {
    clearTimeout(saveTimer.current);
    const p = pending.current;
    pending.current = null;
    if (!p) return;
    const ok = await run(link.sequenceSave(p.itemId, p.next.tracks.some((tr) => tr.blocks.length) ? p.next : null));
    if (ok === undefined) setSeq(p.prev); // refusé (règle non respectée) : retour au dernier état enregistré
  }, [link, run]);
  useEffect(() => () => void flush(), [itemId, flush]);
  const save = (next: Sequence, prev: Sequence) => {
    if (!itemId) return;
    pending.current = { itemId, next, prev: pending.current?.prev ?? prev };
    clearTimeout(saveTimer.current);
    saveTimer.current = setTimeout(() => void flush(), 300);
  };
  // Les éditions rapides d'un même champ (glissé de couleur, flèche maintenue) forment un seul Ctrl+Z.
  const lastEdit = useRef<{ key: string; at: number } | null>(null);
  const commit = (next: Sequence, before: Sequence | null = seq, key?: string) => {
    if (!before) return;
    const now = performance.now();
    const merge = key !== undefined && lastEdit.current?.key === key && now - lastEdit.current.at < 600;
    lastEdit.current = key === undefined ? null : { key, at: now };
    if (!merge) setUndo((u) => [...u.slice(-(UNDO_DEPTH - 1)), before]);
    setRedo([]);
    setSeq(next);
    save(next, before);
  };
  const mutate = (fn: (s: Sequence) => void, key?: string) => {
    if (!seq) return;
    const next = structuredClone(seq);
    fn(next);
    next.tracks.forEach((tr) => tr.blocks.sort((a, b) => a.start_ms - b.start_ms));
    commit(next, seq, key);
  };
  const undoOnce = () => {
    if (!undo.length || !seq) return;
    const prev = undo[undo.length - 1];
    setUndo(undo.slice(0, -1));
    setRedo([...redo, seq]);
    setSeq(prev);
    save(prev, seq);
  };
  const redoOnce = () => {
    if (!redo.length || !seq) return;
    const next = redo[redo.length - 1];
    setRedo(redo.slice(0, -1));
    setUndo([...undo, seq]);
    setSeq(next);
    save(next, seq);
  };
  const ensureTrack = (s: Sequence, target: TrackTarget): SeqTrack => {
    let tr = s.tracks.find((x) => keyOf(targetOf(x)) === keyOf(target));
    if (!tr) {
      tr = { ...target, id: uid("trk"), blocks: [] } as SeqTrack;
      // Ordre = priorité : groupes, puis projecteurs, puis effets.
      const rank = (x: TrackTarget) => (x.kind === "group" ? 0 : x.kind === "fixture" ? 1 : 2);
      const i = s.tracks.findIndex((x) => rank(targetOf(x)) > rank(target));
      s.tracks.splice(i < 0 ? s.tracks.length : i, 0, tr);
    }
    return tr;
  };

  const snapMs = (ms: number) => {
    ms = Math.max(0, Math.round(ms));
    if (!snapBeats || !analysis?.beats_ms.length) return ms;
    let best = ms;
    let d = 8 / pxPerMs;
    for (const b of analysis.beats_ms) {
      if (Math.abs(b - ms) < d) {
        d = Math.abs(b - ms);
        best = b;
      }
    }
    return best;
  };

  const newBlock = (start: number, kind: BlockKind): Block => ({
    ...structuredClone(kind),
    id: uid("blk"),
    start_ms: start,
    duration_ms: Math.max(1, seq?.default_block_ms ?? 2000),
    intensity: 100,
    fade_in_ms: 0,
    fade_out_ms: 0,
    interpolation: "linear",
    locked: false,
  });
  const brushFits = (target: TrackTarget) => (brush.kind === "effect") === (target.kind === "effect");
  const addAt = (rowIndex: number, start: number) => {
    const row = rows[rowIndex];
    if (!row) return;
    if (!brushFits(row.target)) {
      toast("error", brush.kind === "effect" ? "Un effet se pose sur la piste Effets." : "Sur la piste Effets, choisissez un effet dans la bibliothèque.");
      return;
    }
    const b = newBlock(start, brush);
    mutate((s) => void ensureTrack(s, row.target).blocks.push(b));
    setSel([b.id]);
  };

  // ---------- Souris ----------
  const at = (e: { clientX: number; clientY: number }) => {
    const r = canvas.current!.getBoundingClientRect();
    const x = e.clientX - r.left;
    const y = e.clientY - r.top;
    return { x, y, ms: viewStart + x / pxPerMs, row: y < RULER + WAVE ? -1 : Math.floor((y - RULER - WAVE) / ROW) };
  };
  const hit = (x: number, row: number) => {
    const tr = rows[row] ? trackOf(rows[row].key) : undefined;
    if (!tr) return null;
    const ms = viewStart + x / pxPerMs;
    const slack = EDGE / pxPerMs;
    // Un bloc sous le pointeur passe avant un voisin proche ; entre plusieurs, le dernier commencé (comme le moteur).
    const inside = tr.blocks.filter((b) => ms >= b.start_ms && ms < b.start_ms + b.duration_ms);
    const near = inside.length ? inside : tr.blocks.filter((b) => ms >= b.start_ms - slack && ms <= b.start_ms + b.duration_ms + slack);
    const b = near.sort((a, c) => a.start_ms - c.start_ms).pop();
    if (!b) return null;
    const x0 = (b.start_ms - viewStart) * pxPerMs;
    const x1 = (b.start_ms + b.duration_ms - viewStart) * pxPerMs;
    const mode: "left" | "right" | "move" = Math.abs(x - x0) <= EDGE && x1 - x0 > 3 * EDGE ? "left" : Math.abs(x - x1) <= EDGE ? "right" : "move";
    return { b, mode };
  };
  const seek = (ms: number) => {
    const v = Math.max(0, Math.min(duration, ms));
    setCursor(v);
    if (isCurrent) void link.transportSeek(Math.round(v)).then(setT, () => {});
  };

  const onDown = (e: RPointerEvent<HTMLCanvasElement>) => {
    if (!seq) return;
    canvas.current?.focus();
    const p = at(e);
    if (p.row < 0 || p.row >= rows.length) {
      drag.current = { mode: "seek" };
      seek(p.ms);
      canvas.current?.setPointerCapture(e.pointerId);
      return;
    }
    setActiveRow(p.row);
    const h = tool === "select" ? hit(p.x, p.row) : null;
    if (h) {
      const ids = e.shiftKey || e.ctrlKey ? (sel.includes(h.b.id) ? sel.filter((i) => i !== h.b.id) : [...sel, h.b.id]) : sel.includes(h.b.id) ? sel : [h.b.id];
      setSel(ids);
      setCursor(Math.max(0, p.ms));
      if (!h.b.locked) {
        drag.current = { mode: h.mode, x0: p.x, before: seq, ids: h.mode === "move" ? ids : [h.b.id] };
        canvas.current?.setPointerCapture(e.pointerId);
      }
      return;
    }
    if (tool === "paint") {
      const start = snapMs(p.ms);
      if (!brushFits(rows[p.row].target)) return addAt(p.row, start);
      const b = newBlock(start, brush);
      const next = structuredClone(seq);
      ensureTrack(next, rows[p.row].target).blocks.push(b);
      drag.current = { mode: "paint", trackKey: rows[p.row].key, until: b.start_ms + b.duration_ms, before: seq };
      setSeq(next);
      setSel([b.id]);
      canvas.current?.setPointerCapture(e.pointerId);
      return;
    }
    setSel([]);
    setCursor(Math.max(0, p.ms));
  };

  const onMove = (e: RPointerEvent<HTMLCanvasElement>) => {
    const d = drag.current;
    const p = at(e);
    if (!d) {
      const h = p.row >= 0 && tool === "select" ? hit(p.x, p.row) : null;
      canvas.current!.style.cursor = h && !h.b.locked ? (h.mode === "move" ? "grab" : "ew-resize") : tool === "paint" ? "copy" : "default";
      return;
    }
    if (d.mode === "seek") return seek(p.ms);
    if (!seq) return;
    if (d.mode === "paint") {
      // Mode peinture : de nouveaux blocs suivent le curseur tant qu'on glisse.
      if (p.ms < d.until) return;
      const b = newBlock(d.until, brush);
      const next = structuredClone(seq);
      ensureTrack(next, rows.find((r) => r.key === d.trackKey)!.target).blocks.push(b);
      d.until += b.duration_ms;
      setSeq(next);
      return;
    }
    const dms = (p.x - d.x0) / pxPerMs;
    const next = structuredClone(d.before);
    for (const tr of next.tracks) {
      tr.blocks = tr.blocks.map((b) => {
        if (!d.ids.includes(b.id)) return b;
        const end = b.start_ms + b.duration_ms;
        if (d.mode === "move") return { ...b, start_ms: snapMs(b.start_ms + dms) };
        if (d.mode === "right") return fit({ ...b, duration_ms: Math.max(10, snapMs(end + dms) - b.start_ms) });
        const start = Math.min(end - 10, snapMs(b.start_ms + dms));
        return fit({ ...b, start_ms: start, duration_ms: end - start });
      });
    }
    setSeq(next);
  };

  const onUp = () => {
    const d = drag.current;
    drag.current = null;
    if (!d || d.mode === "seek" || !seq) return;
    if (JSON.stringify(d.before) !== JSON.stringify(seq)) {
      const next = structuredClone(seq);
      next.tracks.forEach((tr) => tr.blocks.sort((a, b) => a.start_ms - b.start_ms));
      commit(next, d.before);
    }
  };

  const minZoom = width / Math.max(duration, 1) / 2;
  const onWheel = (e: RWheelEvent<HTMLCanvasElement>) => {
    const p = at(e);
    if (e.ctrlKey) {
      // Zoom autour du curseur, de la vue d'ensemble à 2 px par milliseconde.
      const next = Math.min(2, Math.max(minZoom, pxPerMs * (e.deltaY < 0 ? 1.25 : 0.8)));
      setViewStart(Math.max(0, p.ms - p.x / next));
      setPxPerMs(next);
    } else {
      const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
      setViewStart((v) => Math.max(0, Math.min(duration, v + delta / pxPerMs)));
    }
  };
  const zoom = (k: number) => {
    const next = Math.min(2, Math.max(minZoom, pxPerMs * k));
    setPxPerMs(next);
    setViewStart(Math.max(0, playhead - width / 2 / next));
  };

  // ---------- Opérations (barre d'outils et clavier) ----------
  const unlocked = selected.filter((x) => !x.b.locked).map((x) => x.b.id);
  const del = () => {
    if (!unlocked.length) return;
    mutate((s) => s.tracks.forEach((tr) => (tr.blocks = tr.blocks.filter((b) => !unlocked.includes(b.id)))));
    setSel(sel.filter((i) => !unlocked.includes(i)));
  };
  const cut = () => {
    if (!unlocked.length) return;
    mutate((s) => s.tracks.forEach((tr) => (tr.blocks = tr.blocks.flatMap((b) => (unlocked.includes(b.id) ? (split(b, Math.round(playhead)) ?? [b]) : [b])))));
  };
  const toggleLock = () => {
    if (!selected.length) return;
    const lock = selected.some((x) => !x.b.locked);
    mutate((s) => s.tracks.forEach((tr) => tr.blocks.forEach((b) => sel.includes(b.id) && (b.locked = lock))));
  };
  const copy = () => {
    setClip(selected.map((x) => ({ key: x.key, block: structuredClone(x.b) })));
    if (selected.length) toast("info", `${selected.length} bloc${selected.length > 1 ? "s" : ""} copié${selected.length > 1 ? "s" : ""} : Ctrl+V les colle au curseur`);
  };
  const paste = () => {
    if (!clip.length) return;
    const first = Math.min(...clip.map((c) => c.block.start_ms));
    const ids: string[] = [];
    mutate((s) => {
      for (const c of clip) {
        const row = rows.find((r) => r.key === c.key);
        if (!row) continue;
        const b = { ...structuredClone(c.block), id: uid("blk"), locked: false, start_ms: Math.round(playhead) + c.block.start_ms - first };
        ids.push(b.id);
        ensureTrack(s, row.target).blocks.push(b);
      }
    });
    setSel(ids);
  };
  const shift = (dms: number, stretch: boolean) => {
    if (!unlocked.length) return;
    mutate((s) =>
      s.tracks.forEach((tr) => {
        tr.blocks = tr.blocks.map((b) => (!unlocked.includes(b.id) ? b : stretch ? fit({ ...b, duration_ms: Math.max(10, b.duration_ms + dms) }) : { ...b, start_ms: Math.max(0, b.start_ms + dms) }));
      }),
      `shift:${unlocked.join()}:${stretch}`,
    );
  };
  const reveal = (ms: number) => {
    if (ms < viewStart || ms > viewStart + width / pxPerMs) setViewStart(Math.max(0, ms - width / 4 / pxPerMs));
  };
  const step = (dir: 1 | -1) => {
    // Bloc précédent / suivant sur la piste active.
    const tr = trackOf(rows[activeRow]?.key ?? "");
    if (!tr?.blocks.length) return;
    const cur = tr.blocks.findIndex((b) => sel.includes(b.id));
    const i = cur < 0 ? (dir > 0 ? 0 : tr.blocks.length - 1) : Math.max(0, Math.min(tr.blocks.length - 1, cur + dir));
    setSel([tr.blocks[i].id]);
    setCursor(tr.blocks[i].start_ms);
    reveal(tr.blocks[i].start_ms);
  };
  const playPause = async () => {
    if (!itemId) return;
    await flush(); // la lecture joue ce qui est à l'écran
    if (isCurrent) {
      const v = await run(link.transportToggle());
      if (v) setT(v);
      return;
    }
    const v = await run(link.transportGo((playlist ?? []).findIndex((p) => p.id === itemId)));
    if (v) setT(v);
  };

  const onKey = (e: RKeyboardEvent<HTMLCanvasElement>) => {
    const k = e.key;
    const ctrl = e.ctrlKey || e.metaKey;
    const done = () => e.preventDefault();
    if (ctrl && k.toLowerCase() === "z") return done(), e.shiftKey ? redoOnce() : undoOnce();
    if (ctrl && k.toLowerCase() === "y") return done(), redoOnce();
    if (ctrl && k.toLowerCase() === "c") return done(), copy();
    if (ctrl && k.toLowerCase() === "v") return done(), paste();
    if (ctrl && (k === "ArrowLeft" || k === "ArrowRight")) return done(), step(k === "ArrowRight" ? 1 : -1);
    if (k === "ArrowLeft" || k === "ArrowRight") {
      done();
      const dms = (k === "ArrowRight" ? 1 : -1) * (e.altKey ? 1 : 100);
      if (selected.length) shift(dms, e.shiftKey);
      else seek(playhead + dms * 10);
      return;
    }
    if (k === "ArrowUp" || k === "ArrowDown") return done(), setActiveRow((r) => Math.max(0, Math.min(rows.length - 1, r + (k === "ArrowDown" ? 1 : -1))));
    if (k === "Delete" || k === "Backspace") return done(), del();
    if (k === "Enter") return done(), addAt(activeRow, snapMs(playhead));
    if (k === " ") return done(), void playPause();
    if (ctrl || e.altKey) return;
    if (k.toLowerCase() === "s") return done(), cut();
    if (k.toLowerCase() === "l") return done(), toggleLock();
    if (k.toLowerCase() === "p") return done(), setTool((x) => (x === "paint" ? "select" : "paint"));
    if (k === "+" || k === "=") return done(), zoom(1.5);
    if (k === "-") return done(), zoom(1 / 1.5);
    if (k === "Escape") return done(), setSel([]);
  };

  // ---------- Dessin ----------
  const css = useMemo(() => {
    const s = getComputedStyle(document.documentElement);
    const v = (n: string) => s.getPropertyValue(`--luma-${n}`).trim();
    return { bg: v("surface"), lane: v("surface-2"), line: v("border"), text: v("text"), muted: v("text-muted"), accent: v("accent"), danger: v("danger"), sel: v("selection"), font: v("font-sans") };
  }, []);
  const blockFill = useCallback(
    (b: Block): string => {
      switch (b.kind) {
        case "color":
        case "recorded":
          return b.color;
        case "bicolor":
          return b.color1;
        case "black":
          return "#000000";
        case "memory": {
          const m = data?.memories.find((x) => x.id === b.memory_id);
          return m?.pad_color ?? Object.values(m?.values ?? {}).find((v) => v.color)?.color ?? "#7a8599";
        }
        case "position":
          return "#5b6b85";
        case "effect":
          return css.accent;
      }
    },
    [data?.memories, css.accent],
  );
  const blockName = useCallback(
    (b: Block) => {
      if (b.kind === "memory") return data?.memories.find((m) => m.id === b.memory_id)?.name ?? "Mémoire absente";
      if (b.kind === "position") return data?.positions.find((p) => p.id === b.position_id)?.name ?? "Position absente";
      if (b.kind === "effect") return data?.effects.find((x) => x.id === b.effect_id)?.name ?? "Effet absent";
      return KIND_LABEL[b.kind];
    },
    [data],
  );

  const height = RULER + WAVE + rows.length * ROW;
  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(width * dpr);
    c.height = Math.round(height * dpr);
    const g = c.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.fillStyle = css.bg;
    g.fillRect(0, 0, width, height);
    const X = (ms: number) => (ms - viewStart) * pxPerMs;
    const viewEnd = viewStart + width / pxPerMs;
    g.font = `11px ${css.font}`;
    g.textBaseline = "middle";

    // Règle : graduation adaptée au zoom (jusqu'à la milliseconde).
    const major = [1, 5, 10, 50, 100, 500, 1000, 5000, 10_000, 30_000, 60_000].find((s) => s * pxPerMs >= 70) ?? 60_000;
    g.strokeStyle = css.line;
    g.fillStyle = css.muted;
    for (let ms = Math.floor(viewStart / major) * major; ms <= viewEnd; ms += major) {
      const x = X(ms);
      g.beginPath();
      g.moveTo(x + 0.5, RULER - 6);
      g.lineTo(x + 0.5, height);
      g.stroke();
      g.fillText(major < 1000 ? clock(ms, true) : clock(ms), x + 3, RULER / 2);
    }
    // Sections, forme d'onde et temps détectés.
    g.fillStyle = css.lane;
    g.fillRect(0, RULER, width, WAVE);
    if (analysis?.status === "ready") {
      analysis.sections.forEach((s, i) => {
        const end = analysis.sections[i + 1]?.start_ms ?? analysis.duration_ms;
        g.fillStyle = STATE_TINT[s.state];
        g.globalAlpha = 0.35;
        g.fillRect(X(s.start_ms), RULER, (end - s.start_ms) * pxPerMs, WAVE);
        g.globalAlpha = 1;
        g.fillStyle = css.text;
        if ((end - s.start_ms) * pxPerMs > 40) g.fillText(STATE_LABEL[s.state], Math.max(2, X(s.start_ms) + 4), RULER + 9);
      });
      const mid = RULER + WAVE / 2 + 5;
      const half = (WAVE - 14) / 2;
      const n = analysis.peaks.length / 2;
      g.fillStyle = css.muted;
      for (let x = 0; x < width; x++) {
        const a = Math.floor((viewStart + x / pxPerMs) / 10);
        const b = Math.max(a + 1, Math.floor((viewStart + (x + 1) / pxPerMs) / 10));
        if (a >= n) break;
        let lo = 0;
        let hi = 0;
        for (let i = a; i < Math.min(b, n); i++) {
          lo = Math.min(lo, analysis.peaks[2 * i]);
          hi = Math.max(hi, analysis.peaks[2 * i + 1]);
        }
        g.fillRect(x, mid - (hi / 127) * half, 1, Math.max(1, ((hi - lo) / 127) * half));
      }
      g.strokeStyle = css.accent;
      analysis.beats_ms.forEach((b, i) => {
        if (b < viewStart || b > viewEnd || (pxPerMs * 500 < 6 && i % 4)) return;
        g.globalAlpha = i % 4 === 0 ? 0.8 : 0.3;
        g.beginPath();
        g.moveTo(X(b) + 0.5, RULER + WAVE - 8);
        g.lineTo(X(b) + 0.5, height);
        g.stroke();
      });
      g.globalAlpha = 1;
    } else {
      g.fillStyle = css.muted;
      g.fillText(analysis?.status === "error" ? "Analyse impossible" : data?.missing ? "Fichier introuvable : pas de forme d'onde" : "Analyse du morceau…", 8, RULER + WAVE / 2);
    }
    // Pistes et blocs.
    rows.forEach((r, i) => {
      const y = RULER + WAVE + i * ROW;
      g.fillStyle = i === activeRow ? css.lane : css.bg;
      g.globalAlpha = 0.9;
      g.fillRect(0, y, width, ROW);
      g.globalAlpha = 1;
      g.strokeStyle = css.line;
      g.beginPath();
      g.moveTo(0, y + ROW - 0.5);
      g.lineTo(width, y + ROW - 0.5);
      g.stroke();
      const muted = recording && overwrite && ((r.target.kind === "group" && armed.includes(r.target.group_id)) || (r.target.kind === "effect" && recFx));
      for (const b of trackOf(r.key)?.blocks ?? []) {
        if (b.start_ms + b.duration_ms < viewStart || b.start_ms > viewEnd) continue;
        const x = X(b.start_ms);
        const w = Math.max(2, b.duration_ms * pxPerMs);
        const top = y + 3;
        const h = ROW - 7;
        g.globalAlpha = muted ? 0.3 : 1;
        if (b.kind === "bicolor") {
          const grad = g.createLinearGradient(x, 0, x + w, 0);
          grad.addColorStop(0, b.color1);
          grad.addColorStop(1, b.color2);
          g.fillStyle = grad;
        } else g.fillStyle = blockFill(b);
        g.fillRect(x, top, w, h);
        g.fillStyle = "rgba(0,0,0,0.45)"; // au-dessus du niveau : assombri
        g.fillRect(x, top, w, h * (1 - b.intensity / 100));
        if (b.kind === "recorded") {
          g.strokeStyle = "rgba(0,0,0,0.85)";
          g.beginPath();
          b.keyframes.forEach(([kt, kl], j) => (j ? g.lineTo(x + kt * pxPerMs, top + h - (kl / 100) * h) : g.moveTo(x + kt * pxPerMs, top + h - (kl / 100) * h)));
          g.stroke();
        }
        g.fillStyle = "rgba(0,0,0,0.35)";
        if (b.fade_in_ms) {
          g.beginPath();
          g.moveTo(x, top);
          g.lineTo(x + b.fade_in_ms * pxPerMs, top);
          g.lineTo(x, top + h);
          g.fill();
        }
        if (b.fade_out_ms) {
          g.beginPath();
          g.moveTo(x + w, top);
          g.lineTo(x + w - b.fade_out_ms * pxPerMs, top);
          g.lineTo(x + w, top + h);
          g.fill();
        }
        const isSel = sel.includes(b.id);
        g.strokeStyle = isSel ? css.sel : b.kind === "black" ? css.muted : "rgba(0,0,0,0.6)";
        g.lineWidth = isSel ? 2 : 1;
        g.strokeRect(x + 0.5, top + 0.5, w - 1, h - 1);
        g.lineWidth = 1;
        if (w > 36) {
          const fill = blockFill(b);
          const lum = parseInt(fill.slice(1, 3), 16) * 0.3 + parseInt(fill.slice(3, 5), 16) * 0.59 + parseInt(fill.slice(5, 7), 16) * 0.11;
          g.fillStyle = b.kind === "black" || b.intensity < 50 || lum < 110 ? "#ffffff" : "#0b0d11";
          g.save();
          g.beginPath();
          g.rect(x, top, w, h);
          g.clip();
          g.fillText(`${b.locked ? "🔒 " : ""}${blockName(b)} ${b.intensity} %`, x + 4, top + h / 2);
          g.restore();
        }
        g.globalAlpha = 1;
      }
    });
    if (duration < viewEnd) {
      g.fillStyle = "rgba(0,0,0,0.5)";
      g.fillRect(X(duration), RULER, width - X(duration), height);
    }
    // Tête de lecture.
    const px = X(playhead);
    g.strokeStyle = recording ? css.danger : css.text;
    g.lineWidth = 2;
    g.beginPath();
    g.moveTo(px, 0);
    g.lineTo(px, height);
    g.stroke();
    g.lineWidth = 1;
  }, [width, height, viewStart, pxPerMs, analysis, rows, sel, activeRow, playhead, recording, overwrite, armed, recFx, css, blockFill, blockName, duration, data?.missing, trackOf]);

  // La tête de lecture reste visible pendant la lecture.
  useEffect(() => {
    if (isCurrent && t?.playing && drag.current === null) {
      const margin = (width * 0.1) / pxPerMs;
      if (playhead > viewStart + width / pxPerMs - margin || playhead < viewStart) setViewStart(Math.max(0, playhead - margin));
    }
  }, [playhead, isCurrent, t?.playing, viewStart, width, pxPerMs]);

  // ---------- Rendu ----------
  if (!playlist) return <p className="p-6 text-sm text-text-muted" aria-live="polite">Chargement de la timeline…</p>;
  if (!audio.length) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-2 rounded-md bg-surface p-6 text-center">
        <p className="text-lg font-semibold">Aucun morceau dans la playlist</p>
        <p className="text-sm text-text-muted">La timeline programme la lumière d'un fichier audio : ajoutez-en un dans l'écran Playlist.</p>
      </div>
    );
  }
  if (!data || !seq) return <p className="p-6 text-sm text-text-muted" aria-live="polite">Chargement de la timeline…</p>;

  const rowLabel = (key: string) => rows.find((r) => r.key === key)?.label ?? "?";
  const describe = one
    ? `${KIND_LABEL[one.b.kind]} « ${blockName(one.b)} » sur ${rowLabel(one.key)}, de ${clock(one.b.start_ms, true)} à ${clock(one.b.start_ms + one.b.duration_ms, true)}, ${one.b.intensity} %${one.b.locked ? ", verrouillé" : ""}`
    : selected.length
      ? `${selected.length} blocs sélectionnés`
      : `Piste ${rows[activeRow]?.label ?? ""}, curseur à ${clock(playhead, true)}`;

  const edit = (change: Partial<Block>) => {
    if (!one || one.b.locked) return;
    mutate((s) => s.tracks.forEach((tr) => (tr.blocks = tr.blocks.map((b) => (b.id === one.b.id ? fit({ ...b, ...change } as Block) : b)))), `edit:${one.b.id}:${Object.keys(change).join()}`);
  };

  const stopRec = async () => {
    if (!itemId) return;
    await flush();
    const before = seq;
    const r = await run(link.recStop(itemId), "Passe enregistrée");
    if (r !== undefined) {
      setUndo((u) => [...u.slice(-(UNDO_DEPTH - 1)), before]);
      setRedo([]);
      setSeq(r ?? { ...before, tracks: [] });
    }
  };

  const library = [
    { title: "Mémoires", items: data.memories.map((m) => ({ id: m.id, name: m.name, kind: { kind: "memory", memory_id: m.id } as BlockKind })), empty: "Aucune mémoire" },
    { title: "Positions", items: data.positions.map((p) => ({ id: p.id, name: p.name, kind: { kind: "position", position_id: p.id } as BlockKind })), empty: "Aucune position" },
    { title: "Effets", items: data.effects.map((x) => ({ id: x.id, name: x.name, kind: { kind: "effect", effect_id: x.id } as BlockKind })), empty: "Aucun effet" },
  ];

  return (
    <div className="flex h-full min-h-0 flex-col gap-1">
      <section aria-label="Barre de la timeline" className="flex flex-wrap items-end gap-2 rounded-md bg-surface px-3 py-2">
        <Select label="Morceau" value={itemId ?? ""} onChange={(v) => setItemId(v)} options={audio.map((a) => ({ value: a.id, label: a.title }))} />
        <span className="tabular pb-1.5 text-xs text-text-muted" title="Tempo détecté">
          {analysis?.bpm ? `${Math.round(analysis.bpm)} BPM` : analysis?.status === "pending" ? "analyse…" : "— BPM"}
        </span>
        <span className="inline-flex gap-1">
          <Button variant="primary" icon={isCurrent && t?.playing ? <Pause size={14} /> : <Play size={14} />} disabled={data.missing} onClick={() => void playPause()} title="Espace">
            {isCurrent && t?.playing ? "Pause" : "Lecture"}
          </Button>
          <IconButton label="Arrêter" icon={<Square size={14} />} disabled={!isCurrent} onClick={async () => setT((await run(link.transportStop())) ?? t)} />
        </span>
        <span className="tabular pb-1.5 text-sm">
          {clock(playhead, true)} / {clock(duration)}
        </span>
        <span className="inline-flex gap-1" role="group" aria-label="Outil">
          <Toggle pressed={tool === "select"} onPressedChange={() => setTool("select")} title="Sélection : déplacer, étirer">
            <MousePointer2 size={14} /> Sélection
          </Toggle>
          <Toggle pressed={tool === "paint"} onPressedChange={() => setTool(tool === "paint" ? "select" : "paint")} title="Peinture (P) : cliquer-glisser pose des blocs">
            <Brush size={14} /> Peinture
          </Toggle>
          <Toggle pressed={snapBeats} onPressedChange={setSnapBeats} title="Aimanter les blocs sur les temps détectés">
            Aimant
          </Toggle>
        </span>
        <span className="inline-flex">
          <IconButton label="Annuler (Ctrl+Z)" icon={<Undo2 size={14} />} disabled={!undo.length} onClick={undoOnce} />
          <IconButton label="Rétablir (Ctrl+Y)" icon={<Redo2 size={14} />} disabled={!redo.length} onClick={redoOnce} />
          <IconButton label="Couper au curseur (S)" icon={<Scissors size={14} />} disabled={!unlocked.length} onClick={cut} />
          <IconButton label="Copier (Ctrl+C)" icon={<Copy size={14} />} disabled={!selected.length} onClick={copy} />
          <IconButton label={selected.some((x) => !x.b.locked) ? "Verrouiller (L)" : "Déverrouiller (L)"} icon={selected.length && !selected.some((x) => !x.b.locked) ? <LockOpen size={14} /> : <Lock size={14} />} disabled={!selected.length} onClick={toggleLock} />
          <IconButton label="Supprimer (Suppr)" icon={<Trash2 size={14} />} disabled={!unlocked.length} onClick={del} />
          <IconButton label="Zoom avant (+)" icon={<ZoomIn size={14} />} onClick={() => zoom(1.5)} />
          <IconButton label="Zoom arrière (−)" icon={<ZoomOut size={14} />} onClick={() => zoom(1 / 1.5)} />
        </span>
        <NumberField label="Bloc (s)" value={seq.default_block_ms / 1000} min={0.01} max={60} step={0.25} onChange={(v) => setSeq({ ...seq, default_block_ms: Math.max(10, Math.round(v * 1000)) })} />
        <span className="ml-auto inline-flex gap-1">
          <Button variant="ghost" icon={<Sparkles size={14} />} disabled={analysis?.status !== "ready"} onClick={() => setGenOpen(true)}>
            Générer…
          </Button>
          <IconButton
            label="Exporter la séquence (.lumaseq)"
            icon={<Download size={14} />}
            disabled={!seq.tracks.some((tr) => tr.blocks.length)}
            onClick={async () => {
              await flush();
              const p = await link.pickSeqPath("save", data.item.title);
              if (p && itemId) await run(link.sequenceExport(itemId, p), "Séquence exportée");
            }}
          />
          <IconButton
            label="Importer une séquence (.lumaseq)"
            icon={<Upload size={14} />}
            onClick={async () => {
              await flush();
              const p = await link.pickSeqPath("open", data.item.title);
              if (!p || !itemId) return;
              const before = seq;
              const r = await run(link.sequenceImport(itemId, p));
              if (r) {
                setUndo((u) => [...u.slice(-(UNDO_DEPTH - 1)), before]);
                setRedo([]);
                setSeq(r.sequence);
                toast("success", r.dropped ? `Séquence importée : ${r.dropped} piste(s) ou bloc(s) écartés (absents de ce show)` : "Séquence importée");
              }
            }}
          />
        </span>
      </section>

      <div className="grid min-h-0 flex-1 grid-cols-[168px_1fr_220px] gap-1">
        <section aria-label="Bibliothèque de blocs" className="flex min-h-0 flex-col gap-1.5 overflow-auto rounded-md bg-surface p-2 text-xs">
          <h2 className="font-semibold tracking-wider text-text-muted uppercase">Couleur</h2>
          <div className="grid grid-cols-4 gap-1">
            {PALETTE.map((c) => (
              <button
                key={c}
                type="button"
                aria-label={`Couleur ${c}`}
                aria-pressed={brush.kind === "color" && brush.color === c}
                onClick={() => setBrush({ kind: "color", color: c })}
                className={`h-7 rounded-sm border ${brush.kind === "color" && brush.color === c ? "border-selection ring-2 ring-focus" : "border-border"}`}
                style={{ background: c }}
              />
            ))}
          </div>
          <label className="flex items-center justify-between gap-2">
            Autre
            <input type="color" value={brush.kind === "color" ? brush.color : "#ff0000"} onChange={(e) => setBrush({ kind: "color", color: e.target.value })} className="h-7 w-12" />
          </label>
          <h2 className="mt-1 font-semibold tracking-wider text-text-muted uppercase">Bicouleur</h2>
          <span className="flex items-center gap-1">
            <input type="color" aria-label="Bicouleur : départ" value={brush.kind === "bicolor" ? brush.color1 : "#ff0000"} onChange={(e) => setBrush({ kind: "bicolor", color1: e.target.value, color2: brush.kind === "bicolor" ? brush.color2 : "#0040ff" })} className="h-7 w-9" />
            <input type="color" aria-label="Bicouleur : arrivée" value={brush.kind === "bicolor" ? brush.color2 : "#0040ff"} onChange={(e) => setBrush({ kind: "bicolor", color1: brush.kind === "bicolor" ? brush.color1 : "#ff0000", color2: e.target.value })} className="h-7 w-9" />
            <Toggle pressed={brush.kind === "bicolor"} onPressedChange={() => setBrush({ kind: "bicolor", color1: "#ff0000", color2: "#0040ff" })}>
              Prendre
            </Toggle>
          </span>
          <Toggle pressed={brush.kind === "black"} onPressedChange={() => setBrush({ kind: "black" })} className="mt-1 justify-start">
            Noir
          </Toggle>
          {library.map((sec) => (
            <div key={sec.title} className="flex flex-col gap-0.5">
              <h2 className="mt-1 font-semibold tracking-wider text-text-muted uppercase">{sec.title}</h2>
              {sec.items.length === 0 && <span className="text-text-muted">{sec.empty}</span>}
              {sec.items.map((it) => {
                const on = JSON.stringify(brush) === JSON.stringify(it.kind);
                return (
                  <button key={it.id} type="button" aria-pressed={on} onClick={() => setBrush(it.kind)} className={`truncate rounded-sm px-1.5 py-1 text-left ${on ? "bg-accent text-on-accent" : "hover:bg-surface-3"}`}>
                    {it.name}
                  </button>
                );
              })}
            </div>
          ))}
          <p className="mt-auto pt-2 text-text-muted">Entrée (sur la timeline) : poser le bloc choisi au curseur, sur la piste active.</p>
        </section>

        <section aria-label="Pistes de la timeline" className="flex min-h-0 min-w-0 flex-col overflow-hidden rounded-md bg-surface">
          <div className="flex min-h-0 flex-1 overflow-y-auto">
            <div className="w-28 shrink-0 border-r border-border text-xs" style={{ paddingTop: RULER + WAVE }}>
              {rows.map((r, i) => (
                <button
                  key={r.key}
                  type="button"
                  onClick={() => setActiveRow(i)}
                  aria-pressed={i === activeRow}
                  style={{ height: ROW }}
                  className={`block w-full truncate border-b border-border px-2 text-left ${i === activeRow ? "bg-surface-3 text-text" : "text-text-muted"}`}
                >
                  {r.label}
                </button>
              ))}
            </div>
            <div ref={box} className="min-w-0 flex-1">
              <canvas
                ref={canvas}
                tabIndex={0}
                role="application"
                aria-roledescription="timeline"
                aria-label={`Timeline de « ${data.item.title} ». Flèches gauche/droite : déplacer le bloc (Alt : à la milliseconde, Maj : étirer) ; haut/bas : piste ; Ctrl+flèches : bloc voisin ; Entrée : poser un bloc ; S : couper ; L : verrouiller ; P : peinture ; Suppr ; Ctrl+C/V/Z/Y ; Espace : lecture.`}
                style={{ width, height, display: "block" }}
                onPointerDown={onDown}
                onPointerMove={onMove}
                onPointerUp={onUp}
                onPointerCancel={onUp}
                onWheel={onWheel}
                onKeyDown={onKey}
                className="outline-none focus-visible:ring-2 focus-visible:ring-focus"
              />
            </div>
          </div>
          <p className="sr-only" aria-live="polite">{describe}</p>
          <div className="flex flex-wrap items-end gap-1.5 border-t border-border px-3 py-1.5 text-xs">
            <span className="pb-2 font-semibold tracking-wider text-text-muted uppercase">REC</span>
            {groups.map((g) => (
              <Toggle key={g.id} tone="danger" pressed={armed.includes(g.id)} disabled={recording} onPressedChange={(on) => setArmed(on ? [...armed, g.id] : armed.filter((x) => x !== g.id))} title={`Armer ${g.name}`} aria-label={`Armer ${g.name}`}>
                {g.code}
              </Toggle>
            ))}
            <Toggle tone="danger" pressed={recFx} disabled={recording} onPressedChange={setRecFx}>
              Effets
            </Toggle>
            <Select label="Passe" value={overwrite ? "over" : "add"} onChange={(v) => setOverwrite(v === "over")} options={[{ value: "over", label: "Écraser les pistes armées" }, { value: "add", label: "Ajouter par-dessus" }]} />
            {recording ? (
              <Button variant="danger" icon={<CircleDot size={14} />} onClick={() => void stopRec()}>
                Arrêter le REC ({snap.rec?.blocks ?? 0})
              </Button>
            ) : (
              <Button
                variant="secondary"
                icon={<CircleDot size={14} />}
                disabled={!armed.length && !recFx}
                title={isCurrent ? "Jouez en direct : pads, faders et effets deviennent des blocs" : "Lancez d'abord la lecture de ce morceau"}
                onClick={async () => {
                  if (!itemId) return;
                  await flush(); // la passe s'ajoute à la séquence enregistrée
                  await run(link.recStart(itemId, armed, recFx, overwrite), "REC : jouez en direct");
                }}
              >
                REC
              </Button>
            )}
            {isCurrent && (
              <Button variant="ghost" icon={<RotateCcw size={14} />} title="Oublie les actions manuelles : la séquence reprend la main" onClick={() => void run(link.command({ type: "seq_resume" }), "Retour à la séquence")}>
                Retour séquence
              </Button>
            )}
            {analysis?.status === "error" && (
              <span className="text-danger">
                {analysis.error}{" "}
                <Button size="sm" variant="ghost" onClick={() => itemId && void link.analysis(itemId, true).then(setAnalysis, () => {})}>
                  Réessayer
                </Button>
              </span>
            )}
          </div>
        </section>

        <section aria-label="Bloc sélectionné" className="flex min-h-0 flex-col gap-2 overflow-auto rounded-md bg-surface p-3 text-xs">
          <h2 className="font-semibold tracking-wider text-text-muted uppercase">Bloc</h2>
          {!one ? (
            <p className="text-text-muted">
              {selected.length
                ? `${selected.length} blocs sélectionnés : déplacez-les ensemble, copiez, verrouillez ou supprimez.`
                : "Cliquez un bloc (ou Ctrl+flèche) pour le régler. En mode Peinture, cliquez-glissez sur une piste."}
            </p>
          ) : (
            <fieldset disabled={one.b.locked} className="flex flex-col gap-2">
              <p className="text-sm font-semibold">
                {KIND_LABEL[one.b.kind]} · {blockName(one.b)}
              </p>
              {one.b.locked && <p className="text-warning">Verrouillé : déverrouillez-le (L) pour le modifier.</p>}
              {(one.b.kind === "color" || one.b.kind === "recorded") && (
                <label className="flex items-center justify-between">
                  Couleur <input type="color" value={one.b.color} onChange={(e) => edit({ color: e.target.value } as Partial<Block>)} className="h-7 w-12" />
                </label>
              )}
              {one.b.kind === "bicolor" && (
                <span className="flex items-center justify-between">
                  Couleurs
                  <span className="flex gap-1">
                    <input type="color" aria-label="Couleur de départ" value={one.b.color1} onChange={(e) => edit({ color1: e.target.value } as Partial<Block>)} className="h-7 w-10" />
                    <input type="color" aria-label="Couleur d'arrivée" value={one.b.color2} onChange={(e) => edit({ color2: e.target.value } as Partial<Block>)} className="h-7 w-10" />
                  </span>
                </span>
              )}
              {one.b.kind === "memory" && <Select label="Mémoire" value={one.b.memory_id} onChange={(v) => edit({ memory_id: v } as Partial<Block>)} options={data.memories.map((m) => ({ value: m.id, label: m.name }))} />}
              {one.b.kind === "position" && <Select label="Position" value={one.b.position_id} onChange={(v) => edit({ position_id: v } as Partial<Block>)} options={data.positions.map((m) => ({ value: m.id, label: m.name }))} />}
              {one.b.kind === "effect" && <Select label="Effet" value={one.b.effect_id} onChange={(v) => edit({ effect_id: v } as Partial<Block>)} options={data.effects.map((m) => ({ value: m.id, label: m.name }))} />}
              <NumberField label="Intensité" unit="%" value={one.b.intensity} min={0} max={100} onChange={(v) => edit({ intensity: Math.round(v) })} />
              <div className="grid grid-cols-2 gap-1">
                <NumberField label="Début (ms)" value={one.b.start_ms} min={0} max={86_400_000} onChange={(v) => edit({ start_ms: Math.round(v) })} />
                <NumberField label="Durée (ms)" value={one.b.duration_ms} min={1} max={86_400_000} onChange={(v) => edit({ duration_ms: Math.round(v) })} />
                <NumberField label="Fondu entrée (ms)" value={one.b.fade_in_ms} min={0} max={one.b.duration_ms} onChange={(v) => edit({ fade_in_ms: Math.round(v) })} />
                <NumberField label="Fondu sortie (ms)" value={one.b.fade_out_ms} min={0} max={one.b.duration_ms} onChange={(v) => edit({ fade_out_ms: Math.round(v) })} />
              </div>
              <Select label="Fondus" value={one.b.interpolation} onChange={(v) => edit({ interpolation: v as Interp })} options={[{ value: "step", label: "Instantanés" }, { value: "linear", label: "Linéaires" }, { value: "smooth", label: "Lissés" }]} />
            </fieldset>
          )}
          {one && (
            <Button size="sm" variant="ghost" icon={one.b.locked ? <LockOpen size={12} /> : <Lock size={12} />} onClick={toggleLock}>
              {one.b.locked ? "Déverrouiller" : "Verrouiller"}
            </Button>
          )}
          <h2 className="mt-2 font-semibold tracking-wider text-text-muted uppercase">Pistes projecteur</h2>
          <Select
            label="Ajouter une piste"
            value=""
            onChange={(id) => id && mutate((s) => void ensureTrack(s, { kind: "fixture", fixture_id: id }))}
            options={[{ value: "", label: patch.fixtures.length ? "Choisir un projecteur…" : "Aucun projecteur" }, ...patch.fixtures.filter((f) => !seq.tracks.some((tr) => tr.kind === "fixture" && tr.fixture_id === f.id)).map((f) => ({ value: f.id, label: f.name }))]}
          />
          <p className="mt-auto text-text-muted">
            Molette : défiler · Ctrl+molette : zoom jusqu'à la milliseconde · bord d'un bloc : étirer. Pendant la lecture, un fader touché prend la main jusqu'au bloc suivant.
          </p>
        </section>
      </div>

      <GenerateDialog
        open={genOpen}
        onOpenChange={setGenOpen}
        groups={groups}
        onGenerate={async (o) => {
          if (!itemId) return;
          const s = await run(link.sequenceGenerate(itemId, o));
          if (s) {
            commit(s);
            setGenOpen(false);
          }
        }}
      />
    </div>
  );
}

/** Génération automatique (S34) : couleurs dominantes ou arc-en-ciel, pistes, effets sur drops et pics. */
function GenerateDialog({ open, onOpenChange, groups, onGenerate }: { open: boolean; onOpenChange: (o: boolean) => void; groups: Patch["groups"]; onGenerate: (o: { rainbow: boolean; groups: string[]; effects: boolean }) => void }) {
  const [rainbow, setRainbow] = useState(false);
  const [sel, setSel] = useState<string[]>([]);
  const [fx, setFx] = useState(true);
  useEffect(() => {
    if (open) setSel(groups.map((g) => g.id));
  }, [open, groups]);
  return (
    <FormDialog open={open} onOpenChange={onOpenChange} title="Générer une première séquence" description="Calculée par règles à partir de l'analyse du morceau (mesures, montées, drops, pics). Elle remplace la séquence actuelle ; Ctrl+Z la rétablit." width={520}>
      <div className="flex flex-col gap-3 text-sm">
        <Select label="Couleurs" value={rainbow ? "rainbow" : "dominant"} onChange={(v) => setRainbow(v === "rainbow")} options={[{ value: "dominant", label: "Dominantes (palette IA du show)" }, { value: "rainbow", label: "Arc-en-ciel" }]} />
        <fieldset className="flex flex-wrap gap-3">
          <legend className="mb-1 text-xs text-text-muted">Pistes à remplir</legend>
          {groups.length === 0 && <span className="text-text-muted">Aucun groupe n'a de projecteur : complétez le patch.</span>}
          {groups.map((g) => (
            <label key={g.id} className="inline-flex items-center gap-1.5">
              <input type="checkbox" checked={sel.includes(g.id)} onChange={(e) => setSel(e.target.checked ? [...sel, g.id] : sel.filter((x) => x !== g.id))} className="size-4 accent-[var(--luma-accent)]" />
              {g.code} · {g.name}
            </label>
          ))}
        </fieldset>
        <label className="inline-flex items-center gap-1.5">
          <input type="checkbox" checked={fx} onChange={(e) => setFx(e.target.checked)} className="size-4 accent-[var(--luma-accent)]" />
          Effets sur les drops (stroboscope) et les pics (chenillard)
        </label>
        <div className="flex justify-end">
          <Button variant="primary" icon={<Sparkles size={14} />} disabled={!sel.length} onClick={() => onGenerate({ rainbow, groups: sel, effects: fx })}>
            Générer
          </Button>
        </div>
      </div>
    </FormDialog>
  );
}
