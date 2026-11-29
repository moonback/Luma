# Carte de reconnaissance : MyStrow (desktop Windows / macOS)

- **Périmètre** : le logiciel desktop de régie lumière, c'est-à-dire DMX/Art-Net, patch, plan 2D/3D, jeu en direct (pads, faders, mémoires, effets), playlist audio/vidéo, REC Lumière / timeline, IA Lumière / mode Live, MIDI (AKAI APC mini mk2), API locale et sauvegarde des shows.
- **Exclus du périmètre** : boutique, licences, compte cloud, application tablette des stores, MyStrow Light, interface matérielle du Pack.
- **Pour qui** : un produit indépendant de l'utilisateur, inspiré des fonctionnalités. Pas un clone de marque.
- **Date** : 2026-11-29. La version de référence publique est la 3.2.15 du changelog (13/11/2026). Le manuel est daté du 18/11/2026.
- **Nom de travail du projet** : dossier `Luma`. Aucun nom, logo ni ressource MyStrow ne sera repris.

---

## 0. Règles et conditions vérifiées

- **CGV** (https://mystrow.fr/cgv, lues en entier) :
  - La licence est « personnelle et non cessible ».
  - Aucune clause n'interdit l'ingénierie inverse ni la création d'un produit concurrent. Recherche faite sur : concurrence, ingénierie inverse, décompilation, propriété intellectuelle.
  - La reconnaissance s'est faite **uniquement à partir des sources publiques**. Aucun compte utilisateur n'a été utilisé.
- **Installation locale** (`C:\Program Files (x86)\MyStrow`) :
  - Seuls les **noms de dossiers** ont été listés.
  - Aucun fichier de code ou de ressource n'a été ouvert (`_internal/tablet/*.html|js`, `vendor/three`, `*.glb`). L'exécutable n'a pas été lancé, car le logiciel se met à jour automatiquement et cela aurait pu modifier l'installation.
  - Les captures d'écran de l'application elle-même restent donc **à faire avec vous** (voir § 12).
- **Données utilisateur** :
  - Deux fichiers de configuration personnels ont été lus en lecture seule : `~/.mystrow_dmx.json` et `~/.mystrow_effect_library.json`. Ils servent à déduire le modèle de données.
  - Rien n'a été modifié.
- **Bibliothèque de fixtures** :
  - Les « 5 000+ fixtures » sont un contenu propriétaire.
  - Les CGV §11.7 indiquent elles-mêmes les sources ouvertes à utiliser : l'**Open Fixture Library (CC0)** et la bibliothèque **QLC+ (Apache 2.0)**. C'est la voie propre pour notre bibliothèque.

---

## 1. Sources

| # | source | URL | apport |
| --- | --- | --- | --- |
| 1 | Manuel (12 chapitres) | https://mystrow.fr/manuel | la source la plus complète : menus exacts, fenêtres, options |
| 2 | Manuel ch.1 Sortie DMX | https://mystrow.fr/manuel-sortie-dmx | interfaces USB, nodes, aiguillage, DMX Tester, moniteur, diagnostic |
| 3 | Manuel ch.2 Patch | https://mystrow.fr/manuel-patch-dmx | patch, bibliothèque, imports/exports, lyres, pixels |
| 4 | Manuel ch.4 Plan de feu 2D/3D | https://mystrow.fr/manuel-plan-de-feu-2d-3d | plan 2D, 3D, décors, trusses, positionnement |
| 5 | Manuel ch.5 Jeu en direct | https://mystrow.fr/manuel-jeu-en-direct | pads, colonnes, mémoires, cues, TAP/GO/FLASH, pages |
| 6 | Manuel ch.6 Lyres | https://mystrow.fr/manuel-lyres | presets de position, SYM, effets de mouvement, manette |
| 7 | Manuel ch.7 Éditeur d'effets | https://mystrow.fr/creer-effet-lumiere-mystrow | couches, colonnes, formes, recettes |
| 8 | Manuel ch.8 Playlist / REC | https://mystrow.fr/manuel-playlist-rec-lumiere | playlist, modes lumière, éditeur de timeline, cartouches |
| 9 | Manuel ch.9 IA / Live | https://mystrow.fr/manuel-ia-lumiere-mode-live | IA par média, mode Live, sources audio, MIDI Clock |
| 10 | Manuel ch.10 Contrôleurs | https://mystrow.fr/manuel-controleurs | APC mini, assistant MIDI, Stream Deck, entrée DMX, raccourcis |
| 11 | Manuel ch.11 Tablette / OBS | https://mystrow.fr/manuel-tablette-integrations | télécommande web, OBS, vMix, assistant IA |
| 12 | Aide | https://mystrow.fr/aide | FAQ fonctionnelle et dépannage |
| 13 | Changelog | https://mystrow.fr/nouveautes | sémantique fine (mémoires partielles, flash, pages, nodes) |
| 14 | API HTTP | https://mystrow.fr/api-mystrow-domotique-stream-deck | référence des routes, le contrat le plus précis disponible |
| 15 | Multi-univers | https://mystrow.fr/plusieurs-univers-nodes-artnet-mystrow | aiguillage univers → node, miroir |
| 16 | Config node | https://mystrow.fr/configurer-node-usb-artnet-dmx-mystrow | IP par défaut 2.0.0.x, port UDP 6454 |
| 17 | Synchro DJ | https://mystrow.fr/synchroniser-mystrow-logiciel-dj | capture audio et MIDI Clock |
| 18 | Pages produit | /, /logiciel-lumiere-dmx-ia, /plan-de-scene, /ia-lumiere, /programmation-lumiere, /player-audio-video | positionnement, 25 fps, formats, 4 univers |
| 19 | Tutoriels | /tutoriel-debuter-mystrow, /automatisation-lumieres-dmx-mystrow, /creer-sequences-lumiere-mystrow, /patcher-programmer-lyres-mystrow, /importer-fixture-dmx-mystrow | flux pas à pas |
| 20 | Tarifs / CGV | https://mystrow.fr/cgv, /shop | ce qui est payant (sortie DMX), conditions |
| 21 | Captures publiques (manuel) | https://mystrow.fr/img-manuel/fr/plan-2d-fenetre-principale.webp, …/rec-lumiere-editeur.webp, …/editeur-effets.webp, …/patch-fenetre.webp, …/patch-bibliotheque.webp, …/plan-3d.webp, …/sortie-dmx-usb.webp, …/sortie-dmx-node.webp, …/sortie-dmx-options-avancees.webp, …/dmx-tester.webp, …/playlist-fenetre-principale.webp, …/tablette-entree-externe.webp | dispositions (consultées, non téléchargées) |
| 22 | Installation locale (noms de dossiers uniquement) | `C:\Program Files (x86)\MyStrow` | pile technique déduite (voir § 9) |
| 23 | Config utilisateur | `~/.mystrow_dmx.json`, `~/.mystrow_effect_library.json` | schéma réel de la sortie DMX et des effets |
| 24 | Manuel « pour IA » | https://mystrow.fr/manuel-mystrow-chatgpt-claude-gemini | non téléchargé, car c'est un fichier (le télécharger demande votre accord) |

---

## 2. Boucle principale

> Brancher une interface, **patcher** les projecteurs en **6 groupes**, puis **jouer** couleurs et niveaux sur une grille 8×8 et ses faders (souris ou AKAI). Les lumières suivent ensuite chaque morceau de la **playlist**, soit en live, soit par l'**IA audio**, soit par une **séquence enregistrée** (REC Lumière).

**Promesse produit** : un premier show en environ 10 minutes. On joue d'abord, on programme ensuite si on le souhaite. C'est l'inverse des consoles classiques comme QLC+.

---

## 3. Écrans

Les dispositions marquées 📷 ont été vues sur une capture publique. Les autres sont déduites du texte. **Aucun écran n'a été observé dans l'application réelle**, donc tous les états restent « à vérifier dans l'app ».

| ID | écran | accès | rôle | composants clés | états connus |
| --- | --- | --- | --- | --- | --- |
| S01 | **Fenêtre principale** 📷 | lancement | surface de jeu, playlist, plan 2D, vidéo | barre de menus (Fichier, Édition, Connexion, Affichage, À propos), vu-mètre MASTER et horloge ; **gauche** : grille 8×8 de pads colorés, ligne mute, 8 faders et 1 master, ◀ page x/20 ▶, REC mémoire, CLEAR ; **centre** : playlist (Titre, Durée, Vol %, mode), barre de transport (temps écoulé et restant, ⏮ ▶ ⏭), boutons +LIVE ▲ ▼ 🗑 + ; **droite haut** : plan de feu 2D (ronds colorés), boutons SELEC, CLEAR, 3D, DMX, sliders Couleur (teinte) et Luminosité ; **droite bas** : aperçu EFFET / VIDÉO ; rangée E1–E8 | faders à 0 au démarrage, DMX coupé, REC actif, playlist vide |
| S02 | Paramétrer la sortie DMX › onglet Sortie Node 📷 | Connexion › Sortie DMX | choisir et connecter un node Art-Net | carte réseau, liste des nodes qui répondent ou IP saisie, ↻ recherche, Connecter, ⚙ config réseau, Options avancées | statut vert ou absent, IP différente (« Utiliser … »), pare-feu |
| S03 | Sortie DMX › onglet USB 📷 | idem | interface USB-DMX | liste des interfaces (ENTTEC Pro, Open DMX, Eurolite, DMXKing, générique…), port COM, Connecter | connecté (LED), « Port inaccessible », pilote FTDI manquant, **licence expirée = pas de sortie** |
| S04 | Options avancées › Aiguillage des sorties 📷 | S02 | ligne DMX 1–4 vers univers et node | tableau : ligne, univers, univers Art-Net, node, état (Désactivée, Entrée DMX) | miroir (même univers sur 2 lignes) |
| S05 | Assistant connexion réseau | S02 › ⚙ | régler l'IP du PC (2.0.0.1/8) | choix de la carte, auto (admin) ou manuel, test | échec admin, IP dupliquée |
| S06 | DMX Tester 📷 | Édition › DMX Tester | tester canal par canal | univers, grille de 512 canaux, test par groupe, « envoyer les suivants » | — |
| S07 | Moniteur DMX | Édition › Moniteur DMX | voir les trames émises | canaux actifs par univers, fps, interface | univers non émis |
| S08 | Diagnostic | Connexion › Diagnostic | dépannage | tests RJ45, USB, tablette et complet ; copier ou envoyer le rapport | ok / échec par test |
| S09 | **Patch DMX** 📷 | Édition › Patch DMX | déclarer les projecteurs | barre (Fichier, Édition, Créer fixture, ➕ Ajouter, 💾) ; liste triable et filtrable (adresse, nom, groupe) ; fiche (identité, groupe, univers, adresse, dipswitch, profil des canaux) ; onglet Plan de feu | vide, chevauchement d'adresses, modifications non enregistrées |
| S10 | Assistant nouveau patch | S09 › Fichier › Nouveau patch | patch guidé | nombre par position (face, contre, latéraux, douches), lyres, effets spéciaux, choisir une fixture par catégorie | — |
| S11 | Bibliothèque de fixtures 📷 | S09 › ➕ Ajouter | chercher et ajouter un modèle | recherche, filtre fabricant, liste des modes et canaux, quantité, nom, Ajouter ; onglet « Mes projecteurs » | aucun résultat |
| S12 | Éditeur de fixture | S09 › Créer votre fixture | créer un profil | fabricant, modèle, type, canaux typés ; variante « via IA » (copier le prompt, coller la réponse) | réponse IA invalide |
| S13 | Relecture d'import | S09 › Importer le patch | valider un import | appareils reconnus, approchés ou génériques ; remplacer ou ajouter | — |
| S14 | Réglages lyre (dans S09) | fiche d'une lyre | limites et calibration | zone pan/tilt, débattement 540/270, inversions, swap, roues couleur et gobo, plage utile, bande strobe | — |
| S15 | Panneau projecteur (plan 2D) | clic sur un projecteur | réglage direct | COULEUR, Dim, Strobe, roue, gobo, prisme, canaux spéciaux, presets, curseurs bruts ; effets barre/matrice | — |
| S16 | Panneau lyre | sélection d'une lyre | position et mouvements | pad XY, ⊕ Centre, ciblage, presets (Centre, Face, Sol…), effets auto, effets rapides, ⇄ SYM | — |
| S17 | **Plan 3D** | Affichage › Plan 3D | visualiser les faisceaux | viewport, vues FACE, DESSUS, CÔTÉ, ISO, menu DÉCOR (7 décors, trusses, import GLB, écrans vidéo), ambiance, qualité | « Chargement… », saccades |
| S18 | Positionnement 3D | S17 | placer les projecteurs | tableau X, Y, Z, RX, RY, RZ, faisceau, angle, taille ; Répartir ; Retourner | — |
| S19 | **Éditeur d'effets** 📷 | Édition › Éditeur d'effets | créer des effets à couches | gauche : grille d'effets (usine et MES EFFETS) ; centre : tableau des couches (CIBLE, CANAL, FORME, VIT, AMP, DÉC, GROUPER, SENS, FONDU, DÉPART, MIN/MAX, COUL., POSITION/SYM), + couche ; droite : aperçu plan de feu ; Sortie live, LECTURE boucle ou 1×, ASSIGNER E1–E8, Sauvegarder | sortie live off, position « ⚠ Centre » |
| S20 | Menu pad mémoire (clic droit) | S01 › pad MEM | gérer une mémoire | enregistrer, remplacer, fondu, comportement (interrupteur, flash, flash solo), ajouter un effet, renommer, couleur, déplacer, contenu, exporter/importer un cue, effacer | vide, active, momentané (pointillés) |
| S21 | Panneau Cues | S20 › Cues | enchaîner des cues | liste (durée, fondu, effet), réordonner, ▶ auto, boucle, pause | fondu plus long que la durée (avertissement) |
| S22 | Contenu séquence / mémoire | S20 › Contenu | éditer ce qu'envoie la mémoire | tableau projecteur × paramètre, Suppr, saisie de valeur, Annuler | — |
| S23 | Configuration du contrôleur | Connexion › Contrôle › Paramètres contrôleur | rôle des colonnes par page | 20 pages × 8 colonnes (groupe, MEM, FX, POS), presets de layout, options (superposition, flash sur fader bas, bouton bas-droite, LED) | — |
| S24 | Contrôleur MIDI et assistant | Connexion › Contrôle › Contrôleur MIDI | détecter et mapper | port, test ; assistant : nom, port, DJ, structure, mapping pads/faders/effets, test LED, partager ou exporter | non détecté, port occupé |
| S25 | Manette | Connexion › Contrôle › Manette | gamepad vers lyres | onglets sticks et boutons, zone morte, vitesse, cible, inversions, 2 pages de boutons | — |
| S26 | Entrée DMX (pupitre) | Connexion › Contrôle › Entrée DMX | console externe vers MyStrow | table canal → tranche (groupes A–G, MEM 1–99, vitesse, volume) | — |
| S27 | Entrée externe (tablette) 📷 | Connexion › Contrôle › Entrée Externe | télécommande web | Activer, QR code, adresse, code d'appairage | non connecté, 401/403 (Mac) |
| S28 | OBS / vMix | Connexion › Contrôle › OBS ou vMix | déclenchement depuis la régie vidéo | hôte, port, mot de passe, tester ; table scène → mémoire, effet ou cartouche | non connecté |
| S29 | API réseau | Connexion › Contrôle › API réseau | exposer l'API au LAN | case à cocher et clé | — |
| S30 | Raccourcis clavier | Connexion › Raccourci Clavier | remapper | liste, capture d'une combinaison, ✕, ↺, presets | conflit (à vérifier) |
| S31 | Menu média de la playlist (clic droit) | S01 › playlist | options par média | volume, durée, boucle, fondus, lancer avec le précédent, dupliquer, supprimer, REC Lumière, mode lumière, réglages IA | fichier introuvable (« Localiser… ») |
| S32 | **Éditeur REC Lumière (timeline)** 📷 | S31 › REC Lumière | programmer la lumière d'un morceau | barre (titre et BPM, annuler, couper, zoom, durée par défaut, REC, CLEAR, IA, 3D) ; gauche : bibliothèque (COULEUR, BICOULEUR, MÉMOIRE, POSITIONS, EFFETS, MES EFFETS) ; haut : plan de feu ; bas : forme d'onde avec beats, pistes par groupe et par projecteur, pistes Effet et Séquence avec blocs colorés (%) ; transport ; Sauvegarder / Fermer | première analyse audio, bloc verrouillé, playlist vide à l'enregistrement |
| S33 | Menu bloc (clic droit) | S32 | éditer un bloc | intensité, couleur, mouvement, fade in/out, fondu enchaîné, couper en 2, copier vers, changer effet ou mémoire, bloquer, supprimer | — |
| S34 | Génération par IA | S32 › Outils | première version automatique | dominante ou arc-en-ciel, pistes, ✨ Générer | — |
| S35 | Réglages IA du média | S31 › Réglages IA | paramétrer l'IA par morceau | COULEURS (palette, nombre simultané), LYRES (vitesse, amplitude), AMBIANCE (nervosité, changement, strobe auto ou continu) | — |
| S36 | Réglages IA généraux | Édition › IA Lumière | effet DROP, plafonds par groupe | 6 effets DROP, niveau max par groupe | — |
| S37 | **Mode Live** | Affichage › Mode Live | lumière réactive à n'importe quelle source | carte INPUT (périphérique, MIDI Clock), jauge et seuil, état (CALME, BEAT, MONTÉE, DROP, PEAK), modes MUSICAL IA, AMBIANCE IA, MANUEL ; onglets COULEURS, MOUVEMENT, DIMMER, GOBO, STROB, SPÉCIAL, SÉQUENCE | pas de son, BPM instable, onglets lyres cachés sans lyres |
| S38 | Sortie vidéo | Connexion › Sortie Vidéo | projection sur un 2e écran | choix de l'écran ; paramétrage : position, taille, déformation 4 coins, luminosité, cadre noir | 1 seul écran |
| S39 | Cartouches | Affichage › Cartouches | jingles et vidéos rapides (4) | 4 slots, « superposer par-dessus la playlist » | — |
| S40 | Départ programmé | Fichier › Départ programmé | lancement à heure fixe | heure, quotidien, décompte | — |
| S41 | Connexion / licence / À propos | au lancement, menu À propos | compte, essai, version, quoi de neuf | email, Google, Apple, mot de passe oublié | essai, expiré, hors ligne (16 j) — **hors périmètre** |

**Total** : 41 écrans ou panneaux, dont 1 hors périmètre (S41).

---

## 4. Flux

```
F01 Premier show (débutant)
    S01 -> S02/S03 connecter la sortie -> S09 Patch -> S10 assistant -> S11 choisir les fixtures -> 💾
    -> S01 clic sur un pad couleur + monter le fader (ou APC mini)
    clics du parcours nominal : ~15 (assistant compris)
    bords : node introuvable (pare-feu, IP), mode DMX du projecteur ≠ patch (couleurs décalées),
            chevauchement d'adresses, port USB occupé par un autre logiciel, pas de licence (sortie bloquée)

F02 Patcher une lyre
    S09 -> S11 (mode 16CH) -> S14 limites, inversions, calibration de la roue -> S17/S18 placement 3D
    clics : ~10   bords : fixture absente -> S12 (manuel, import QLC+/GDTF/XML, ou via IA)

F03 Enregistrer et rappeler une mémoire
    S01 régler -> 🔴 REC Mémoire -> pad MEM (« Rec MEM 1.3 OK ») -> appui = rappel
    clics : 2 après réglage   bords : REC sur un pad groupe ou FX refusé ; pad déjà plein -> ajouter cue 2 ou remplacer

F04 Créer un effet chenillard
    Édition › S19 -> dupliquer un effet d'usine ou ＋ -> CANAL Dimmer, FORME Un par un, DÉC
    -> Sortie live -> ASSIGNER E3 -> Sauvegarder -> S01 appui sur E3
    clics : ~8   bords : projecteurs sans le canal visé ; effet d'intensité sans couleur = rien

F05 Programmer un morceau (REC Lumière)
    S01 ajouter le média -> S31 › REC Lumière -> S32 (analyse audio) -> glisser couleurs, mémoires, effets sur les pistes
    (ou S34 IA, ou ● REC en jouant en direct) -> 💾 -> le média passe en « Séquence » -> Fichier › Enregistrer Show (.tui)
    clics : ~12   bords : passes multiples (écraser ou ajouter par piste), override manuel pendant la lecture, fichier déplacé

F06 Soirée DJ automatique
    Affichage › S37 Mode Live -> INPUT (sortie 🔊 ou MIDI Clock) -> MUSICAL IA
    clics : 3   bords : jauge immobile (mauvais périphérique), BPM faux -> MIDI Clock, pas de lyres -> onglets cachés

F07 Spectacle complet (théâtre / concert)
    playlist ordonnée, chaque média avec son mode (Manuel, IA, Séquence) -> Enregistrer Show
    -> jour J : Ouvrir le show -> Espace / PageDown, GO pour les mémoires, cartouches
    bords : pause indéfinie, « lancer avec le son précédent », départ programmé, vidéo sur 2e écran

F08 Multi-univers
    S02 Sortie Node -> ↻ -> node principal -> S04 aiguiller la ligne 2 vers le node 2 -> Connecter -> S09 univers 2
    bords : un seul univers en USB ; numérotation des univers à partir de 0 ou 1 ; IP identiques en sortie d'usine

F09 Brancher l'APC mini mk2
    USB -> détection automatique -> pads et LED synchronisés -> S23 pour changer les rôles et les pages
    bords : un seul logiciel par port MIDI (Windows), contrôleur inconnu -> S24 assistant

F10 Télécommande tablette
    S27 Activer -> scanner le QR -> surface de pads dans le navigateur
    bords : réseau Wi-Fi différent, pare-feu, AirPlay (Mac)

F11 Domotique / Stream Deck via l'API
    MyStrow ouvert -> POST http://127.0.0.1:8765/api/memory/1.1 -> {"ok": true}
    bords : effet inconnu -> erreur JSON explicite ; LAN -> clé obligatoire
```

---

## 5. Composants d'interface

| composant | variantes | états | utilisé sur |
| --- | --- | --- | --- |
| Pad de grille | couleur, MEM, FX, POS, momentané (pointillés) | vide, préparé, actif, clignotant, flash | S01, S23, tablette |
| Fader vertical | groupe, MEM, FX (amplitude), master | 0–100, mute | S01 |
| Bouton mute (rangée) | — | on/off | S01 |
| Bouton d'effet E1–E8 | — | off, on, exclusif ou superposé | S01, S19 |
| Bouton multifonction (bas-droite) | TAP, GO, FLASH, FLASH KILL, PAGE+1 | appuyé, maintenu | S01 |
| Pagineur | ◀ x/20 ▶ | — | S01 |
| Projecteur 2D (rond) | PAR, lyre (faisceau), barre (pixels) | couleur/intensité live, sélectionné | S01, S09, S19, S32 |
| Sélecteur de couleur | slider de teinte, luminosité, roue indexée | — | S01, S15 |
| Pad XY de position | — | limites, ⊕ centre | S16 |
| Table éditable | couches, canaux, cues, aiguillage, positionnement | sélection de colonne, multi-ligne | S04, S18, S19, S21, S22 |
| Liste filtrable | fixtures, patch, effets | vide, sans résultat | S09, S11, S19 |
| Ligne de playlist | audio, vidéo, image, pause, web | en cours, mode (MAN, IA, SEQ), introuvable | S01 |
| Transport | ⏮ ▶/⏸ ⏭, temps écoulé et restant, barre de progression | lecture, pause | S01, S32 |
| Piste de timeline | groupe, projecteur, effet, séquence | — | S32 |
| Bloc de timeline | couleur, bicouleur, mémoire, position, effet, noir | sélectionné, verrouillé, fondus | S32 |
| Forme d'onde avec beats | — | analyse en cours | S32 |
| Vu-mètre et seuil | master, entrée Live | — | S01, S37 |
| Voyant d'état | DMX, MIDI, tablette, node | vert, rouge, gris | S01–S03, S27 |
| Menu contextuel | pad, média, bloc, bouton E | — | partout |
| Toast / barre d'état | « Rec MEM 1.3 OK », avertissements | info, avertissement, erreur | partout |
| Assistant multi-étapes | patch, réseau, contrôleur MIDI | étape n/N | S05, S10, S24 |
| Viewport 3D | vues prédéfinies, orbit | chargement, qualité | S17 |
| Modale de confirmation | coupure DMX, fermeture non enregistrée | — | S09, S15 |

---

## 6. Architecture fonctionnelle des modules

```
                 ┌─────────────────── SOURCES DE CONTRÔLE ────────────────────┐
  Souris / UI ─┐ │  Pads & faders (8 col × 20 pages)    Mémoires/cues (64+)   │
  APC mini mk2 ┼─┤  Effets E1–E8 / FX (moteur à couches) Positions lyres (POS)│
  Clavier      │ │  Timeline (Play Lumière / REC)       IA Lumière / Live     │
  Tablette Web │ │  API HTTP :8765 · OBS/vMix · Entrée DMX · Manette          │
  Manette ─────┘ └──────────────────────────────┬────────────────────────────┘
                                                ▼
                 ┌──── MOTEUR DE FUSION / PRIORITÉS (cœur caché) ────┐
                 │ état par projecteur × attribut (dim, RGBW, pan,    │
                 │ tilt, gobo, strobe…) ; règles :                    │
                 │ - mémoire partielle = ne touche que son contenu    │
                 │ - flash / flash solo / FLASH KILL (temporaire)     │
                 │ - override manuel par-dessus la timeline, puis     │
                 │   retour à la timeline au relâchement              │
                 │ - effets exclusifs ou superposés, fader = AMP      │
                 │ - fondus (memories, blocs, cues), master, mute,    │
                 │   blackout, plafonds par groupe (IA)               │
                 └───────────────┬────────────────────────────────────┘
                                 ▼
        ┌──── PATCH / FIXTURES ────┐   attribut logique → canal DMX
        │ profils, modes, univers, │   (couleur RGB→RGBW/roue, plage utile,
        │ limites, inversions, 16b │    bande strobe, limites pan/tilt, 16 bits)
        └───────────────┬──────────┘
                        ▼
        Trame DMX 4 × 512 @ 25 fps (timer dédié)
            ├──► Art-Net (UDP 6454, nodes, aiguillage, miroir)
            ├──► USB-DMX (ENTTEC Pro / Open DMX FTDI / …, 1 univers)
            └──► Simulation (aucune sortie) ─► Plan 2D · Plan 3D · Moniteur DMX
  Horloge commune : Player audio/vidéo (position du média) ─► Timeline, IA (analyse FFT/BPM)
  Persistance : Show .tui (playlist + patch + séquences + mémoires) · .msp · .lrec · .mystrow_effect
```

**Point dur caché** : le **moteur de fusion**. Toutes les sources écrivent dans le même état. La sémantique documentée est précise et doit être respectée à l'identique :
- mémoires « sans niveau » qui ne modifient que leur contenu ;
- flash et flash solo ;
- override temporaire pendant la lecture d'une séquence ;
- changement de page qui ne change pas la lumière.

Il faut le concevoir en premier, sous forme de bibliothèque testée unitairement, avant toute interface.

### Dépendances entre modules

- Patch → tout le reste.
- Moteur de fusion → sorties, plan 2D/3D, timeline, IA.
- Player → timeline, IA.
- Moteur d'effets → mémoires, timeline, IA, API.
- MIDI → surface de pads (même modèle que l'interface).

---

## 7. Difficulté par fonctionnalité demandée (1–16)

Échelle : 1 = simple, 5 = très difficile.

| # | fonctionnalité | diff. | risque principal | dépend de |
| --- | --- | --- | --- | --- |
| 1 | Contrôle DMX 512 (trame et timer 25–44 fps) | 2 | gigue du timer côté OS ; Open DMX FTDI = break/MAB en logiciel (timing délicat) | — |
| 2 | Fixtures et projecteurs (profils, modes, import QLC+ .qxf / OFL / GDTF / XML MA) | 4 | volume et hétérogénéité des formats ; conversion couleur (RGB → RGBW/A/UV, roue indexée) ; 16 bits | — |
| 3 | Patch et adresses (auto-adresse, chevauchements, multi-sélection, dipswitch, import CSV/XLSX) | 2 | UX de la liste et de la fiche | 2 |
| 4 | Univers et Art-Net (4 univers, découverte ArtPoll, aiguillage, miroir, USB) | 3 | réseau Windows (pare-feu, IP 2.x, carte) ; **tests matériels réels nécessaires** | 1 |
| 5 | Plan de scène 2D interactif (sélection, placement, couleurs live) | 2 | performances du rendu à 25 fps avec beaucoup de projecteurs | 3, fusion |
| 6 | Groupes (6 de base, A–H, familles, groupes de sélection) | 1 | — | 3 |
| 7 | Couleurs et intensités (pads, faders, master, flash, mémoires/cues, fondus) | **4** | **moteur de fusion et de priorités** (§ 6) | 3, 6 |
| 8 | Effets (couches × formes × VIT/AMP/DÉC/GROUPER/SENS/FONDU/MIN/MAX/SYM, Pan/Tilt) | 4 | richesse des paramètres ; calage BPM ; formes de mouvement dans les limites | 7 |
| 9 | Timeline et keyframes (pistes, blocs, fondus, couper/copier, REC live, passes, override, .lrec) | **5** | éditeur graphique performant, synchronisation sur la position du média, undo/redo, enregistrement live vers blocs | 7, 8, 10 |
| 10 | Player audio et vidéo (playlist, pauses, web, fondus, 2e écran, warp 4 coins, cartouches) | 4 | codecs (MP3/FLAC/MKV…), horloge commune lumière/son, sortie vidéo plein écran | — |
| 11 | Analyse musicale et BPM (FFT par bandes, RMS, onset, tempo 40–200, sections, MIDI Clock, capture loopback) | 4 | robustesse du BPM en live ; capture loopback WASAPI ; détection montée/drop | 10 |
| 12 | « IA » lumière (génération de looks et de séquences) | 3 | **ce n'est pas du ML** d'après la doc : un moteur de règles audio → palettes et effets. « Fixture via IA » = prompt à copier vers un LLM externe. « Génération par IA » de la timeline n'est pas documentée en détail (à observer) | 8, 11 |
| 13 | Contrôle MIDI générique (ports, mapping, assistant, clock) | 3 | conflits de port sous Windows, profils | — |
| 14 | AKAI APC mini mk2 (pads RGB, LED, faders, mute, pages) | 2 | protocole LED du mk2 (SysEx/vélocités, à vérifier avec la doc publique Akai) ; **matériel requis pour tester** | 13, 7 |
| 15 | Simulateur 3D (faisceaux volumétriques, gobos, brouillard, décors GLB, trusses, écrans vidéo) | **5** | rendu volumétrique performant ; mapping pan/tilt 3D réaliste ; nos propres décors (ceux de MyStrow sont exclus) | 3, fusion |
| 16 | Sauvegarde et chargement (show, patch, effets, séquences ; migration de versions) | 2 | stabilité du schéma, chemins médias relatifs, « Localiser le fichier » | tous |

---

## 8. Modèle de données déduit

```
Show (.tui, JSON d'après la doc)  playlist[], patch, memories, effects?, sequences (par média), settings
        preuves : /programmation-lumiere (« .tui (JSON) »), aide  —  confiance : haute

OutputConfig  transport (enttec|artnet|…), product_id, product_name, com_port, target_ip, target_port(6454),
              universe, universe2, mirror_output, routes[ligne 1-4 → {univers, node_ip, état}]
        preuves : ~/.mystrow_dmx.json (réel), ch.1, multi-univers  —  confiance : haute

FixtureProfile  manufacturer, model, type (PAR, Wash, Lyre, Barre, Strobe, Fumée, Laser…), modes[{name, channels[{type, name, default, range}]}],
                color_wheel[], gobo_wheel[], pixel_layout?, source/licence
        preuves : ch.2, import, CGV §11.6  —  confiance : moyenne

Fixture (patch)  id, name, profile_id, mode, universe(1-4), address(1-512), group (A–H|famille),
                 pan_limits, tilt_limits, pan_range(540), tilt_range(270), invert_pan, invert_tilt, swap,
                 channel_ranges (plage utile), strobe_band, crown_follows_show, wheel_calibration,
                 pixel {rows, cols, serpentine, reversed}, pos3d {x,y,z,rx,ry,rz,beam,angle,size}, pos2d {x,y}
        preuves : ch.2, ch.4, changelog 3.1.98 (contenu du .msp)  —  confiance : haute

Group       id (A–H), name (Face, Latéraux, Contre, Douche 1-3…), fixture_ids[], max_level (IA)  —  haute
SelectionGroup  name, fixture_ids[]  —  moyenne

Memory      col.row (1.1–8.8 ⇒ 64), name, pad_color|auto, fade_ms, behavior (toggle|flash|flash_solo),
            linked_effect?, cues[{values: {fixture_id: {attr: value}}, duration, fade, effect?}]
            valeurs partielles (seuls les attributs enregistrés)
        preuves : ch.5, API GET /api/memories (64), changelog 3.2.3/3.1.97  —  confiance : haute

Position    name, values {fixture_id: {pan, tilt}}  —  haute

Effect (.mystrow_effect)  name, type (Strobe|Pulse|Permut|…), play_mode (loop|once), duration,
            layers[{attribute, forme, target_preset (Tous|Pair|Impair|…), target_groups[], speed, size, spread, phase,
                    fade, direction, color1, color2, mouvement_shape, [group_size, min, max, position, sym]}]
        preuves : ~/.mystrow_effect_library.json (réel) + ch.7  —  confiance : haute
EffectSlot  E1–E8 → effect name  —  haute

ControllerLayout  pages[20]{columns[8]{role: group|mem|fx|pos, target}}, options{overlay, flash_on_low, br_button, led}  —  haute
ControllerProfile  name, midi_port, is_dj, rows, cols, faders, fx_buttons, mapping, led_colors  —  moyenne

PlaylistItem  type (audio|video|image|pause|web), path|url, title, duration, volume, loop, fade_in, fade_out,
              with_previous, light_mode (manual|ai|sequence), ai_settings{palette, simultaneous, lyre_speed,
              lyre_amp, nervosity, change_rate, strobe(auto|continu)}, sequence_id?  —  haute

Sequence (.lrec)  media_ref, audio_analysis{waveform, beats, bpm}, tracks[{kind: group|fixture|effect|sequence, target}],
                  blocks[{track, start_ms, dur_ms, kind (color|bicolor|memory|position|effect|black|recorded),
                          payload, intensity, fade_in, fade_out, crossfade, locked}]  —  moyenne

Cartouche (×4)  media, overlay  —  haute
LiveSettings  input_device|midi_clock, threshold, mode (musical|ambiance|manuel), tabs{colors, pinned, movement, dimmer,
              gobo, strob, special, sequence}, ai_groups[], drop_effect  —  moyenne
Integrations  obs{host, port, password, map}, vmix{map}, api{lan_enabled, key}, dmx_input{map}, gamepad{…}, shortcuts presets  —  moyenne
```

**Relations** :
- Show 1-n PlaylistItem.
- PlaylistItem 0-1 Sequence.
- Patch 1-n Fixture.
- Fixture n-1 FixtureProfile.
- Group 1-n Fixture.
- Memory 1-n Cue.
- Effect 1-n Layer.
- Layout 20 Page × 8 Column.

**Formats de fichier** : `.tui` (show), `.msp` (patch), `.lrec` (séquence), `.mystrow_effect` (effet), import `.qxf`, `.qxw`, `.xml` (MA), `.mft`, `.csv`, `.xlsx`, `.glb`/`.gltf`.

> Nous définirons **nos propres formats** (extensions différentes). Les formats ouverts (QLC+, OFL, GDTF, GLB) restent importables.

**API documentée (contrat public, réimplémentable)** :
- Lecture : `GET /api/state|memories|effects|sequences|cartouches`.
- Actions : `POST /api/memory/{c.r}`, `/effect/{nom|0-7}`, `/speed/{0-100}`, `/stop_effects`, `/level/{0-7}/{0-100|±10}`, `/mute/{f}/{0|1}`, `/projectors` (événements `proj_color` et `proj_level`), `/blackout`, `/play`, `/next`, `/prev`, `/goto/{n}`, `/cartouche/{0-3}`, `/go`, `/goback`.
- Réponses en JSON `{"ok": true}` ou erreur explicite. Port 8765, LAN avec clé.

---

## 9. Pile technique observée (preuve uniquement, rien à copier)

Les noms des dossiers d'installation indiquent :
- **Python + PySide6 (Qt6)** pour l'interface et Qt Multimedia pour le son ;
- **numpy** pour la FFT et le BPM ;
- **sounddevice** et **pyaudiowpatch** pour la capture loopback WASAPI ;
- **python-rtmidi** pour le MIDI ;
- **pyserial** et **ftd2xx** pour l'USB-DMX FTDI/ENTTEC ;
- **Flask/werkzeug** pour l'API HTTP et la télécommande web ;
- **zeroconf** pour la découverte réseau ;
- **pygame** (probablement la manette) ;
- **three.js** (dossier `vendor/three`), donc la 3D tourne probablement dans une vue web ;
- **cryptography** pour la licence.

Ces indices confirment la faisabilité d'une pile équivalente. Le choix de la nôtre se fera en phase Architecture.

---

## 10. Matrice des fonctionnalités

Voir `features.csv` : 185 lignes. Must : 79, should : 53, could : 42, skip : 11.

---

## 11. Hors périmètre (ne peut pas ou ne doit pas être cloné)

- **Bibliothèque de 5 000+ fixtures** : à remplacer par l'Open Fixture Library (CC0) et les fixtures QLC+ (Apache 2.0), avec attribution.
- **Compte, licence, essai, abonnement, synchronisation cloud, connexion Google/Apple.**
- **Application tablette des stores, MyStrow Light** (téléphones du public), **Pack matériel USB-DMX** et sa détection « boîtier MyStrow ».
- **Contribution communautaire de fixtures et de profils MIDI**, avec modération.
- **Décors 3D, gobos, logos, icônes, textes et manuel de MyStrow** : nous ferons nos propres décors et gobos.
- **Extension Claude Desktop « MyStrow »** : possible plus tard avec notre propre serveur MCP, mais ce n'est pas un clone.
- **Plugin Stream Deck officiel** : nous visons l'API HTTP, utilisable depuis le plugin générique « API Request » de Stream Deck.

---

## 12. Ce qui reste à vérifier dans l'application réelle

- États réels des écrans : vide, erreur, chargement, licence expirée.
- Contenu de « Génération par IA » (S34) et du mode « AMBIANCE IA ».
- Disposition exacte des dialogues sans capture publique : S05, S10, S12–S16, S20–S26, S30, S35–S40.
- Comportement des LED de l'APC mini mk2 (couleurs, clignotement) **avec le contrôleur branché**.
- Présence réelle de l'**ENTTEC Open DMX sur COM3** indiquée dans votre configuration. Non vérifiée, et c'est déterminant pour la phase des tests matériels.

**Proposition** : vous ouvrez MyStrow **hors ligne**, pour éviter la mise à jour automatique, et je capture les écrans un par un dans `replica/screens/`, sans rien modifier.

---

## 13. Taille

- **Volume** : 40 écrans dans le périmètre, 11 flux, environ 18 entités.
- **Parties dures** :
  1. moteur de fusion et de priorités ;
  2. éditeur de timeline, REC live et synchronisation au média ;
  3. 3D volumétrique ;
  4. analyse audio et BPM en direct ;
  5. import multi-format des fixtures ;
  6. sorties matérielles (timing FTDI, Art-Net multi-node) **à tester sur matériel**.
- **Taille : XL.** Selon l'échelle du skill, XL veut dire **redécouper**. Ce n'est pas un projet unique.

### Découpage proposé

| lot | contenu | taille |
| --- | --- | --- |
| **MVP (L)** | patch (bibliothèque OFL/QLC+, auto-adresse) → 6 groupes → surface pads/faders/master, mémoires (sans cues) → moteur de fusion → sortie Art-Net, ENTTEC et **simulation** → plan 2D → playlist audio avec modes Manuel/IA → sauvegarde du show → APC mini mk2 | L |
| Lot 2 | éditeur d'effets à couches, E1–E8, FX/POS, lyres (limites, SYM, pad XY) | M |
| Lot 3 | timeline et REC Lumière (pistes, blocs, fondus, passes, override) | L |
| Lot 4 | IA audio complète et mode Live (bandes, BPM, sections, MIDI Clock, loopback) | M |
| Lot 5 | 3D (faisceaux volumétriques, décors maison, import GLB, écrans vidéo) | L |
| Lot 6 | vidéo 2e écran (warp), cartouches, départ programmé, API HTTP, télécommande web, OBS/vMix, manette, entrée DMX | M |

> Aucune promesse de clone parfait : l'objectif est une parité fonctionnelle sur la boucle principale, puis l'ajout progressif des lots.
