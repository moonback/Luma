import { CircleCheck, CircleAlert, CircleX, FlaskConical, CircleDashed } from "lucide-react";

/**
 * Statut matériel : toujours icône + texte + couleur (jamais la couleur seule, WCAG 1.4.1).
 * « connected » n'est affiché que sur preuve venant de l'appareil (architecture.md § 8.4).
 */
export type LinkState = "connected" | "unconfirmed" | "disconnected" | "busy" | "off";

const look: Record<LinkState, { cls: string; Icon: typeof CircleCheck; text: string }> = {
  connected: { cls: "text-success border-success/60", Icon: CircleCheck, text: "Connecté" },
  unconfirmed: { cls: "text-warning border-warning/60", Icon: CircleAlert, text: "Envoi, non confirmé" },
  disconnected: { cls: "text-danger border-danger/60", Icon: CircleX, text: "Déconnecté" },
  busy: { cls: "text-danger border-danger/60", Icon: CircleX, text: "Port occupé" },
  off: { cls: "text-text-muted border-border", Icon: CircleDashed, text: "Désactivé" },
};

export function StatusPill({ state, device }: { state: LinkState; device: string }) {
  const { cls, Icon, text } = look[state];
  return (
    <span
      role="status"
      className={`inline-flex h-6 items-center gap-1.5 rounded-pill border bg-surface-2 px-2 text-xs font-medium ${cls}`}
    >
      <Icon size={14} aria-hidden />
      <span className="text-text">{device}</span>
      <span>{text}</span>
    </span>
  );
}

/** Badge permanent du mode simulation : non masquable tant que la simulation est la sortie. */
export function SimBadge() {
  return (
    <span
      role="status"
      aria-live="polite"
      className="inline-flex h-6 items-center gap-1.5 rounded-pill bg-sim px-2.5 text-xs font-bold tracking-wide text-on-sim uppercase"
    >
      <FlaskConical size={14} aria-hidden />
      Simulation, aucune sortie physique
    </span>
  );
}
