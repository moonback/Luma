# Luma : régie lumière DMX pour le live

Luma est un logiciel de bureau (Windows d'abord, macOS ensuite) pour piloter des projecteurs DMX en direct.
- Une surface de pads et de faders.
- Des mémoires.
- Un plan de scène.
- Des sorties Art-Net et USB-DMX.
- Le contrôleur AKAI APC mini mk2.

Le projet reprend les **fonctionnalités** d'une régie du marché (étude dans `replica/recon.md`), mais c'est une **implémentation indépendante** :
- aucun code, aucune ressource, aucun texte, aucun logo ni nom de marque tiers n'est réutilisé ;
- toutes les valeurs visuelles sont originales (`replica/design/`).

> **État au 29 novembre 2026 : version de développement, pas encore prête pour un spectacle.**
> - Le moteur, le patch, la console, les mémoires et les sorties fonctionnent et sont testés par logiciel.
> - **Aucune sortie matérielle n'a encore été essayée avec du vrai matériel** (voir « Matériel » plus bas).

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
| **Fusion des sources** | Couleur : la dernière posée l'emporte (LTP). Intensité : la plus haute l'emporte (HTP). Puis master et noir prioritaire. Mémoires partielles. Conversion RGB vers RGBW. |
| **Patch** | Ajout de PAR génériques par lot (RGB, Dimmer + RGB, RGBW, gradateur), univers 1 à 4, adresse automatique, alerte de chevauchement, groupes A à F, suppression, placement sur le plan par glisser-déposer. |
| **Console** | 8 colonnes × 8 pads, 8 faders, mutes, master, Noir, Remettre à zéro, 20 pages. Changer de page ne change jamais la lumière. |
| **Mémoires** | REC mémoire sur un pad. Mémoires partielles (seuls les projecteurs allumés y entrent). Trois comportements : interrupteur exclusif par colonne, flash, flash solo. Fondus de 0, 1 ou 3 s. Fader et mute par colonne. |
| **Plan de scène 2D** | Projecteurs colorés en temps réel (couleur × intensité, halo). Lointain en haut, face en bas. |
| **Sorties DMX** | Simulation, Art-Net 4 (recherche des nodes, 4 lignes aiguillables, miroir), ENTTEC DMX USB Pro, Open DMX (FTDI). Changement de sortie à chaud. |
| **Contrôleur MIDI** | Profil AKAI APC mini mk2 : pads, faders, mutes, pages, Noir, LED RGB. Détection au démarrage. |
| **Shows** | Fichier `.lumashow` (SQLite), enregistré de façon atomique. Sauvegarde automatique et **récupération après plantage**. Confirmation avant de fermer un show non enregistré. |
| **Interface** | Thème sombre pour la salle noire, utilisable au clavier (grille, faders, raccourcis). Contrastes WCAG AA vérifiés. |

Le détail ligne par ligne (fait / partiel / à faire) est dans [`replica/features.csv`](replica/features.csv) :
- **11** fonctionnalités indispensables faites sur 79, **23** partielles ;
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
- un moteur d'imitation, marqué « Aperçu navigateur (dev) » ;
- sans sorties, sans enregistrement de show ;
- absent des builds de production.

La galerie des composants s'ouvre avec `http://127.0.0.1:1420/?galerie`.

### Construire l'interface pour la production

```powershell
pnpm --dir ui build
```

> L'installateur Windows (NSIS via le bundler Tauri) n'est pas encore produit. Voir [ROADMAP.md](ROADMAP.md), lot « Distribution ».

---

## Prise en main

1. **Patch** : choisissez un modèle, un nombre, un univers et un groupe, puis cliquez sur « Ajouter ». Les adresses s'enchaînent automatiquement. Faites glisser les projecteurs sur le plan pour les placer.
2. **Console** : touchez un pad couleur dans la colonne d'un groupe, puis montez son fader. Le plan de scène affiche le résultat.
3. **Mémoires** : réglez une ambiance, cliquez sur « REC mémoire », puis sur un pad d'une colonne « Mémoires » :
   - colonnes 7 et 8 de la page 1 ;
   - toutes les colonnes des pages 2 à 20.

   Un clic droit sur une mémoire règle son comportement et son fondu, ou l'efface.
4. **Sortie** : onglets Simulation, Art-Net, USB-DMX et Contrôleur MIDI. Rien de physique ne s'ouvre sans un clic sur « Connecter » ou « Rechercher ».
5. **Enregistrer** : `Ctrl+S`. Les autres raccourcis :
   - `Ctrl+Maj+S` : Enregistrer sous ;
   - `Ctrl+O` : Ouvrir ;
   - `Ctrl+N` : Nouveau ;
   - `Ctrl+PageUp` / `Ctrl+PageDown` : changer de page.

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
 luma-app (Tauri 2) ── show, réglages, récupération, MIDI, sorties
      │
      ▼ une seule file de commandes (souris, clavier, MIDI…)
 luma-engine ── tick 40 Hz : fusion des sources → trame 4 × 512
      │                     │
      ▼                     ▼
 luma-dmx (Simulation / Art-Net / USB Pro / Open DMX)   luma-midi (APC : entrées → commandes, LED ← état)
 luma-store (fichier .lumashow SQLite)                  luma-model (types partagés)
```

**Principes** (détail dans [`replica/architecture.md`](replica/architecture.md)) :
- **Le moteur ne dépend jamais de l'interface.** Si elle gèle, la trame DMX continue de partir (c'est testé).
- **Une seule entrée de commandes** pour toutes les sources.
- **Un moteur déterministe** : la même suite de commandes produit les mêmes trames.
- **L'honnêteté matérielle** : pas de « connecté » sans preuve.

**Pile technique** :
- Tauri 2, Rust (édition 2024), React 19, Vite, Tailwind CSS 4, Radix UI, Lucide ;
- SQLite via `rusqlite`, `midir`, `serialport`, `socket2`.

---

## Structure du dépôt

```
Luma/
├─ Cargo.toml              workspace Rust
├─ crates/
│  ├─ luma-model/          types : projecteurs, profils, groupes, patch, mémoires, trame DMX
│  ├─ luma-engine/         commandes, fusion des couches, runtime temps réel
│  ├─ luma-dmx/            sorties : Simulation, artnet.rs, usb.rs (USB Pro, Open DMX)
│  ├─ luma-midi/           ports MIDI, profil APC mini mk2 (apc.rs)
│  ├─ luma-store/          fichier de show SQLite (schéma : replica/schema.sql)
│  └─ luma-app/            application Tauri : commandes, réglages, récupération
├─ ui/
│  ├─ scripts/tokens.mjs   génère src/styles/tokens.css depuis replica/design/tokens.json
│  └─ src/
│     ├─ app/              écrans : Console, Patch, Sortie, MIDI, plan 2D
│     ├─ components/       primitives : boutons, pads, faders, menus, dialogues…
│     ├─ engine/           lien vers le moteur (Tauri) + aperçu navigateur (dev)
│     └─ gallery/          galerie des composants (dev, ?galerie)
└─ replica/                étude, architecture, design, matrice des fonctionnalités, journaux
```

---

## Fichiers et données

| fichier | emplacement | contenu |
| --- | --- | --- |
| `*.lumashow` | choisi par l'utilisateur | un show complet (SQLite, sans fichiers annexes) : patch, groupes, mémoires. Se copie tel quel sur une autre machine. |
| `settings.json` | `%APPDATA%\Luma\` | réglages machine : dernière configuration Art-Net, dernier port USB |
| `current.lumashow` + `current.json` | `%LOCALAPPDATA%\Luma\recovery\` | copie de secours du show non enregistré |

- **Enregistrement atomique** : `VACUUM INTO` vers un fichier temporaire, `fsync`, puis renommage. Un show n'est jamais à moitié écrit.
- **Sauvegarde automatique** : après chaque modification et toutes les 30 s.
- **Aucune donnée ne quitte l'ordinateur** : pas de compte, pas de télémétrie.

---

## Tests et qualité

```powershell
cargo test --workspace
```

```powershell
pnpm --dir ui build
```

**Au 29/11/2026 : 74 tests Rust, 0 échec, 0 avertissement de compilation.** Le build de l'interface (`tsc --noEmit` + Vite) passe.

| crate | tests | ce qui est couvert |
| --- | --- | --- |
| luma-model | 3 | bornes DMX, chevauchements, couleurs |
| luma-engine | 27 | règles de fusion, mémoires (flash, solo, fondus), pages, déterminisme, survie au gel de l'interface, changement de sortie à chaud |
| luma-dmx | 12 | paquets Art-Net, envoi et réception UDP en boucle locale, miroir, trames USB Pro et Open DMX, statuts honnêtes |
| luma-midi | 9 | correspondance APC complète, LED, identification |
| luma-store | 9 | enregistrement atomique, réouverture, fichiers invalides, mémoires, copie de secours |
| luma-app | 14 | parcours complet patch → jeu → enregistrement → réouverture, mémoires, plantage simulé et récupération, refus des ports non DMX |

**Autres contrôles** :
- contraste des couleurs : `replica/design/tokens.json`, 39 paires, 0 échec AA ;
- `pnpm audit --prod` : aucune vulnérabilité connue.

---

## Garde-fous

- **Démarrage en Simulation** : aucun socket réseau ni port COM n'est ouvert sans action de l'utilisateur.
- **Ports série** : Luma refuse d'envoyer du DMX sur un port qui n'est pas une puce FTDI. Exemple : COM3 sur la machine de développement est un port Intel AMT.
- **Configurations invalides** : elles sont refusées **avant** toute ouverture, et la sortie en cours reste active.
- **Erreurs matérielles** : toujours visibles (statut, message, notification persistante), jamais silencieuses.
- **Tests réseau** : ils restent sur `127.0.0.1` et ne diffusent rien sur les réseaux de la machine.
- **Récupération après plantage** : choix explicite, et aucune nouvelle copie n'écrase l'ancienne avant décision.

---

## Limites connues

- **Projecteurs** : seulement 4 profils génériques. Pas encore de bibliothèque (Open Fixture Library, QLC+), ni de lyres, ni de 16 bits.
- **Pas encore construits** : effets, timeline/REC Lumière, playlist audio et vidéo, IA et mode Live, plan 3D, moniteur et testeur DMX.
- **Disposition de la surface fixe** : page 1 = groupes puis mémoires ; pages 2 à 20 = mémoires.
- **Mémoires** :
  - seule l'intensité suit le fondu, la couleur change d'un coup ;
  - pas encore de renommage, de cues multiples, ni de REC depuis l'APC.
- **Pas d'annuler / rétablir** dans le patch.
- **Aiguillage Art-Net** : il est mémorisé par machine, pas encore dans le show.
- **Instantanés vers l'interface** : envoyés en JSON (à passer en binaire si le profilage le demande).
- **Types TypeScript** : écrits à la main, pas encore générés depuis Rust.
- **Pas d'installateur**, et pas de version macOS.

La dette technique complète est dans [`replica/build-log.md`](replica/build-log.md) et [ROADMAP.md](ROADMAP.md).

---

## Licences et dépendances

- **Code de Luma** : propriétaire (`UNLICENSED` dans `Cargo.toml`) tant qu'aucune licence n'est choisie.
- **Dépendances** : aucune n'est sous GPL.
  - `serialport` est sous MPL-2.0 : seuls ses propres fichiers modifiés devraient être publiés.
  - Les autres crates et paquets sont sous MIT, Apache-2.0, ISC ou équivalents.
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
| [ROADMAP.md](ROADMAP.md) | lots restants, ordre, critères de fin, essais matériels |
| [replica/recon.md](replica/recon.md) | étude fonctionnelle de la régie de référence (écrans, parcours, modèle de données) |
| [replica/features.csv](replica/features.csv) | 185 fonctionnalités avec leur état (`yes`, `partial`, `no`, `skip`) |
| [replica/architecture.md](replica/architecture.md) | pile, modules, échanges interface ↔ moteur, règles de fusion, stockage, protocoles |
| [replica/schema.sql](replica/schema.sql) | schéma du fichier de show |
| [replica/design/](replica/design/) | jetons, composants, captures de la galerie |
| [replica/backend.md](replica/backend.md) | sorties DMX, MIDI, garde-fous, marche à suivre des essais matériels |
| [replica/build-log.md](replica/build-log.md) | journal de construction écran par écran |
| [replica/clone-screens/](replica/clone-screens/) | captures de Luma |
