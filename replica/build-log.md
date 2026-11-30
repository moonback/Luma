# Journal de build : Luma

| écran | date | état | ce qui manque | plus dur que prévu |
| --- | --- | --- | --- | --- |
| S01 Fenêtre principale (réduite) | 2026-11-29 | partiel | playlist, transport, effets E1–E8, mémoires, aperçu vidéo, rôles de colonnes autres que « groupe » | le fader : les appuis rapides au clavier partaient de la valeur affichée (en retard d'une image) et se perdaient ; corrigé |
| S09 Patch DMX (réduit) | 2026-11-29 | partiel | tri, filtre, fiche détaillée, dipswitch, réglages lyres, undo/redo, import/export | placement sur le plan : un 2e ajout dans un même groupe superposait les projecteurs ; corrigé |
| S11 Bibliothèque (réduite) | 2026-11-29 | partiel | vraie bibliothèque (OFL CC0 + QLC+ Apache 2.0), recherche, « Mes projecteurs » | — |
| S24 Contrôleur MIDI (onglet de Sortie) | 2026-11-29 | partiel | essai avec un vrai APC mini mk2, assistant pour d'autres contrôleurs, MIDI Clock | aucun contrôleur branché : profil écrit d'après la description publique, toutes les valeurs à confirmer |
| S02/S03 Sortie DMX | 2026-11-29 | partiel | essais sur matériel réel, assistant réseau, entrée DMX, moniteur/testeur DMX | COM3 n'est pas une interface DMX (port Intel AMT) : ajout d'un refus des ports non FTDI ; tests réseau confinés à la boucle locale |

## 2026-11-29 : tranche verticale terminée (moteur → application → interface)

**Vérifié automatiquement** (`cargo test --workspace` : 33 tests, 0 échec, 0 avertissement ; `pnpm build` avec `tsc --noEmit`) :
- `luma-model` (3) : patch, profils génériques, bornes DMX, chevauchements.
- `luma-dmx` (1) : sortie Simulation, jamais « connectée ».
- `luma-engine` (13 + 2) :
  - couleur LTP, intensité HTP, master, noir, mute, CLEAR ;
  - pages sans effet sur la lumière, déterminisme, rejet des commandes hors bornes ;
  - runtime à 40 i/s qui continue quand l'interface ne lit plus.
- `luma-store` (7) : show SQLite, enregistrement atomique, réouverture, fichiers invalides refusés.
  - Un bug Windows (« Accès refusé » au `fsync`) a été trouvé par les tests et corrigé.
- `luma-app` (7) :
  - tranche complète : ajout de projecteurs → couleur et fader → noir → enregistrer → nouveau → rouvrir ;
  - une édition invalide ne change rien ;
  - groupes et suppression ;
  - un chevauchement est signalé, pas refusé ;
  - ouvrir un mauvais fichier garde le show courant ;
  - pas de superposition sur le plan.

**Vérifié en exécution** :
- `luma-app.exe` (Tauri 2) a tourné 20 s sans plantage. Son journal confirme que la vraie fenêtre a chargé l'interface et appelé le moteur :
  - abonnement au flux d'instantanés ;
  - deux appels à `show_info`.
- Vite et Tauri utilisent `127.0.0.1:1420` : 5173 n'écoutait qu'en IPv6, et le port était partagé avec un autre programme.
- **Fermeture** : si le show contient des modifications non enregistrées, Luma demande confirmation avant de fermer la fenêtre. Ce dialogue n'a pas été cliqué à la main.
- L'interface a été testée dans le navigateur intégré avec l'aperçu de développement, à 1280×720, sans erreur console :
  - ajout de 12 projecteurs dans 3 groupes ;
  - pads, faders au clavier, plan 2D.
- Captures : `replica/clone-screens/S01-console-1280x720.jpg` et `S09-patch-1280x720.jpg`. Il n'y a pas de référence MyStrow à comparer, car `replica/screens/` est vide.

**Non vérifié** :
- Les interactions dans la vraie fenêtre Tauri (clics, dialogues Ouvrir/Enregistrer). Mes outils ne voient pas cette fenêtre : la logique est couverte par les tests `luma-app`, et un essai à la main reste à faire.
- Le lecteur d'écran réel.

**Choix et raccourcis notés dans le code** :
- **Sortie** : Art-Net et USB-DMX sont reportés à la phase backend, et seule la Simulation existe. Rien n'est émis sur le réseau ni sur COM3.
- **Flux vers l'interface** : instantanés en JSON à 30 Hz (raccourci : passer en binaire si le profilage le demande).
- **Copie de travail du show en mémoire** : pas encore d'autosave ni de récupération après plantage. **À faire avant tout usage en spectacle.**
- **Disposition des colonnes fixe** : page 1 = les groupes dans l'ordre.
- **Identifiants** horodatés au lieu d'UUID v7.
- **Types TypeScript** écrits à la main, alors qu'ils devraient être générés depuis Rust.
- **Confirmations « non enregistré »** : `confirm()` natif au lieu de `ConfirmDialog`.
- **Aperçu navigateur** (`ui/src/engine/preview.ts`) : uniquement en développement, absent du build (vérifié). Il imite la couche pads/faders pour les captures et n'est pas le moteur.

**Lancer l'application** :
1. `pnpm --dir ui dev` (Vite sur 127.0.0.1:1420) ;
2. puis `cargo run -p luma-app`.

**Écarts au skill** :
- Pas de commit : il n'y a pas de dépôt git, et aucun commit n'est fait sans votre accord.
- Largeurs de vérification adaptées à un logiciel desktop : 1280×720 (et 768 pour la galerie) au lieu de 390/1440.

**Fonctionnalités indispensables** (79) : 8 faites, 13 partielles, 58 à faire.

**Dette notée** :
- Couleurs brutes restantes : `border-black/30` (Pad), `bg-black/60` (Overlays), alpha en suffixe hex (Plan2D). Il faut ajouter un jeton `scrim`.
- Un rechargement brutal de la WebView pourrait laisser un flux à 30 Hz orphelin : sans gravité.

## 2026-11-29 : phase matériel (sorties DMX + MIDI)

- 58 tests Rust passent, sans aucun avertissement de compilation.
- **Sorties DMX** :
  - Art-Net 4 testé en boucle locale UDP ; USB Pro et Open DMX testés sur port simulé ;
  - refus des ports qui ne sont pas FTDI (COM3 = Intel AMT) ;
  - changement de sortie à chaud ;
  - écran Sortie (S02/S03).
- **MIDI** :
  - profil APC mini mk2 (entrées, LED RGB, identification) ;
  - détection au démarrage, vérifiée sur l'application réelle : « aucun APC mini mk2 détecté » ;
  - onglet Contrôleur MIDI (S24).
- **Aucun essai sur matériel réel** : ni node, ni interface FTDI, ni contrôleur MIDI sur la machine. La marche à suivre est dans `backend.md`.
- Captures : `clone-screens/S02-sortie-artnet-1280x720.jpg` et `S24-midi-1280x720.jpg`.
- Fonctionnalités indispensables (79) : 9 faites, 22 partielles, 48 à faire.

## 2026-11-29 : sauvegarde automatique et mémoires

- **Sauvegarde automatique** :
  - une copie atomique du show est faite après chaque modification et toutes les 30 s, dans `%LOCALAPPDATA%\Luma
ecovery` ;
  - au démarrage, une copie laissée par un arrêt brutal est proposée. Le choix est explicite : « Récupérer » ou « Supprimer la copie » ; Échap ne décide rien ;
  - tant que la question n'est pas tranchée, aucune nouvelle copie n'écrase l'ancienne ;
  - enregistrer, ouvrir ou créer un show supprime la copie ;
  - « Fermer sans enregistrer » la supprime aussi.
- **Défaut trouvé et corrigé avant livraison** : dans la première version du dialogue, cliquer sur « Récupérer » déclenchait aussi la fermeture, qui supprimait la copie.
- **Mémoires** (couche 5 du moteur) :
  - REC mémoire, mémoires partielles, interrupteur exclusif par colonne ;
  - flash, flash solo ;
  - fondu d'intensité qui repart de l'état atteint ;
  - fader et mute de colonne ;
  - enregistrement dans le show ;
  - LED de l'APC (cases vides éteintes).
- **Disposition** : page 1 = groupes, puis colonnes de mémoires ; pages 2 à 20 = mémoires.
- **Tests** : 74 tests Rust, 0 avertissement. Un test instable (attente fixe de 100 ms sous charge) a été remplacé par une attente sur les ticks du moteur, stable sur trois passes.
- **Non vérifié** :
  - la fenêtre Tauri n'a pas été relancée après ce lot : les commandes sont couvertes par les tests `luma-app`, et l'interface a été vérifiée dans l'aperçu ;
  - le REC depuis l'APC (seulement depuis l'écran pour l'instant).
- **Fonctionnalités indispensables** (79) : voir `features.csv`.

## 2026-11-29 : lots 7 et 8, première partie (bibliothèque, patch, effets, lyres)

- **Périmètre** : le cœur des deux lots, de bout en bout (moteur testé, show, interface). Ce qui reste est listé dans `ROADMAP.md` et marqué `partial` ou `no` dans `features.csv`.
- **Bibliothèque** :
  - génériques Luma + « Mes projecteurs » dans `%APPDATA%\Luma\library` (un JSON par profil, hors du show) ;
  - import QLC+ `.qxf` (forme `Preset=` et forme `<Group Byte>`/`<Colour>`), id dérivé du fabricant et du modèle : un réimport remplace ;
  - nouveau profil générique « Lyre wash RGBW » (8 et 10 canaux).
- **Moteur** :
  - pan/tilt 16 bits (grossier + fin), réglages lyre appliqués après la fusion (swap, inversions, limites) ;
  - roue de couleurs : créneau le plus proche de la couleur demandée ;
  - couche 6 : effets à couches, phase tirée de l'horloge du moteur (déterministe), exclusifs ou superposés, vitesse globale, TAP ;
  - pad XY (couche 4) et positions mémorisées ;
  - les groupes G et H ne prennent pas les colonnes 7 et 8 de la page 1 (elles restent aux mémoires).
- **Show** : réglages lyre (`fixtures.settings`), effets, boutons E1–E8 et positions enregistrés ; schéma inchangé (version 1), les shows des lots précédents s'ouvrent.
- **Interface** : écran Patch refondu (recherche, mode, import `.qxf`, filtre, multi-sélection, annuler/rétablir, groupes, fiche lyre, export/import), écran Effets, panneau E1–E8 / TAP / vitesse / pad XY sur la console.
- **Tests** : 108 tests Rust, 0 échec. Clippy : aucun avertissement ajouté (les 10 existants restent). `pnpm --dir ui build` sans erreur. Application de bureau lancée : journal sans erreur.
- **Vérifié dans l'aperçu à 1280×720** : patch avec lyres et fiche lyre, console avec effets et pad XY (souris et clavier), écran Effets. Captures : `clone-screens/S09-patch-lyres-lot7.jpg`, `S01-console-effets-lot8.jpg`, `S19-effets-lot8.jpg`.
- **Non vérifié** :
  - l'import sur de vrais fichiers de la bibliothèque QLC+ : les noms de presets viennent de la connaissance du format, pas d'une relecture des sources QLC+ (la vérification en ligne n'a pas pu être faite) ;
  - aucune lyre réelle : sens, limites et valeurs d'obturateur à confirmer au lot 6 ;
  - aucune des nouvelles commandes n'a été cliquée dans la fenêtre Tauri (effets, positions, annuler/rétablir, groupes, import `.qxf`, export/import `.lumapatch`) : leur logique est couverte par les tests `luma-app`, l'interface par l'aperçu navigateur, mais le passage IPC réel reste à essayer.
- **Écart avec `architecture.md`** : « Mes projecteurs » est un JSON par profil dans `%APPDATA%\Luma\library\`, pas encore `user-library.db`.
- **Fonctionnalités indispensables** (79) : 21 faites, 29 partielles, 29 à faire (16 bits et réglages lyre restent partiels tant qu'aucune lyre réelle n'a été essayée).

## 2026-11-29 : lot 7, deuxième partie (profils, assistant, plan 2D)

- **Moteur** : conversion RGBA (l'ambre prend ce qu'il peut du rouge et du vert après le blanc) et plage utile par canal (intensité et couleur seulement).
- **Bibliothèque** : éditeur de profil manuel ; un profil générique ou importé se copie dans « Mes projecteurs » pour être modifié ; suppression des profils importés ou faits main. Les shows gardent leur copie.
- **Patch** : tri par nom, modèle et adresse ; assistant de nouveau patch (nombre et modèle par groupe, univers choisi automatiquement) ; patch de démonstration (20 projecteurs, dont 4 lyres en G) ; export CSV ; déplacements multiples en une seule étape d'annulation.
- **Plan 2D** : clic, Ctrl/Maj+clic, rectangle, Ctrl+A, flèches (Maj ×5), Échap ; aligner en ligne ou en colonne, répartir.
- **Défaut corrigé** : l'en-tête collant du tableau passait au-dessus des dialogues (z-index manquant, aussi sur le dialogue de confirmation).
- **Tests** : 113 tests Rust, 0 échec ; clippy sans nouvel avertissement ; `pnpm --dir ui build` sans erreur ; application de bureau lancée, journal sans erreur.
- **Vérifié dans l'aperçu à 1280×720** : démo, Ctrl+A, rectangle, flèches et répartition sur le plan, éditeur de profil (copie + plage utile), assistant. Captures : `clone-screens/S09-patch-demo-lot7b.jpg`, `S10-editeur-profil-lot7b.jpg`, `S09-assistant-patch-lot7b.jpg`.
- **Non vérifié** : les nouvelles commandes n'ont pas été cliquées dans la fenêtre Tauri (logique couverte par les tests `luma-app`) ; l'historique d'annulation n'est pas simulé par l'aperçu navigateur.
- **Non fait** (voir `ROADMAP.md`) : OFL/QLC+ embarqués (téléchargement de fichiers tiers à valider), imports OFL/grandMA/GDTF, UV, calibration des roues, bande strobe, familles, XLSX/PDF, panneau projecteur.
- **Fonctionnalités indispensables** (79) : 24 faites, 28 partielles, 27 à faire.

## 2026-11-29 : lot 8, deuxième partie (direct et mémoires)

- **Moteur** :
  - couches d'effet : « grouper par N » (paquets en phase) et « départ » (décalage de toute la couche) ;
  - figures pendule et carré ;
  - symétrie SYM sur le pad XY (pan en miroir pour la seconde moitié des lyres visées) ;
  - couche 7 : FLASH tenu (mémoires actives à 100 %, fader et mute ignorés) et FLASH KILL tenu + pad de groupe (seul ce groupe garde son intensité, sa couleur ne change pas).
- **Mémoires** : couleur du pad choisie ou automatique (colonne `memories.pad_color`, schéma inchangé), renommer, déplacer vers un pad mémoire vide.
- **Interface** : champs « Grouper par » et « Départ » dans l'éditeur d'effets ; bouton SYM ; bouton multifonction TAP / FLASH / FLASH KILL / PAGE +1 (clavier compris, rôle gardé sur le poste) ; menu des mémoires complété, mode « déplacer » sur la surface.
- **Tests** : 118 tests Rust, 0 échec (dont `flash_all_memories_full` et `flash_kill_isolates_group` de `architecture.md` § 5.3) ; clippy sans nouvel avertissement ; `pnpm --dir ui build` sans erreur ; application de bureau lancée, journal sans erreur.
- **Vérifié dans l'aperçu à 1280×720** : console (E1–E8, TAP, SYM, bouton multifonction, sans débordement), éditeur d'effets (nouveaux champs et formes). Capture : `clone-screens/S01-console-multifonction-lot8b.jpg`.
- **Non vérifié** : FLASH, FLASH KILL et le menu mémoire ne sont pas simulés par l'aperçu navigateur (couverts par les tests moteur et `luma-app`) ; rien n'a été cliqué dans la fenêtre Tauri.
- **Non fait** (voir `ROADMAP.md`) : disposition éditable de la surface et colonnes FX/POS, fondu d'effet, sélection ordonnée, presets de position prédéfinis, GO, effet lié, cues multiples, commandes APC.

## 2026-11-30 : lot 10, première partie (player audio et playlist)

- **Nouveau crate `luma-audio`** (`cpal` 0.18, `symphonia` 0.6, API relues dans leurs sources avant d'écrire le code) :
  - décodage complet en mémoire (MP3, WAV, FLAC, AAC/M4A, OGG) ;
  - « deck » testable sans carte son : rééchantillonnage linéaire, mono vers toutes les voies, volume × volume général, fondus, boucle, fin de morceau ;
  - sortie cpal dans son propre fil ; le fil audio ne bloque jamais (tampon muet si le deck est occupé).
- **Playlist dans le show** (table `playlist_items`, schéma inchangé) : audio et pauses ; les autres types éventuels sont conservés mais ignorés.
- **Application** : enchaînement automatique (fil à 20 Hz), décodage hors du verrou de l'application (l'interface ne gèle pas), chargement périmé ignoré si l'utilisateur est passé à autre chose, durée mesurée sans marquer le show modifié, chemins relatifs recalculés à chaque enregistrement.
- **Interface** : écran Playlist (transport, position, volume général, état de la sortie, pauses, réglages par ligne, « Localiser »), Espace = lecture/pause.
- **Tests** : 129 tests Rust, 0 échec ; clippy sans nouvel avertissement ; `pnpm --dir ui build` sans erreur ; application de bureau lancée, journal sans erreur.
- **Essai réel** : sortie « Haut-parleur/Ecouteurs (Realtek High Definition Audio) » ouverte en WASAPI, position de lecture 422 ms après 400 ms (morceau silencieux, rien d'audible).
- **Vérifié dans l'aperçu à 1280×720** : écran Playlist avec pauses, en-tête sans débordement. Capture : `clone-screens/S04-playlist-lot10.jpg`.
- **Non vérifié** : aucun MP3, FLAC, AAC ni OGG réel décodé (seul le WAV est testé) ; rien n'a été écouté ni cliqué dans la fenêtre Tauri (le navigateur n'accède pas aux fichiers).
- **Non fait** (voir `ROADMAP.md`) : vidéo, mode lumière par média, horloge maître du moteur, « avec le son précédent », glisser-déposer, cartouches, départ programmé.

## 2026-11-30 : lots 11 et 12 (timeline, REC Lumière, analyse audio, IA lumière, Live)

- **Store** :
  - **défaut corrigé** : `save_playlist` supprimait puis réinsérait les lignes ; avec les clés étrangères, chaque Ctrl+S aurait effacé les séquences (ON DELETE CASCADE). Mise à jour en place, test `sequence_survives_playlist_edits_and_save_and_goes_with_its_media` ;
  - séquences dans `sequences` / `seq_tracks` / `seq_blocks`, `light_mode` et `ai_settings` par média, mode Live dans `show_settings` ; schéma inchangé (version 1).
- **Moteur** :
  - couche 2 (`timeline.rs`, fonctions pures de (séquence, t)) et couche 3 (`ai.rs`, règles déterministes) ;
  - LTP par ordre d'activation entre timeline, IA et manuel : override temporaire, « Retour séquence » ;
  - REC dans le moteur : il enregistre le jeu manuel, pas la sortie fusionnée (sinon la timeline se réenregistrerait) ;
  - horloge maître : la position du lecteur est publiée dans un atomique et lue avant chaque tick, sans verrou (le fil audio ne bloque jamais).
- **Audio** : analyse (`rustfft`), capture loopback / entrée, horloge partagée ; **MIDI** : MIDI Clock.
- **Application** : séquence et IA appliquées au changement de média (fil à 20 Hz), analyse hors verrou, REC (attente de la prise hors verrou), import `.lumaseq` revérifié, génération automatique, plafonds par groupe.
- **Interface** : écrans Timeline (canvas) et Live, colonne Lumière et réglages IA par média dans la Playlist ; en-tête compacté pour tenir à 1280 px avec 7 écrans.
- **Revue avant livraison** : « Retour séquence » ne remet plus à zéro l'ordre du manuel (les pads restaient éteints et la couleur LTP entre groupes changeait) ; un REC « écraser » interrompu par un saut dans le morceau ne vide que les plages parcourues ; dans la timeline, les éditions rapides d'un même champ forment un seul Ctrl+Z et l'enregistrement est différé de 300 ms (purgé avant lecture, REC, export, import et en quittant l'écran).
- **Tests** : 158 tests Rust, 0 échec (dont `rec_gap_keeps_manual`, `black_block_forces_dark`, `manual_override_returns_to_timeline`, `fade_restarts_from_reached_state`, `ai_group_cap` de `architecture.md` § 5.3). Clippy : aucun avertissement venant du nouveau code. `pnpm --dir ui build` sans erreur. Application de bureau lancée : journal sans erreur.
- **Essai réel** : V1 résolue, un son de 220 Hz joué par le lecteur est recapturé en loopback (50 mesures en 1,5 s), test `loopback_captures_what_the_computer_plays` (ignoré par défaut, il joue un son).
- **Vérifié dans l'aperçu navigateur** : timeline (peinture, génération, sélection, inspecteur, couper, zoom, déplacement au clavier à la ms, annuler/rétablir), écran Live, colonne Lumière et réglages IA par média. Captures : `clone-screens/S32-timeline-lot11.jpg`, `S37-live-lot12.jpg` (rendu 1280×720 réduit à 800×450 par le panneau).
- **Non vérifié** :
  - aucun vrai morceau analysé (BPM et sections testés sur signaux synthétiques) ;
  - rien cliqué dans la fenêtre Tauri (lecture avec séquence, REC, Live) : la logique est couverte par les tests `luma-app`, l'aperçu navigateur simule l'analyse et ne joue rien ;
  - micro réel et MIDI Clock réel non essayés.
- **Fonctionnalités indispensables** (79) : 43 faites, 31 partielles, 5 à faire.

