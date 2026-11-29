# Composants de Luma

Ce document a été rédigé le 2026-11-29. Il s'appuie sur trois sources : `recon.md` §5, `architecture.md` et `tokens.json`. Le code des composants est dans `ui/src/components/`. La galerie de développement est dans `ui/src/gallery/Gallery.tsx` (lancer `pnpm --dir ui dev`). Les captures sont dans `replica/design/gallery/`.

## Origine des valeurs (honnêteté)

- **Aucune mesure n'a été faite sur l'application d'origine.** La séance de captures n'a pas eu lieu, donc `replica/screens/` est vide.
- La structure et la densité sont **déduites** de la lecture du manuel public et de ses images, consultées en basse résolution et non téléchargées.
- **Toutes les valeurs sont originales** : couleurs, tailles, rayons et textes.
- **Exclus volontairement** :
  - l'accent cyan et le cadre de sélection jaune de l'original ;
  - ses noms de modes et ses formulations d'options.
- Les termes génériques de console sont gardés : GO, TAP, FLASH, Noir/Blackout, REC, Mute.
- **À revoir dans replica-brand :** la fenêtre principale à trois colonnes (pads | playlist | plan) est fonctionnelle, mais proche de l'original. C'est un point à différencier avant tout lancement.

## Règles transversales

1. **Remplissage = vérité.**
   - Le fond d'un pad, d'un projecteur sur le plan ou d'un bloc de timeline est la couleur DMX réelle. Ce n'est jamais un jeton.
   - Les états passent par l'anneau, le liseré ou les pointillés.
   - Le libellé posé sur une couleur dynamique est choisi à l'exécution (`labelOn()` dans `lib/color.ts`, le plus contrasté entre sombre et clair), car `contrast.py` ne peut pas vérifier ces couleurs.
2. **Sorties instantanées.**
   - Les pads, LED, faders, Mute, REC, Noir et la sortie DMX changent d'état sans transition.
   - Seuls le survol, les menus et les dialogues s'animent (classe `.anim`, 80 ms).
   - `prefers-reduced-motion` coupe toute animation.
3. **Statut = icône + texte + couleur.** Jamais la couleur seule (WCAG 1.4.1, daltonisme rouge/vert).
4. **Salle noire.**
   - Pas de blanc pur en texte (`text` = #e4e7ec).
   - Pas de grande surface claire.
   - Les seules grandes zones claires sont les couleurs de sortie elles-mêmes.
5. **Chiffres en `tabular`** (JetBrains Mono, chiffres tabulaires) : valeurs DMX, timecode, BPM, %.
6. **Taille minimale.**
   - Texte : 12 px pour tout ce qui sert pendant un show.
   - Pad : 44 px (réutilisé sur tablette).
   - Curseur de fader : 32 px.
   - Toute autre cible : 24 px (WCAG 2.5.8).
7. **Contraste 3:1 des contrôles.**
   - Les contours de champs, la piste de fader, le contour d'un pad vide et l'anneau de focus utilisent `border-input` (≥ 3,4:1) ou `focus` (≥ 6,8:1).
   - `border` est réservé aux séparateurs décoratifs.
8. **Raccourcis globaux.**
   - Concernés : Espace (lecture), PageUp/PageDown (média), Ctrl+PageUp/PageDown (page), et les autres raccourcis configurables.
   - Ils ne se déclenchent pas quand le focus est dans un champ, un slider, la grille de pads, un menu, une liste, des onglets ou un dialogue.
   - Échap renvoie le focus à la surface de jeu (`[data-surface-home]`).
   - L'implémentation est dans `lib/shortcuts.ts` (`globalShortcutsAllowed`) et a été testée dans la galerie.
9. **DOM ou canvas.**
   - **En DOM accessible** : la grille de pads (64 éléments) et les faders (9). Les mises à jour à chaque image passent par des variables CSS écrites via `ref`, sans re-render React.
   - **En canvas** : le plan 2D, la timeline, la forme d'onde et la 3D, dont le nombre d'éléments n'est pas borné.

## Primitives construites

```
Button
  variantes  primary, secondary, ghost, danger
  tailles    sm 24px, md 32px, lg 40px
  états      défaut, survol, actif, focus-visible (anneau focus 2px), désactivé (opacité 45 %), chargement (spinner + aria-busy, libellé conservé)
  jetons     accent / on-accent, surface-3 + border-input, danger / on-danger, radius sm, texte xs–base / 600
  a11y       vrai <button type=button>
  utilisé    partout (S02, S09, S19, S32, dialogues…)

IconButton
  tailles    24 / 32 / 40 px (carré)
  a11y       label obligatoire → aria-label + title (infobulle native)
  utilisé    barres d'outils, transport, pagineur

Toggle (bouton à deux états)
  tons       accent, danger (REC, Mute, Noir), warning, success
  états      relâché (surface-3, texte atténué), enfoncé (fond plein du ton) ; changement instantané
  a11y       aria-pressed
  utilisé    Mute de colonne, REC mémoire, Noir, E1–E8, superposition d'effets, Sortie live

Pad
  variantes  couleur (fond = couleur DMX), mémoire, FX, position, vide
  états      repos ; actif (contour 2px `selection`) ; maintenu/flash (contour 3px `accent`) ; momentané (bordure en pointillés) ; vide (pointillés `border-input`, sans fond)
  taille     ≥ 44 × 44 px
  libellé    texte xs/600, couleur choisie par labelOn(fond)
  a11y       role=gridcell, aria-pressed, aria-label « Colonne c, ligne r : nom » ; Entrée/Espace = appui, relâchement géré (flash)
  pointeur   pointerdown = appui (capture du pointeur), pointerup/cancel = relâchement
  utilisé    S01, S23, télécommande tablette

PadGrid
  a11y       role=grid, rangées role=row, focus itinérant (un seul tabIndex=0) ; flèches, Début/Fin de ligne
  utilisé    S01 (8×8 + pages), S23

Fader
  plage      0–100, entier
  clavier    ↑/→ +1, ↓/← −1, Maj ×10, PageUp/PageDown ±10, Début 100, Fin 0
  pointeur   valeur absolue à la position (glisser), touch-action none
  états      normal ; coupé (valeur affichée « MUTE » en danger, remplissage danger/50) ; focus
  tons       accent (groupes), text (master)
  a11y       role=slider, aria-orientation=vertical, aria-valuenow/text (« 80 %, coupé »)
  utilisé    S01 (8 + master), S19 (amplitude), S37

Pager
  ◀ x/20 ▶ ; bornes désactivées ; aria-live sur le compteur. Changer de page ne change jamais la lumière.
  utilisé    S01, S23

StatusPill
  états      connecté (success + coche), envoi non confirmé (warning + !), déconnecté / port occupé (danger + ×), désactivé (muted + cercle pointillé)
  règle      « Connecté » seulement sur preuve de l'appareil (architecture.md §8.4)
  a11y       role=status, icône aria-hidden, texte toujours présent
  utilisé    barre d'état, S02–S04, S24, S27

SimBadge
  Fond `sim` (fuchsia), texte on-sim, icône éprouvette, « Simulation, aucune sortie physique »
  règle      toujours visible et non masquable tant que la simulation est la sortie
  a11y       role=status aria-live=polite
  utilisé    barre de titre de S01, S02

NumberField
  saisie libre (virgule acceptée), validation au blur/Entrée, bornes min/max
  ↑/↓ et molette (quand focus) = pas, Maj ×10
  états      normal, focus, invalide (bordure danger + message relié par aria-describedby, aria-invalid)
  utilisé    S09 (adresse, univers), S18 (X/Y/Z), S19 (VIT/AMP/DÉC…), S21

Select
  <select> natif stylé (clavier et lecteur d'écran du système)
  utilisé    S02/S03 (interface, port COM), S09 (mode), S37 (source audio)

Menu / ContextMenu (Radix)
  panneau surface-2 + ombre pop ; entrées 28px ; séparateur ; entrée « danger » ; raccourci affiché en tabular
  clavier    flèches, Entrée, Échap, saisie de la première lettre ; menu contextuel aussi par Maj+F10 / touche Menu
  utilisé    barre de menus, S20 (pad mémoire), S31 (média), S33 (bloc)

ConfirmDialog (Radix AlertDialog)
  focus initial sur « Annuler » ; Échap = annuler ; focus piégé puis rendu
  bouton de confirmation danger par défaut
  utilisé    coupure DMX, effacer, fermer sans enregistrer, écraser un cue

Tabs (Radix)
  onglets en capitales xs/600, indicateur accent 2px ; flèches gauche/droite entre onglets
  utilisé    S02/S03, S25, S37 (Live), S19

Toast (ToastProvider / useToast)
  tons       info, success, warning (disparaissent après 3,5 s), error (reste jusqu'à « Fermer »)
  a11y       info/success/warning dans aria-live=polite ; error dans role=alert
  règle      une panne matérielle ne disparaît jamais toute seule
  utilisé    « Mémoire 1.3 enregistrée », erreurs de sortie, enregistrement du show

Meter
  barre verticale, niveau écrit en variable CSS via ref (pas de re-render par image) ; success, danger au-delà du seuil de crête
  a11y       role=meter + aria-valuenow
  utilisé    vu-mètre master (S01), entrée du mode réactif (S37)

Transport
  titre ; temps écoulé (tabular) / restant ; barre de position (input range) ; précédent, lecture/pause (rond, primary), suivant
  a11y       chaque bouton a un label ; la barre a « Position dans le média »
  utilisé    S01, S32
```

## Spécifiés, construits en phase build (canvas ou WebGL)

```
Plan 2D (S01, S09 onglet plan, S15, S19, S32)
  canvas 2D alimenté par le flux `frame` ; projecteur = disque rempli de sa couleur × intensité ;
  sélection = anneau `selection` 2px ; lyre = petit trait d'orientation ; barre = cellules pixel
  a11y : liste des projecteurs en DOM parallèle (aria) pour sélectionner au clavier ; flèches = projecteur suivant
  interactions : clic, rectangle, Ctrl+A, Maj+glisser = aimantation, molette = zoom, 0 = tout voir

Timeline (S32)
  canvas : règle temporelle (ms), pistes (groupe, projecteur, effet, séquence), blocs remplis de leur couleur réelle
  bloc sélectionné = contour `selection` ; verrouillé = cadenas + hachures ; fondus = rampes dessinées
  forme d'onde (min/max) sous les pistes, beats en traits `text-muted`, tête de lecture `accent`
  clavier : Espace lecture, C couper, Suppr, Ctrl+Z/Y, Maj+molette zoom ; la sélection de blocs est exposée en DOM (aria-live)

Forme d'onde / vu-mètres larges (S32, S37) : canvas, couleurs `text-muted` / `accent`

Viewport 3D (S17) : three.js ; panneau d'options DOM (vue, qualité, ambiance) avec les primitives ci-dessus
```

## Disposition de la fenêtre principale (S01), à valider avec replica-brand

```
┌ barre de titre 36px : menus · nom du show · SimBadge / StatusPill(s) · horloge ─────────────┐
│ colonne surface 432px     │ colonne centrale (flex)             │ colonne droite 380px       │
│ Pager · REC · Effacer     │ playlist (liste, mode par média)    │ plan 2D (canvas)           │
│ PadGrid 8×8               │                                     │ couleur / intensité        │
│ Mute ×8                   │ Transport                           │ aperçu effet / vidéo       │
│ Faders ×8 + master        │                                     │ E1–E8                      │
└ barre d'état 26px : sorties, MIDI, BPM, charge du moteur ───────────────────────────────────┘
min. 1280×720 ; panneaux séparés de 4px (fond `bg` visible entre les `surface`)
```

## Vérifications effectuées

- **`contrast.py`** : 39 paires de couleurs vérifiées, **0 échec AA**.
- **`pnpm build`** : la génération des jetons, `tsc --noEmit` et le build Vite passent sans erreur.
- **Galerie à 1280×720 et en largeur tablette (768)** : aucune erreur dans la console. Captures : `gallery/primitives-1280x720.jpg` et `gallery/primitives-tablette.jpg`.
- **Clavier** (testé dans le navigateur intégré) :
  - grille : un seul pad accessible par Tab, les flèches déplacent le focus ;
  - fader : 80 → 81 (↑) → 71 (PageDown) → 0 (Fin) → 100 (Début) ;
  - Espace est gardé par la grille, mais déclenche lecture/pause hors des contrôles ;
  - Échap ramène le focus à la surface.
- **Non vérifié** :
  - lecteur d'écran réel (NVDA) ;
  - écran tactile réel ;
  - rendu dans WebView2 via Tauri : la galerie a été testée dans le navigateur intégré, et Tauri n'est pas encore installé.
