// Règle unique des raccourcis globaux (Espace, PageUp/PageDown, Ctrl+PageUp/PageDown…) :
// ils ne se déclenchent PAS quand le focus est dans un champ, un slider, la grille de pads,
// un menu ou un dialogue, car ces contrôles utilisent ces touches eux-mêmes.
const LOCAL_KEY_OWNERS =
  'input, textarea, select, [contenteditable="true"], [role="slider"], [role="grid"], [role="menu"], [role="dialog"], [role="alertdialog"], [role="listbox"], [role="tablist"]';

export function globalShortcutsAllowed(target: EventTarget | null): boolean {
  if (!(target instanceof Element)) return true;
  return target.closest(LOCAL_KEY_OWNERS) === null;
}

/** Échap renvoie le focus à la surface de jeu (élément marqué data-surface-home). */
export function focusSurfaceHome(): void {
  document.querySelector<HTMLElement>("[data-surface-home]")?.focus();
}
