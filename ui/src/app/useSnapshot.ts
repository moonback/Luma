import { useEffect, useState } from "react";
import type { EngineLink } from "../engine/link";
import type { Snapshot } from "../engine/types";

/** Dernier instantané du moteur (~30 Hz). null tant que le premier n'est pas arrivé. */
export function useSnapshot(link: EngineLink | null): Snapshot | null {
  const [snap, setSnap] = useState<Snapshot | null>(null);
  useEffect(() => {
    if (!link) return;
    return link.subscribe(setSnap);
  }, [link]);
  return snap;
}
