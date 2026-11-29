import { useCallback, useEffect, useState } from "react";
import { CircleAlert, CircleCheck, CircleX, Piano, RefreshCw } from "lucide-react";
import { Button } from "../components/Button";
import { Select } from "../components/Controls";
import type { EngineLink } from "../engine/link";
import type { MidiPorts, MidiStatus } from "../engine/types";

type Run = <T>(p: Promise<T>, ok?: string) => Promise<T | undefined>;

const LINK = {
  connected: { cls: "text-success", Icon: CircleCheck, text: "Connecté : le contrôleur a répondu" },
  unconfirmed: { cls: "text-warning", Icon: CircleAlert, text: "Ports ouverts, contrôleur non confirmé" },
  disconnected: { cls: "text-danger", Icon: CircleX, text: "Contrôleur perdu (débranché ?)" },
} as const;

const isApc = (n: string) => /apc mini mk2/i.test(n) && !/midi(in|out)2/i.test(n);

/** Contrôleur MIDI : profil AKAI APC mini mk2. Les messages vont directement au moteur, pas à l'interface. */
export function MidiPanel({ link, run }: { link: EngineLink; run: Run }) {
  const [ports, setPorts] = useState<MidiPorts | null>(null);
  const [input, setInput] = useState("");
  const [output, setOutput] = useState("");
  const [status, setStatus] = useState<MidiStatus | null>(null);

  const refresh = useCallback(async () => {
    const p = await run(link.midiPorts());
    if (!p) return;
    setPorts(p);
    setInput((cur) => cur || p.inputs.find(isApc) || p.inputs[0] || "");
    setOutput((cur) => cur || p.outputs.find(isApc) || "");
  }, [link, run]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // Le statut évolue sans action (réponse d'identité, débranchement) : on le relit chaque seconde.
  useEffect(() => {
    let alive = true;
    const tick = () => link.midiStatus().then((s) => alive && setStatus(s), () => {});
    tick();
    const t = setInterval(tick, 1000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [link]);

  const L = status ? LINK[status.link] : null;
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-3 rounded-md bg-surface-2 p-3">
        {status && L ? (
          <>
            <span role="status" className={`inline-flex items-center gap-1.5 text-sm font-medium ${L.cls}`}>
              <L.Icon size={16} aria-hidden /> {L.text}
            </span>
            <span className="text-sm">{status.input}</span>
            <span className="tabular text-xs text-text-muted">{status.messages_in} messages reçus</span>
            {status.last_error && <span className="text-sm text-danger">{status.last_error}</span>}
            <Button
              size="sm"
              variant="ghost"
              onClick={async () => {
                await run(link.midiDisconnect(), "Contrôleur déconnecté");
                setStatus(null);
              }}
            >
              Déconnecter
            </Button>
          </>
        ) : (
          <span role="status" className="text-sm text-text-muted">
            Aucun contrôleur MIDI connecté. La surface à l'écran reste utilisable.
          </span>
        )}
      </div>

      <div className="flex flex-wrap items-end gap-3">
        <Button icon={<RefreshCw size={16} />} onClick={() => void refresh()}>
          Actualiser
        </Button>
        {ports && ports.inputs.length > 0 ? (
          <>
            <Select label="Entrée MIDI" value={input} onChange={setInput} options={ports.inputs.map((n) => ({ value: n, label: n }))} />
            <Select
              label="Sortie MIDI (LED)"
              value={output}
              onChange={setOutput}
              options={[{ value: "", label: "Choisir…" }, ...ports.outputs.map((n) => ({ value: n, label: n }))]}
            />
            <Button
              variant="primary"
              icon={<Piano size={16} />}
              disabled={!input || !output}
              onClick={async () => {
                const s = await run(link.midiConnect(input, output), "Contrôleur ouvert");
                if (s) setStatus(s);
              }}
            >
              Connecter
            </Button>
          </>
        ) : (
          ports && <p className="text-sm text-text-muted">Aucune entrée MIDI détectée. Branchez le contrôleur en USB puis actualisez.</p>
        )}
      </div>
      {ports && ports.inputs.length > 0 && !ports.inputs.some(isApc) && (
        <p className="text-sm text-warning">Aucun APC mini mk2 parmi les entrées : seul ce modèle a un profil pour l'instant.</p>
      )}

      <table className="max-w-2xl text-sm">
        <caption className="mb-2 text-left text-xs font-semibold tracking-wider text-text-muted uppercase">Correspondance APC mini mk2</caption>
        <tbody>
          {[
            ["Grille 8×8", "pads couleur des groupes (comme à l'écran) ; la LED montre la couleur, pleine si active"],
            ["Faders 1 à 8", "niveau de la colonne"],
            ["Fader 9", "master"],
            ["Boutons sous les pads", "mute de la colonne (LED allumée = coupée)"],
            ["Boutons de droite 1 et 2", "page précédente / suivante"],
            ["Bouton de droite 7", "remettre à zéro"],
            ["Bouton de droite 8", "noir (LED allumée = noir actif)"],
          ].map(([k, v]) => (
            <tr key={k} className="border-t border-border">
              <th scope="row" className="py-1.5 pr-4 text-left font-semibold whitespace-nowrap">
                {k}
              </th>
              <td className="py-1.5 text-text-muted">{v}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p className="max-w-prose text-xs text-text-muted">
        Correspondance écrite d'après la description publique du protocole : à confirmer avec le contrôleur branché. Un port MIDI
        ne peut être ouvert que par un seul logiciel : fermez MyStrow ou tout autre logiciel qui l'utilise.
      </p>
    </div>
  );
}
