// Libellé lisible sur un remplissage dynamique (couleur DMX réelle) : contrast.py ne peut pas
// vérifier ces couleurs, la règle est donc appliquée à l'exécution.
const DARK = "#0b0d11";
const LIGHT = "#eef0f4";

function channel(c: number): number {
  const s = c / 255;
  return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
}

export function luminance(r: number, g: number, b: number): number {
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

export function parseHex(hex: string): [number, number, number] {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) throw new Error(`couleur invalide : ${hex}`);
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Choisit le libellé (sombre ou clair) qui contraste le plus avec le fond. */
export function labelOn(hex: string): string {
  const l = luminance(...parseHex(hex));
  const vsDark = (l + 0.05) / (luminance(...parseHex(DARK)) + 0.05);
  const vsLight = (luminance(...parseHex(LIGHT)) + 0.05) / (l + 0.05);
  return vsDark >= vsLight ? DARK : LIGHT;
}

/** Applique une intensité 0..1 à une couleur (aperçu du rendu réel du projecteur). */
export function dim(hex: string, level: number): string {
  const [r, g, b] = parseHex(hex);
  const k = Math.max(0, Math.min(1, level));
  const to = (v: number) => Math.round(v * k).toString(16).padStart(2, "0");
  return `#${to(r)}${to(g)}${to(b)}`;
}
