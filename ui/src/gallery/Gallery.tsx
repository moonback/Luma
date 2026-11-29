import { useEffect, useState, type ReactNode } from "react";
import { Circle, Power, Save, Settings2, Zap } from "lucide-react";
import { Button, IconButton, Toggle } from "../components/Button";
import { Pad, PadGrid, type PadData } from "../components/Pad";
import { Fader } from "../components/Fader";
import { SimBadge, StatusPill } from "../components/Status";
import { Meter, NumberField, Pager, Select, Transport } from "../components/Controls";
import { ConfirmDialog, ContextMenu, Menu, Tabs, useToast } from "../components/Overlays";
import { focusSurfaceHome, globalShortcutsAllowed } from "../lib/shortcuts";

/**
 * GALERIE DE DÉVELOPPEMENT des primitives (pas un écran de l'application).
 * Les valeurs animées sont simulées dans la page : aucun moteur, aucune sortie DMX.
 */

// Couleurs de démonstration (contenu, pas des jetons).
const DEMO = ["#ff2a2a", "#ff8a00", "#ffd400", "#2bd94a", "#00a3ff", "#3a3aff", "#b000ff", "#ffffff"];

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="rounded-md border border-border bg-surface p-4">
      <h2 className="mb-3 text-xs font-semibold tracking-wider text-text-muted uppercase">{title}</h2>
      {children}
    </section>
  );
}

export function Gallery() {
  const toast = useToast();
  const [pads, setPads] = useState<PadData[]>(() =>
    Array.from({ length: 32 }, (_, i) => {
      const c = i % 8;
      const r = Math.floor(i / 8);
      if (r === 3 && c > 4) return { color: null, state: "empty" };
      return { color: DEMO[(c + r * 3) % 8], label: r === 3 ? `MEM ${c + 1}` : undefined, state: "idle", momentary: r === 3 && c === 2 };
    }),
  );
  const [faders, setFaders] = useState([80, 55, 0, 100]);
  const [muted, setMuted] = useState([false, false, true, false]);
  const [page, setPage] = useState(1);
  const [rec, setRec] = useState(false);
  const [blackout, setBlackout] = useState(false);
  const [dialog, setDialog] = useState(false);
  const [addr, setAddr] = useState(1);
  const [univ, setUniv] = useState("1");
  const [playing, setPlaying] = useState(false);
  const [pos, setPos] = useState(43_000);
  const [lvl, setLvl] = useState(0.3);
  const [keyLog, setKeyLog] = useState("—");

  // Valeurs simulées : vu-mètre et position de lecture.
  useEffect(() => {
    const id = setInterval(() => {
      setLvl(0.25 + Math.abs(Math.sin(Date.now() / 260)) * 0.7);
      if (playing) setPos((p) => (p + 100) % 227_000);
    }, 100);
    return () => clearInterval(id);
  }, [playing]);

  // Démonstration de la règle des raccourcis globaux.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") return focusSurfaceHome();
      if (!globalShortcutsAllowed(e.target)) return setKeyLog(`« ${e.key} » gardée par le contrôle local`);
      if (e.key === " ") {
        e.preventDefault();
        setPlaying((p) => !p);
        setKeyLog("Espace : lecture/pause (global)");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const press = (i: number) =>
    setPads((ps) => ps.map((p, j) => (j === i ? { ...p, state: p.momentary ? "held" : p.state === "active" ? "idle" : "active" } : p)));
  const release = (i: number) => setPads((ps) => ps.map((p, j) => (j === i && p.momentary ? { ...p, state: "idle" } : p)));

  return (
    <div className="min-h-full bg-bg p-4 text-text">
      <header className="mb-4 flex flex-wrap items-center gap-3">
        <h1 className="text-xl font-semibold">Luma : primitives</h1>
        <span className="rounded-pill border border-warning/60 px-2 py-0.5 text-xs text-warning">
          Page de développement, valeurs simulées, aucune sortie
        </span>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <SimBadge />
          <StatusPill state="connected" device="Art-Net 2.0.0.15" />
          <StatusPill state="unconfirmed" device="Art-Net 2.0.0.16" />
          <StatusPill state="busy" device="COM3" />
          <StatusPill state="off" device="Ligne 4" />
        </div>
      </header>

      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <Section title="Surface : pads, faders, mute, pages">
          <div className="mb-3 flex items-center gap-2">
            <Pager page={page} total={20} onChange={setPage} />
            <Toggle pressed={rec} onPressedChange={setRec} tone="danger">
              <Circle size={12} fill="currentColor" aria-hidden /> REC mémoire
            </Toggle>
            <Button size="sm" variant="ghost" onClick={() => setPads((ps) => ps.map((p) => ({ ...p, state: p.color ? "idle" : "empty" })))}>
              Effacer
            </Button>
          </div>
          <div data-surface-home tabIndex={-1} className="outline-none">
            <PadGrid label="Grille de pads" rows={4} cols={8} pads={pads} onPress={press} onRelease={release} />
          </div>
          <div className="mt-4 flex items-end gap-3">
            {faders.map((v, i) => (
              <div key={i} className="flex flex-col items-center gap-2">
                <Fader
                  label={`Niveau colonne ${i + 1}`}
                  value={v}
                  muted={muted[i]}
                  onChange={(nv) => setFaders((f) => f.map((x, j) => (j === i ? nv : x)))}
                />
                <Toggle pressed={muted[i]} onPressedChange={(m) => setMuted((ms) => ms.map((x, j) => (j === i ? m : x)))} tone="danger" aria-label={`Couper colonne ${i + 1}`}>
                  M
                </Toggle>
              </div>
            ))}
            <div className="ml-4 flex flex-col items-center gap-2">
              <Fader label="Master" value={blackout ? 0 : 90} onChange={() => {}} tone="text" />
              <Toggle pressed={blackout} onPressedChange={setBlackout} tone="danger">
                Noir
              </Toggle>
            </div>
            <div className="ml-auto flex items-end gap-1.5">
              <Meter level={lvl} label="Niveau audio gauche" />
              <Meter level={lvl * 0.92} label="Niveau audio droit" />
            </div>
          </div>
          <p className="mt-3 text-xs text-text-muted">
            États : contour clair = actif · contour violet = maintenu (flash) · pointillés = momentané · case pointillée vide = libre.
          </p>
        </Section>

        <Section title="Pads : états sur une même couleur">
          <div className="flex gap-2">
            {(["idle", "active", "held"] as const).map((s) => (
              <div key={s} className="w-16">
                <Pad name={s} data={{ color: "#00a3ff", label: s, state: s }} tabIndex={-1} onPress={() => {}} />
              </div>
            ))}
            <div className="w-16">
              <Pad name="momentané" data={{ color: "#ffd400", label: "flash", state: "idle", momentary: true }} tabIndex={-1} onPress={() => {}} />
            </div>
            <div className="w-16">
              <Pad name="vide" data={{ color: null, label: "vide", state: "empty" }} tabIndex={-1} onPress={() => {}} />
            </div>
            <div className="w-16">
              <Pad name="blanc" data={{ color: "#ffffff", label: "auto-contraste", state: "idle" }} tabIndex={-1} onPress={() => {}} />
            </div>
          </div>
        </Section>

        <Section title="Boutons">
          <div className="flex flex-wrap items-center gap-2">
            <Button variant="primary" icon={<Save size={16} />}>
              Enregistrer
            </Button>
            <Button>Secondaire</Button>
            <Button variant="ghost">Discret</Button>
            <Button variant="danger" icon={<Power size={16} />} onClick={() => setDialog(true)}>
              Couper la sortie DMX
            </Button>
            <Button loading>Connexion</Button>
            <Button disabled>Désactivé</Button>
            <IconButton label="Réglages" icon={<Settings2 size={18} />} />
            <Toggle pressed={false} onPressedChange={() => toast("info", "Effet E1 lancé (démo)")}>
              <Zap size={14} aria-hidden /> E1
            </Toggle>
          </div>
        </Section>

        <Section title="Champs">
          <div className="flex flex-wrap items-start gap-4">
            <NumberField label="Adresse DMX" value={addr} onChange={setAddr} min={1} max={512} invalid={addr > 510 ? "Dépasse l'univers (512)" : undefined} />
            <Select
              label="Univers"
              value={univ}
              onChange={setUniv}
              options={["1", "2", "3", "4"].map((u) => ({ value: u, label: `Univers ${u}` }))}
            />
            <Menu
              trigger={<Button>Menu Fichier</Button>}
              items={[
                { label: "Nouveau show", shortcut: "Ctrl+N" },
                { label: "Ouvrir…", shortcut: "Ctrl+O" },
                { label: "Enregistrer", shortcut: "Ctrl+S", onSelect: () => toast("success", "Show enregistré (démo)") },
                { label: "", separator: true },
                { label: "Fermer le show", danger: true },
              ]}
            />
            <ContextMenu
              items={[
                { label: "Renommer" },
                { label: "Fondu…" },
                { label: "", separator: true },
                { label: "Effacer la mémoire", danger: true, onSelect: () => toast("error", "Interface DMX perdue sur COM3 (démo d'erreur persistante)") },
              ]}
            >
              <div className="flex h-11 items-center rounded-sm border border-dashed border-border-input px-3 text-sm text-text-muted">
                Clic droit ici (ou Maj+F10)
              </div>
            </ContextMenu>
          </div>
        </Section>

        <Section title="Transport et onglets">
          <div className="grid gap-4 md:grid-cols-2">
            <Transport
              title="03 · Ouverture du second acte"
              playing={playing}
              positionMs={pos}
              durationMs={227_000}
              onToggle={() => setPlaying((p) => !p)}
              onPrev={() => setPos(0)}
              onNext={() => toast("info", "Média suivant (démo)")}
              onSeek={setPos}
            />
            <Tabs
              label="Réglages du mode réactif"
              tabs={[
                { id: "c", label: "Couleurs", content: <p className="text-sm text-text-muted">Palette, couleurs simultanées.</p> },
                { id: "m", label: "Mouvement", content: <p className="text-sm text-text-muted">Figures et amplitude des lyres.</p> },
                { id: "s", label: "Strobe", content: <p className="text-sm text-text-muted">Sur le temps, sur les montées, jamais.</p> },
              ]}
            />
          </div>
        </Section>

        <Section title="Typographie et chiffres">
          <div className="space-y-1">
            <p className="text-display font-semibold">Display 28</p>
            <p className="text-xl font-semibold">Titre 20</p>
            <p className="text-lg font-semibold">Section 16</p>
            <p className="text-base">Corps 14 : texte courant des panneaux.</p>
            <p className="text-sm text-text-muted">Secondaire 13 : aide et descriptions.</p>
            <p className="text-xs text-text-muted uppercase">Étiquette 12</p>
            <p className="tabular text-display">01:23.450 · 128.0 BPM · 255</p>
            <p className="text-xs text-text-muted">
              Dernier raccourci : <span className="tabular text-text">{keyLog}</span>
            </p>
          </div>
        </Section>
      </div>

      <ConfirmDialog
        open={dialog}
        onOpenChange={setDialog}
        title="Couper la sortie DMX ?"
        description="Plus aucune trame ne sera envoyée aux interfaces. Les projecteurs gardent ou perdent leur dernier état selon leur réglage."
        confirmLabel="Couper la sortie"
        onConfirm={() => toast("warning", "Sortie DMX coupée (démo)")}
      />
    </div>
  );
}
