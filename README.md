# Luma : régie lumière DMX pour le live

Luma est un logiciel de bureau (Windows d'abord, macOS ensuite) pour piloter des projecteurs DMX en direct.
- Une surface de pads et de faders, des mémoires et des effets.
- Un patch avec bibliothèque de projecteurs (PAR, lyres, import QLC+).
- Une playlist audio, une timeline pour programmer la lumière d'un morceau et un REC Lumière.
- Une IA lumière par règles et un mode Live qui réagit au son.
- Des sorties Art-Net et USB-DMX, le contrôleur AKAI APC mini mk2.

Le projet reprend les **fonctionnalités** d'une régie du marché (étude dans `replica/recon.md`), mais c'est une **implémentation indépendante** :
- aucun code, aucune ressource, aucun texte, aucun logo ni nom de marque tiers n'est réutilisé ;
- toutes les valeurs visuelles sont originales (`replica/design/`).

> **État au 30 novembre 2026 : version de développement, pas encore prête pour un spectacle.**
> - Le moteur, le patch, la console, les mémoires, les effets, la playlist, la timeline et le mode Live fonctionnent et sont testés par logiciel.
> - **Aucune sortie DMX ni aucun contrôleur n'a encore été essayé avec du vrai matériel** (voir « Matériel » plus bas).
> - La timeline, le REC et le mode Live n'ont pas encore été essayés dans l'application de bureau avec un vrai morceau.

---

## Sommaire

1. [Ce qui fonctionne aujourd'hui](#ce-qui-fonctionne-aujourdhui)
2. [Matériel : testé ou non](#matériel--testé-ou-non)
3. [Installation et lancement](#installation-et-lancement)
4. [Prise en main](#prise-en-main)
5. [Architecture](#architecture)
6. [Structure du dépôt](#structure-du-dépôt)
7. [Fichiers et données](#fichiers-et-données)
8. [Tests et qualité](#tests-et-qualité)
9. [Garde-fous](#garde-fous)
10. [Limites connues](#limites-connues)
11. [Licences et dépendances](#licences-et-dépendances)
12. [Documentation du projet](#documentation-du-projet)

---

## Ce qui fonctionne aujourd'hui

| domaine | ce qui est disponible |
| --- | --- |
| **Moteur** | Calcule 4 univers × 512 canaux à 40 images/s, sur un thread dédié avec un minuteur haute précision (retard moyen mesuré ≈ 3 µs). Il est indépendant de l'interface : si elle gèle, la lumière continue. |
| **Fusion des sources** | Huit couches : valeurs par défaut, timeline, IA, manuel, mémoires, effets, flash, globaux. Couleur en LTP, intensité en HTP entre groupes et mémoires ; timeline, IA et manuel se départagent par ordre d'activation (une action manuelle prend la main jusqu'au bloc suivant). Master et Noir prioritaires. RGB → RGBW / RGBA, pan/tilt 16 bits. |
| **Patch** | Profils génériques (PAR, gradateur, lyre wash), « Mes projecteurs », import QLC+ `.qxf`, éditeur de profil, multi-modes, roue de couleurs, réglages lyre (inversions, swap, limites). Assistant de nouveau patch, patch de démonstration, multi-sélection, dupliquer, groupes A à H, annuler/rétablir, export/import `.lumapatch` et CSV. |
| **Console** | 8 colonnes × 8 pads, 8 faders, mutes, master, Noir, Remettre à zéro, 20 pages (changer de page ne change jamais la lumière). Bouton multifonction TAP / FLASH / FLASH KILL / PAGE +1. |
| **Mémoires** | REC mémoire sur un pad, mémoires partielles, interrupteur / flash / flash solo, fondus, fader et mute de colonne, renommer, couleur du pad, déplacer. |
| **Effets et lyres** | Éditeur à couches (formes, cibles, vitesse, amplitude, décalage, groupement, départ, deux couleurs), 8 effets d'usine restaurables, boutons E1–E8, effets exclusifs ou superposés, vitesse globale, TAP, pad XY avec symétrie, positions mémorisées. |
| **Playlist audio** | MP3, WAV, FLAC, AAC/M4A, OGG ; pauses fixes ou indéfinies, enchaînement automatique, volume par média et général, boucle, fondus, chemins relatifs au show et « Localiser ». Mode lumière par média : Manuel, IA ou Séquence. |
| **Timeline et REC Lumière** | Éditeur en canvas : pistes par groupe, par projecteur et d'effets ; forme d'onde, temps et sections sous les pistes. Blocs couleur, bicouleur, mémoire, position, effet, noir ; fondus instantanés, linéaires ou lissés. Déplacer, étirer, couper, copier/coller, verrouiller, mode peinture, aimant sur les temps, zoom jusqu'à la milliseconde, annuler/rétablir, tout au clavier. REC Lumière : le jeu en direct devient des blocs, passes « écraser » ou « ajouter ». Export/import `.lumaseq`, génération automatique d'une première séquence. |
| **Analyse audio et IA** | FFT par bandes (graves, médiums, aigus), RMS, onsets, BPM de 40 à 200, sections (calme, beat, montée, drop, pic). IA lumière par règles (pas d'apprentissage) : palette, nervosité, lyres au tempo, strobe auto, 6 effets DROP, plafond par groupe ; réglages généraux et par média. |
| **Mode Live** | Musical, Ambiance ou Manuel, sur le son de l'ordinateur (loopback WASAPI), une entrée micro/ligne ou un MIDI Clock. |
| **Plan de scène 2D** | Projecteurs colorés en temps réel, sélection (clic, rectangle, Ctrl+A, flèches), alignement et répartition. |
| **Sorties DMX** | Simulation, Art-Net 4 (recherche des nodes, 4 lignes aiguillables, miroir), ENTTEC DMX USB Pro, Open DMX (FTDI). Changement de sortie à chaud. |
| **Contrôleur MIDI** | Profil AKAI APC mini mk2 : pads, faders, mutes, pages, Noir, LED RGB. Détection au démarrage. |
| **Shows** | Fichier `.lumashow` (SQLite) : patch, mémoires, effets, positions, playlist, séquences, mode Live. Enregistrement atomique, sauvegarde automatique, **récupération après plantage**, confirmation avant de fermer un show non enregistré. |
| **Interface** | Thème sombre pour la salle noire, utilisable au clavier. Contrastes WCAG AA vérifiés. |

Le détail ligne par ligne (fait / partiel / à faire) est dans [`replica/features.csv`](replica/features.csv) :
- **43** fonctionnalités indispensables faites sur 79, **31** partielles, **5** à faire ;
- le plan pour le reste est dans [ROADMAP.md](ROADMAP.md).

---

## Matériel : testé ou non

Règle du projet : **aucun matériel n'est annoncé « fonctionnel » sans un essai réel.**

| matériel | implémenté | vérifié par logiciel | essayé sur matériel |
| --- | --- | --- | --- |
| Simulation | oui | oui | sans objet |
| Art-Net 4 (node réseau) | oui | paquets UDP réels en boucle locale | **non** |
| ENTTEC DMX USB Pro | oui | port série simulé | **non** |
| Open DMX (FTDI) | oui | port série simulé ; durée du break et du MAB **non mesurée** | **non** |
| AKAI APC mini mk2 | oui | tous les messages possibles simulés | **non** |
| Lyres (pan/tilt 16 bits, réglages) | oui | tests du moteur | **non** |
| Sortie audio (WASAPI) | oui | oui | **oui** : lecture réelle sur la sortie Realtek de la machine de développement |
| Son de l'ordinateur (loopback WASAPI) | oui | oui | **oui** : un son joué par Luma est recapturé (vérification V1, 30/11/2026) |
| Entrée micro / ligne | oui | liste des entrées | **non** |
| MIDI Clock (logiciel DJ, loopMIDI) | oui | impulsions simulées | **non** |

Ce que signifient les statuts affichés dans Luma :
- **Simulation** : badge permanent « Simulation, aucune sortie physique ».
- **Connecté** : seulement si l'appareil a répondu :
  - Art-Net : réponse ArtPollReply reçue depuis moins de 10 s ;
  - USB Pro : réponse à la demande de paramètres ;
  - APC : réponse à la requête d'identité MIDI.
- **Envoi, non confirmé** : Luma émet, mais l'appareil n'a rien répondu. C'est toujours le cas d'un Open DMX, qui ne peut pas répondre.
- Le DMX ne renvoie aucun accusé de réception. « Connecté » ne garantit pas que chaque projecteur reçoit le signal : vérifiez sur scène.

Pour les essais sur matériel, suivez la marche à suivre de [`replica/backend.md`](replica/backend.md#essais-sur-matériel-vous-seul-pouvez-les-faire). Fermez tout autre logiciel lumière avant de commencer.

---

## Installation et lancement

### Prérequis (Windows 10/11)

| outil | version testée | rôle |
| --- | --- | --- |
| Rust (toolchain MSVC) | 1.94 | moteur et application |
| Visual Studio 2022 Build Tools (C++) | 2022 | édition de liens Windows |
| WebView2 Runtime | 158 | rendu de l'interface (inclus dans Windows 11) |
| Node.js | 24 | outillage de l'interface |
| pnpm | 10 | dépendances de l'interface |

### Première installation

```powershell
pnpm --dir ui install
```

### Lancer en développement

Il faut deux terminaux, ouverts à la racine du dépôt.

1. Interface (Vite sur `127.0.0.1:1420`) :

```powershell
pnpm --dir ui dev
```

2. Application de bureau (la première compilation prend quelques minutes) :

```powershell
cargo run -p luma-app
```

### Aperçu de l'interface sans l'application (développement uniquement)

Ouvrir `http://127.0.0.1:1420` dans un navigateur affiche l'interface avec un **aperçu navigateur** :
- un moteur d'imitation, marqué « Aperçu » ;
- sans sorties, sans enregistrement de show, sans lecture audio ;
- un « Morceau de démonstration » à l'analyse synthétique pour essayer la timeline ;
- absent des builds de production.

La galerie des composants s'ouvre avec `http://127.0.0.1:1420/?galerie`.

### Construire l'interface pour la production

```powershell
pnpm --dir ui build
```

> L'installateur Windows (NSIS via le bundler Tauri) n'est pas encore produit. Voir [ROADMAP.md](ROADMAP.md), lot « Distribution ».

---

## Prise en main

1. **Patch** : « Démo » charge 20 projecteurs, ou l'assistant crée un patch groupe par groupe. On peut aussi ajouter un modèle (générique, « Mes projecteurs » ou `.qxf` importé) avec un nombre, un univers et un groupe. Faites glisser les projecteurs sur le plan pour les placer.
2. **Console** : touchez un pad couleur dans la colonne d'un groupe, puis montez son fader. Le plan de scène affiche le résultat. E1–E8 lancent les effets, le pad XY oriente les lyres.
3. **Mémoires** : réglez une ambiance, cliquez sur « REC mémoire », puis sur un pad d'une colonne « Mémoires » (colonnes 7 et 8 de la page 1, toutes les colonnes des pages 2 à 20). Un clic droit règle son comportement, son fondu, son nom et sa couleur.
4. **Effets** : l'écran Effets édite les couches et range les effets sur E1–E8.
5. **Playlist** : ajoutez vos fichiers audio (rangez-les à côté du show). Espace lance ou met en pause. La colonne « Lumière » choisit Manuel, IA ou Séquence pour chaque morceau.
6. **Timeline** : choisissez un morceau ; l'analyse dessine la forme d'onde, les temps et les sections.
   - Prenez un élément dans la bibliothèque, puis cliquez sur une piste, peignez (P) ou appuyez sur Entrée au curseur.
   - « Générer… » propose une première séquence ; Ctrl+Z la retire.
   - **REC** : lancez la lecture, armez des groupes, jouez en direct ; vos pads, faders et effets deviennent des blocs.
   - Enregistrer une séquence passe le morceau en mode « Séquence » : elle se joue à chaque lecture.
7. **Live** : choisissez une source (son de l'ordinateur, entrée, MIDI Clock), « Écouter », puis le mode Musical ou Ambiance. Les curseurs de droite plafonnent l'IA par groupe.
8. **Sortie** : onglets Simulation, Art-Net, USB-DMX et Contrôleur MIDI. Rien de physique ne s'ouvre sans un clic sur « Connecter » ou « Rechercher ».
9. **Enregistrer** : `Ctrl+S`. Les autres raccourcis :
   - `Ctrl+Maj+S` : Enregistrer sous ;
   - `Ctrl+O` : Ouvrir ;
   - `Ctrl+N` : Nouveau ;
   - `PageUp` / `PageDown` : changer de page de la surface.

### Raccourcis de la timeline (canvas sélectionné)

| touche | action |
| --- | --- |
| ← / → | déplacer le bloc de 100 ms (Alt : 1 ms ; Maj : étirer) ; sans sélection, déplacer le curseur |
| ↑ / ↓ | piste active |
| Ctrl+← / Ctrl+→ | bloc précédent / suivant |
| Entrée | poser l'élément choisi au curseur |
| S / L / P | couper au curseur / verrouiller / mode peinture |
| Suppr | supprimer |
| Ctrl+C / Ctrl+V | copier / coller au curseur |
| Ctrl+Z / Ctrl+Y | annuler / rétablir |
| + / − , Ctrl+molette | zoom |
| Espace | lecture / pause |

### Correspondance de l'APC mini mk2

| commande | action |
| --- | --- |
| Grille 8×8 | pads de la console (même disposition qu'à l'écran) |
| Faders 1 à 8 | niveau des colonnes |
| Fader 9 | master |
| Boutons sous les pads | mute de colonne |
| Boutons de droite 1 et 2 | page précédente / suivante |
| Bouton de droite 7 | Remettre à zéro |
| Bouton de droite 8 | Noir |

Cette correspondance a été écrite d'après la description publique du protocole. Elle reste **à confirmer avec le contrôleur branché**.

---

## Architecture

```
 Interface (React 19 + TypeScript, WebView2)
      │ commandes (invoke)          ▲ instantanés 30 Hz (Channel)
      ▼                             │
 luma-app (Tauri 2) ── show, playlist, séquences, analyse, Live, MIDI, sorties
      │
      ▼ une seule file de commandes (souris, clavier, MIDI, mesures audio…)
 luma-engine ── tick 40 Hz : fusion des 8 couches → trame 4 × 512
      │   ▲ horloge maître : position du lecteur (atomique, lue avant chaque tick)
      ▼   │
 luma-audio (lecture, analyse, capture)   luma-dmx (Simulation / Art-Net / USB Pro / Open DMX)
 luma-midi (APC, MIDI Clock)              luma-store (fichier .lumashow SQLite)
 luma-model (types partagés)
```

**Principes** (détail dans [`replica/architecture.md`](replica/architecture.md)) :
- **Le moteur ne dépend jamais de l'interface.** Si elle gèle, la trame DMX continue de partir (c'est testé).
- **Le fil audio ne bloque jamais** : il publie sa position sans verrou, la capture ne fait que copier vers une file.
- **Une seule entrée de commandes** pour toutes les sources.
- **Un moteur déterministe** : la même suite de commandes et la même horloge produisent les mêmes trames (IA comprise).
- **L'honnêteté matérielle** : pas de « connecté » sans preuve.

**Pile technique** :
- Tauri 2, Rust (édition 2024), React 19, Vite, Tailwind CSS 4, Radix UI, Lucide ;
- SQLite via `rusqlite`, `midir`, `serialport`, `socket2`, `symphonia`, `cpal`, `rustfft`.

---

## Structure du dépôt

```
Luma/
├─ Cargo.toml              workspace Rust
├─ crates/
│  ├─ luma-model/          types : projecteurs, patch, mémoires, effets, playlist, séquences, réglages IA
│  ├─ luma-engine/         commandes, fusion des couches, timeline.rs (couche 2, REC), ai.rs (couche 3), runtime
│  ├─ luma-audio/          lecture (symphonia + cpal), analysis.rs (FFT, BPM, sections), capture.rs (loopback, entrées)
│  ├─ luma-dmx/            sorties : Simulation, artnet.rs, usb.rs (USB Pro, Open DMX)
│  ├─ luma-midi/           ports MIDI, profil APC mini mk2 (apc.rs), MIDI Clock (clock.rs)
│  ├─ luma-store/          fichier de show SQLite (schéma : replica/schema.sql)
│  └─ luma-app/            application Tauri : show, bibliothèque, playlist (media.rs), timeline.rs, Live
├─ ui/
│  ├─ scripts/tokens.mjs   génère src/styles/tokens.css depuis replica/design/tokens.json
│  └─ src/
│     ├─ app/              écrans : Console, Patch, Effets, Playlist, Timeline, Live, Sortie, MIDI, plan 2D
│     ├─ components/       primitives : boutons, pads, faders, menus, dialogues…
│     ├─ engine/           lien vers le moteur (Tauri) + aperçu navigateur (dev)
│     └─ gallery/          galerie des composants (dev, ?galerie)
└─ replica/                étude, architecture, design, matrice des fonctionnalités, journaux
```

---

## Fichiers et données

| fichier | emplacement | contenu |
| --- | --- | --- |
| `*.lumashow` | choisi par l'utilisateur | un show complet (SQLite) : patch, groupes, mémoires, effets, positions, playlist, séquences, mode Live. Les médias restent des fichiers à part, retrouvés par chemin relatif au show. |
| `*.lumapatch` | choisi par l'utilisateur | un patch, partageable entre shows (JSON) |
| `*.lumaseq` | choisi par l'utilisateur | une séquence de timeline, partageable entre shows (JSON, revérifiée à l'import) |
| bibliothèque « Mes projecteurs » | `%APPDATA%\Luma\library\` | un profil JSON par projecteur importé ou créé |
| `settings.json` | `%APPDATA%\Luma\` | réglages machine : dernière configuration Art-Net, dernier port USB |
| `current.lumashow` + `current.json` | `%LOCALAPPDATA%\Luma\recovery\` | copie de secours du show non enregistré |

- **Enregistrement atomique** : `VACUUM INTO` vers un fichier temporaire, `fsync`, puis renommage. Un show n'est jamais à moitié écrit.
- **Sauvegarde automatique** : après chaque modification et toutes les 30 s.
- **Analyse audio** : calculée à l'ouverture de la timeline ou d'un morceau en mode IA, gardée en mémoire pendant la session.
- **Aucune donnée ne quitte l'ordinateur** : pas de compte, pas de télémétrie.

---

## Tests et qualité

```powershell
cargo test --workspace
```

```powershell
pnpm --dir ui build
```

**Au 30/11/2026 : 158 tests Rust, 0 échec.** Clippy : aucun avertissement dans le code des derniers lots (8 anciens restent). Le build de l'interface (`tsc --noEmit` + Vite) passe.

| crate | tests | ce qui est couvert |
| --- | --- | --- |
| luma-model | 7 | bornes DMX, chevauchements, couleurs, profils |
| luma-engine | 64 | règles de fusion (dont `rec_gap_keeps_manual`, `black_block_forces_dark`, `manual_override_returns_to_timeline`, `fade_restarts_from_reached_state`, `ai_group_cap`), mémoires, effets, lyres, flash, timeline, REC, IA, déterminisme, survie au gel de l'interface |
| luma-audio | 10 (+1 manuel) | décodage, deck, horloge partagée, BPM et temps sur pistes de clics, bandes, sections, analyse en continu ; l'essai loopback se lance à la main (il joue un son) |
| luma-dmx | 12 | paquets Art-Net, envoi et réception UDP en boucle locale, miroir, trames USB Pro et Open DMX, statuts honnêtes |
| luma-midi | 10 | correspondance APC complète, LED, identification, MIDI Clock |
| luma-store | 12 | enregistrement atomique, réouverture, fichiers invalides, mémoires, effets, playlist, séquences qui survivent aux modifications de la playlist |
| luma-app | 43 | parcours patch → jeu → enregistrement → réouverture, bibliothèque, playlist, séquence jouée avec son média, REC de bout en bout, IA par média, import `.lumaseq`, plantage simulé et récupération |

Essai réel manuel du loopback (joue 1,5 s d'un son faible) :

```powershell
cargo test -p luma-audio -- --ignored loopback
```

**Autres contrôles** :
- contraste des couleurs : `replica/design/tokens.json`, 39 paires, 0 échec AA ;
- `pnpm audit --prod` : aucune vulnérabilité connue.

---

## Garde-fous

- **Démarrage en Simulation** : aucun socket réseau ni port COM n'est ouvert sans action de l'utilisateur. Aucune capture audio ne démarre sans « Écouter ».
- **Ports série** : Luma refuse d'envoyer du DMX sur un port qui n'est pas une puce FTDI. Exemple : COM3 sur la machine de développement est un port Intel AMT.
- **Configurations invalides** : elles sont refusées **avant** toute ouverture, et la sortie en cours reste active.
- **Fichiers importés** (`.qxf`, `.lumapatch`, `.lumaseq`) : tout est revérifié ; les références absentes du show sont écartées et signalées.
- **Erreurs matérielles** : toujours visibles (statut, message, notification persistante), jamais silencieuses.
- **Tests réseau** : ils restent sur `127.0.0.1` et ne diffusent rien sur les réseaux de la machine.
- **Récupération après plantage** : choix explicite, et aucune nouvelle copie n'écrase l'ancienne avant décision.

---

## Limites connues

- **Matériel** : aucune sortie DMX, aucune lyre, aucun contrôleur ni micro réel essayé (lot 6).
- **Timeline et Live** : pas encore essayés dans l'application de bureau avec un vrai morceau. BPM et sections n'ont été validés que sur des signaux synthétiques ; les seuils devront être réglés.
- **Timeline** : le retour à la séquence après un override est instantané (pas de fondu) ; on choisit un élément de la bibliothèque puis on clique, sans glisser depuis la liste ; les mémoires ne sont pas enregistrées par le REC.
- **Analyse audio** : recalculée à chaque session (pas encore mise en cache dans le show).
- **Pas encore construits** : vidéo, moniteur et testeur DMX, plan 3D, intégrations (API, OBS), onglets détaillés du Live, cues multiples.
- **Bibliothèque** : pas encore d'Open Fixture Library ni de bibliothèque QLC+ embarquée.
- **Disposition de la surface fixe** : page 1 = groupes puis mémoires ; pages 2 à 20 = mémoires.
- **Aiguillage Art-Net** : il est mémorisé par machine, pas encore dans le show.
- **Types TypeScript** : écrits à la main, pas encore générés depuis Rust.
- **Pas d'installateur**, et pas de version macOS.

La dette technique complète est dans [`replica/build-log.md`](replica/build-log.md) et [ROADMAP.md](ROADMAP.md).

---

## Licences et dépendances

- **Code de Luma** : propriétaire (`UNLICENSED` dans `Cargo.toml`) tant qu'aucune licence n'est choisie.
- **Dépendances** : aucune n'est sous GPL (l'analyse audio est écrite pour Luma, sans aubio).
  - `serialport` et `symphonia` sont sous MPL-2.0 : seuls leurs propres fichiers, s'ils étaient modifiés, devraient être publiés.
  - `cpal` (Apache-2.0), `rustfft` (MIT ou Apache-2.0), `midir` (MIT) ; les autres crates et paquets sont sous MIT, Apache-2.0, ISC ou équivalents.
- **Polices** : Inter et JetBrains Mono (SIL Open Font License), intégrées hors ligne.
- **Icônes** : Lucide (ISC).
- **Prévu** :
  - bibliothèque de projecteurs Open Fixture Library (CC0) et QLC+ (Apache-2.0), avec attribution ;
  - pilote FTDI D2XX, dont la licence de redistribution reste à vérifier (V5).
- Les mentions de licences dans « À propos » restent à ajouter.

---

## Documentation du projet

| document | contenu |
| --- | --- |
| [ROADMAP.md](ROADMAP.md) | lots livrés et restants, ordre, critères de fin, essais matériels, dette technique |
| [replica/recon.md](replica/recon.md) | étude fonctionnelle de la régie de référence (écrans, parcours, modèle de données) |
| [replica/features.csv](replica/features.csv) | 185 fonctionnalités avec leur état (`yes`, `partial`, `no`, `skip`) |
| [replica/architecture.md](replica/architecture.md) | pile, modules, échanges interface ↔ moteur, règles de fusion, stockage, protocoles |
| [replica/schema.sql](replica/schema.sql) | schéma du fichier de show |
| [replica/design/](replica/design/) | jetons, composants, captures de la galerie |
| [replica/backend.md](replica/backend.md) | sorties DMX, MIDI, garde-fous, marche à suivre des essais matériels |
| [replica/build-log.md](replica/build-log.md) | journal de construction lot par lot |
| [replica/clone-screens/](replica/clone-screens/) | captures de Luma |
