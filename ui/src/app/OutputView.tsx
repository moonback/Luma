import { useCallback, useEffect, useState } from "react";
import { Cable, FlaskConical, Network, RefreshCw, TriangleAlert, Usb } from "lucide-react";
import { Button } from "../components/Button";
import { NumberField, Select } from "../components/Controls";
import { Tabs } from "../components/Overlays";
import { MidiPanel } from "./MidiPanel";
import { SimBadge, StatusPill } from "../components/Status";
import type { EngineLink } from "../engine/link";
import type { ArtNetConfig, ArtNode, OutputState, PortInfo, Snapshot, UsbKind } from "../engine/types";

type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

const IPV4 = /^(25[0-5]|2[0-4]\d|1?\d?\d)(\.(25[0-5]|2[0-4]\d|1?\d?\d)){3}$/;
const USB_LABEL: Record<UsbKind, string> = { enttec_pro: "ENTTEC DMX USB Pro (ou compatible)", open_dmx: "Open DMX (FTDI simple)" };

/** S02/S03 : choisir la sortie DMX. Rien de physique n'est ouvert sans un clic sur « Connecter ». */
export function OutputView({ link, snap, run }: { link: EngineLink; snap: Snapshot | null; run: Run }) {
  const [state, setState] = useState<OutputState | null>(null);
  const [cfg, setCfg] = useState<ArtNetConfig | null>(null);
  const [nodes, setNodes] = useState<ArtNode[] | null>(null);
  const [searching, setSearching] = useState(false);
  const [ports, setPorts] = useState<PortInfo[] | null>(null);
  const [port, setPort] = useState<string>("");
  const [usbKind, setUsbKind] = useState<UsbKind>("enttec_pro");

  const refreshPorts = useCallback(async () => {
    const p = await run(link.outputPorts());
    if (p) {
      setPorts(p);
      const pick = p.find((x) => x.ftdi);
      setPort((cur) => cur || pick?.name || "");
    }
  }, [link, run]);

  useEffect(() => {
    void link.outputState().then((s) => {
      setState(s);
      setCfg(s.current.kind === "artnet" ? s.current.config : s.settings.artnet);
      if (s.settings.last_usb) {
        setPort(s.settings.last_usb[0]);
        setUsbKind(s.settings.last_usb[1]);
      }
    });
    void refreshPorts();
  }, [link, refreshPorts]);

  if (!state || !cfg) return <p className="p-6 text-sm text-text-muted">Chargement des réglages de sortie…</p>;

  const out = snap?.output;
  const ipErrors = [cfg.node_ip, ...cfg.routes.filter((r) => r.enabled).map((r) => r.node_ip).filter((x): x is string => !!x)].filter(
    (ip) => !IPV4.test(ip),
  );
  const setRoute = (i: number, patch: Partial<ArtNetConfig["routes"][number]>) =>
    setCfg({ ...cfg, routes: cfg.routes.map((r, j) => (j === i ? { ...r, ...patch } : r)) });
  const connect = async (choice: Parameters<EngineLink["outputConnect"]>[0], ok: string) => {
    const s = await run(link.outputConnect(choice), ok);
    if (s) setState(s);
  };
  const selectedPort = ports?.find((p) => p.name === port);

  const statusCard = (
    <section aria-label="État de la sortie" className="flex flex-wrap items-center gap-3 rounded-md bg-surface-2 p-3">
      {out?.status === "simulation" ? <SimBadge /> : out ? <StatusPill state={out.status} device={out.name} /> : null}
      <span className="tabular text-xs text-text-muted">{out?.frames_sent ?? 0} trames envoyées</span>
      {out?.last_error && (
        <span role="alert" className="flex items-center gap-1.5 text-sm text-danger">
          <TriangleAlert size={16} aria-hidden /> {out.last_error}
        </span>
      )}
      <p className="w-full text-xs text-text-muted">
        Le DMX ne renvoie aucun accusé de réception : « Connecté » signifie que le boîtier a répondu, pas que chaque projecteur
        reçoit le signal. Vérifiez sur scène.
      </p>
    </section>
  );

  const simulation = (
    <div className="flex flex-col items-start gap-3">
      <p className="max-w-prose text-sm text-text-muted">
        Aucune trame ne quitte l'ordinateur. Le plan de scène et la console fonctionnent normalement : idéal pour préparer un
        show sans matériel.
      </p>
      <Button variant="primary" icon={<FlaskConical size={16} />} onClick={() => void connect({ kind: "simulation" }, "Sortie : simulation")}>
        Utiliser la simulation
      </Button>
    </div>
  );

  const artnet = (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-end gap-3">
        <label className="inline-flex flex-col gap-1 text-xs text-text-muted">
          Adresse IP du node principal
          <input
            value={cfg.node_ip}
            onChange={(e) => setCfg({ ...cfg, node_ip: e.target.value.trim() })}
            aria-invalid={!IPV4.test(cfg.node_ip) || undefined}
            className={`tabular h-8 w-40 rounded-sm border bg-surface-3 px-2 text-sm text-text ${IPV4.test(cfg.node_ip) ? "border-border-input" : "border-danger"}`}
          />
        </label>
        <Button
          icon={<RefreshCw size={16} />}
          loading={searching}
          onClick={async () => {
            setSearching(true);
            const n = await run(link.artnetDiscover(IPV4.test(cfg.node_ip) ? [cfg.node_ip] : []));
            setSearching(false);
            if (n) setNodes(n);
          }}
        >
          Rechercher les nodes
        </Button>
        <span className="text-xs text-text-muted">Envoie une requête Art-Net sur vos réseaux. Windows peut demander l'autorisation du pare-feu.</span>
      </div>

      {nodes !== null && (
        <div className="rounded-md border border-border">
          {nodes.length === 0 ? (
            <p className="p-3 text-sm text-text-muted">
              Aucun node n'a répondu. Vérifiez le câble réseau, l'alimentation du node, que l'ordinateur est dans la même plage
              d'adresses (souvent 2.x.x.x) et le pare-feu.
            </p>
          ) : (
            <ul aria-label="Nodes Art-Net trouvés">
              {nodes.map((n) => (
                <li key={n.ip} className="flex items-center gap-3 border-t border-border px-3 py-2 first:border-t-0">
                  <span className="tabular w-32 text-sm">{n.ip}</span>
                  <span className="flex-1 truncate text-sm" title={n.long_name}>
                    {n.short_name || n.long_name || "Node sans nom"}
                  </span>
                  <span className="tabular text-xs text-text-muted">sorties {n.outputs.join(", ") || "—"}</span>
                  <Button size="sm" onClick={() => setCfg({ ...cfg, node_ip: n.ip })}>
                    Utiliser
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}

      <table className="w-full max-w-3xl border-collapse text-sm">
        <caption className="mb-2 text-left text-xs font-semibold tracking-wider text-text-muted uppercase">Aiguillage des lignes DMX</caption>
        <thead className="text-left text-xs text-text-muted uppercase">
          <tr>
            <th className="py-1 pr-2 font-semibold">Ligne</th>
            <th className="py-1 pr-2 font-semibold">Active</th>
            <th className="py-1 pr-2 font-semibold">Univers Luma</th>
            <th className="py-1 pr-2 font-semibold">Univers Art-Net</th>
            <th className="py-1 font-semibold">Node (vide = principal)</th>
          </tr>
        </thead>
        <tbody>
          {cfg.routes.map((r, i) => {
            const mirror = r.enabled && cfg.routes.some((o, j) => j !== i && o.enabled && o.luma_universe === r.luma_universe);
            return (
              <tr key={r.line} className="border-t border-border">
                <td className="tabular py-1.5 pr-2">DMX {r.line}</td>
                <td className="py-1.5 pr-2">
                  <input
                    type="checkbox"
                    aria-label={`Ligne ${r.line} active`}
                    checked={r.enabled}
                    onChange={(e) => setRoute(i, { enabled: e.target.checked })}
                    className="size-4 accent-[var(--luma-accent)]"
                  />
                </td>
                <td className="py-1.5 pr-2">
                  <select
                    aria-label={`Univers Luma de la ligne ${r.line}`}
                    value={r.luma_universe}
                    onChange={(e) => setRoute(i, { luma_universe: Number(e.target.value) })}
                    className="h-8 rounded-sm border border-border-input bg-surface-3 px-1.5 text-text"
                  >
                    {[1, 2, 3, 4].map((u) => (
                      <option key={u} value={u}>
                        Univers {u}
                      </option>
                    ))}
                  </select>
                  {mirror && <span className="ml-2 text-xs text-warning">miroir</span>}
                </td>
                <td className="py-1.5 pr-2">
                  <NumberField
                    label={`Univers Art-Net de la ligne ${r.line}`}
                    hideLabel
                    value={r.artnet_universe}
                    min={0}
                    max={32767}
                    onChange={(v) => setRoute(i, { artnet_universe: v })}
                  />
                </td>
                <td className="py-1.5">
                  <input
                    aria-label={`Node de la ligne ${r.line}`}
                    placeholder={cfg.node_ip}
                    value={r.node_ip ?? ""}
                    onChange={(e) => setRoute(i, { node_ip: e.target.value.trim() || null })}
                    className={`tabular h-8 w-36 rounded-sm border bg-surface-3 px-2 text-sm text-text ${
                      !r.node_ip || IPV4.test(r.node_ip) ? "border-border-input" : "border-danger"
                    }`}
                  />
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>

      <div className="flex items-center gap-3">
        <Button
          variant="primary"
          icon={<Network size={16} />}
          disabled={ipErrors.length > 0 || !cfg.routes.some((r) => r.enabled)}
          onClick={() => void connect({ kind: "artnet", config: cfg }, "Sortie Art-Net activée")}
        >
          Connecter en Art-Net
        </Button>
        {ipErrors.length > 0 && <span className="text-sm text-danger">Adresse IP invalide : {ipErrors.join(", ")}</span>}
      </div>
    </div>
  );

  const usb = (
    <div className="flex flex-col gap-4">
      <div className="flex items-center gap-2">
        <Button icon={<RefreshCw size={16} />} onClick={() => void refreshPorts()}>
          Actualiser les ports
        </Button>
        <span className="text-xs text-text-muted">Une interface USB-DMX transporte un seul univers (l'univers 1).</span>
      </div>
      {ports === null ? null : ports.length === 0 ? (
        <p className="text-sm text-text-muted">Aucun port série détecté. Branchez l'interface, installez son pilote si besoin, puis actualisez.</p>
      ) : (
        <fieldset className="flex max-w-3xl flex-col gap-1 rounded-md border border-border p-2">
          <legend className="px-1 text-xs font-semibold tracking-wider text-text-muted uppercase">Ports série</legend>
          {ports.map((p) => (
            <label key={p.name} className={`flex items-center gap-3 rounded-sm px-2 py-2 ${p.ftdi ? "hover:bg-surface-3" : "opacity-70"}`}>
              <input
                type="radio"
                name="usb-port"
                value={p.name}
                disabled={!p.ftdi}
                checked={port === p.name}
                onChange={() => {
                  setPort(p.name);
                  if (p.guess) setUsbKind(p.guess);
                }}
                className="size-4 accent-[var(--luma-accent)]"
              />
              <span className="tabular w-16 text-sm">{p.name}</span>
              <span className="flex-1 truncate text-sm">{p.description}</span>
              {p.ftdi ? (
                <span className="text-xs text-success">puce FTDI</span>
              ) : (
                <span className="flex items-center gap-1 text-xs text-warning">
                  <TriangleAlert size={14} aria-hidden /> pas une interface DMX
                </span>
              )}
            </label>
          ))}
        </fieldset>
      )}
      {ports && ports.length > 0 && !ports.some((p) => p.ftdi) && (
        <p className="text-sm text-warning">
          Aucune interface USB-DMX détectée : les ports listés ne sont pas des puces FTDI, Luma refuse d'y envoyer du DMX.
        </p>
      )}
      <div className="flex flex-wrap items-end gap-3">
        <Select
          label="Type d'interface"
          value={usbKind}
          onChange={(v) => setUsbKind(v as UsbKind)}
          options={(Object.keys(USB_LABEL) as UsbKind[]).map((k) => ({ value: k, label: USB_LABEL[k] }))}
        />
        <Button
          variant="primary"
          icon={<Usb size={16} />}
          disabled={!selectedPort?.ftdi}
          onClick={() => void connect({ kind: "usb", port, usb: usbKind }, `Sortie USB ${port} activée`)}
        >
          Connecter en USB
        </Button>
      </div>
      <p className="max-w-prose text-xs text-text-muted">
        Fermez tout autre logiciel lumière avant de connecter : un port USB ne peut être utilisé que par un seul programme. Un
        Open DMX ne peut jamais confirmer sa présence ; un USB Pro répond à Luma s'il est bien là.
      </p>
    </div>
  );

  return (
    <section aria-label="Sortie DMX" className="flex h-full min-h-0 flex-col gap-3 overflow-auto rounded-md bg-surface p-4">
      <h1 className="flex items-center gap-2 text-lg font-semibold">
        <Cable size={18} aria-hidden /> Sorties et contrôleurs
      </h1>
      {statusCard}
      <Tabs
        label="Type de sortie"
        initial={state.current.kind}
        tabs={[
          { id: "simulation", label: "Simulation", content: simulation },
          { id: "artnet", label: "Art-Net (réseau)", content: artnet },
          { id: "usb", label: "USB-DMX", content: usb },
          { id: "midi", label: "Contrôleur MIDI", content: <MidiPanel link={link} run={run} /> },
        ]}
      />
    </section>
  );
}
