# Architecture : Luma (régie lumière inspirée des fonctionnalités de MyStrow)

Date : 2026-11-29. Sources : `replica/recon.md` et `replica/features.csv` (185 fonctionnalités). Les IDs S01–S41 et F01–F11 renvoient à la recon.

Le modèle du skill est prévu pour une application web : authentification, paiement, e-mail, hébergement. **Luma est un logiciel desktop local, mono-utilisateur et hors ligne.** Ces couches sont donc remplacées par celles d'une régie lumière temps réel.

---

## 1. Principes directeurs

1. **Le moteur ne dépend jamais de l'interface.**
   - Le DMX, l'audio et le MIDI tournent dans des threads natifs en Rust.
   - Si l'interface (webview) gèle ou plante, **la lumière continue de sortir**.
   - Cette règle est vérifiée par un test.
2. **Une seule entrée de commandes.**
   - Toutes les sources produisent le même `Command` : souris, MIDI, clavier, API HTTP, télécommande, OBS/vMix, manette, entrée DMX.
   - Chaque action n'est donc câblée qu'une fois.
3. **Une seule horloge.**
   - La position de lecture audio est l'horloge maître.
   - La timeline, le tick DMX, l'IA et la vidéo la lisent.
4. **Honnêteté matérielle.**
   - Aucun statut « connecté » sans preuve venant de l'appareil.
   - La simulation est une sortie à part entière, clairement étiquetée.
5. **Le moteur est déterministe et testable.**
   - `engine.tick(dt)` est une fonction pure de l'état et des commandes.
   - Les tests avancent image par image, sans matériel ni interface.

---

## 2. Pile technique

Les outils sont déjà présents sur la machine : Rust 1.94, Node 24, pnpm 10, Visual Studio 2022, WebView2 158, SQLite 3.44.

| couche | choix | pourquoi | licence |
| --- | --- | --- | --- |
| Coquille desktop | **Tauri 2** | binaire léger (environ 10 Mo contre plus de 100 pour Electron), cœur Rust natif, fenêtres multiples (2e écran, 3D), installateur MSI/NSIS intégré | MIT/Apache-2.0 |
| Interface | **React 19 + TypeScript + Vite** | écosystème le plus large et typage strict ; les vues « chaudes » sont dessinées en canvas, sans re-render React | MIT |
| État de l'interface | Zustand | store minimal ; l'état de vérité reste dans le moteur | MIT |
| Styles | Tailwind CSS et jetons issus de replica-design | thème sombre cohérent, sans CSS ad hoc | MIT |
| Moteur | crate Rust `luma-engine` (sans dépendance Tauri) | performance, threads temps réel, testable seul | — (le nôtre) |
| Sortie Art-Net | `std::net::UdpSocket` et notre implémentation d'Art-Net 4 | protocole simple et ouvert ; pas de dépendance | — |
| USB-DMX (ENTTEC Pro, série) | `serialport` | ports COM et VCP FTDI | MPL-2.0 (usage de la bibliothèque autorisé) |
| USB-DMX (Open DMX, FTDI D2XX) | `libftd2xx` (crate) et pilote FTDI D2XX | contrôle fin du break et du MAB | crate MIT ; **D2XX : licence FTDI, redistribution autorisée avec un produit utilisant une puce FTDI (à relire avant distribution)** |
| MIDI | `midir` | WinMM/CoreMIDI, entrée et sortie, horloge MIDI | MIT |
| Décodage audio | `symphonia` | MP3, WAV, FLAC, AAC, OGG en Rust pur | MPL-2.0 |
| Sortie et capture audio | `cpal` (WASAPI/CoreAudio) | sortie maîtresse et capture micro ; **capture loopback à vérifier (§ 12), repli : crate `wasapi`** | Apache-2.0 |
| Analyse audio | `rustfft` et **notre** détecteur d'onsets/BPM | pas d'aubio, qui est sous GPL-3 et donc incompatible avec une vente fermée | MIT/Apache-2.0 |
| Vidéo | `<video>` WebView2 dans une fenêtre Tauri sur le 2e écran, asservie à l'horloge ; **repli : libmpv** si MKV ou AVI ne sont pas lus (§ 12) | zéro dépendance au départ | libmpv : **LGPL uniquement avec une compilation `-Dgpl=false`** |
| 3D | **three.js** (fenêtre ou panneau web) avec cônes volumétriques en shader maison | standard, MIT, très bien documenté | MIT |
| Stockage | SQLite via `rusqlite` (feature `bundled`) et FTS5 | un fichier par show, transactions atomiques, recherche plein texte de la bibliothèque | domaine public / MIT |
| Sérialisation | `serde` et `serde_json` | colonnes JSON et API | MIT/Apache-2.0 |
| Serveur HTTP/WS local | `axum` et `tokio` | API REST et WebSocket de la télécommande | MIT |
| OBS | `obws` (OBS WebSocket v5) | client officiel du protocole public | MIT |
| Manette | `gilrs` | Xbox et PlayStation, multiplateforme | MIT/Apache-2.0 |
| QR code (télécommande) | `qrcode` | appairage | MIT/Apache-2.0 |
| Fixtures | Open Fixture Library et définitions QLC+ converties à la compilation | sources ouvertes avec attribution | **CC0** / **Apache-2.0** |
| Tests | `cargo test`, `proptest` (moteur), Vitest (interface), Playwright via WebDriver Tauri (E2E) | — | MIT |
| Paquet | Tauri bundler (NSIS) et signature de code | un installateur Windows ; macOS plus tard | — |

> **Licences** : aucune dépendance GPL n'est retenue.
> - Les MPL-2.0 (`serialport`, `symphonia`) n'imposent que la publication des fichiers MPL eux-mêmes s'ils sont modifiés.
> - Les attributions CC0 et Apache-2.0 des fixtures seront affichées dans « À propos ».

**Cible** : Windows 10/11 d'abord. macOS ensuite, car WKWebView se comporte différemment pour la 3D et la vidéo.

---

## 3. Modules (workspace Cargo et paquets front)

```
luma/
├─ crates/
│  ├─ luma-model     # types : Fixture, Profile, Group, Memory, Effect, Sequence, Show… (serde)
│  ├─ luma-engine    # Command, file de commandes, tick(), moteur de fusion, effets, timeline, IA lumière
│  ├─ luma-dmx       # trait DmxOutput : ArtNet, EnttecPro, OpenDmx, Simulation ; ArtPoll ; aiguillage
│  ├─ luma-audio     # décodage, lecture (horloge maître), capture, FFT, onsets/BPM, sections
│  ├─ luma-midi      # ports, mapping générique, profil APC mini mk2 (LED), MIDI Clock
│  ├─ luma-store     # SQLite : show (.lumashow), bibliothèque (library.db), migrations
│  ├─ luma-fixtures  # convertisseurs OFL / QLC+ .qxf / GDTF / XML MA → Profile
│  ├─ luma-server    # axum : API HTTP, WS télécommande, client OBS/vMix
│  └─ luma-app       # binaire Tauri : threads, pont IPC, fenêtres
└─ ui/
   ├─ src/views/      # S01 principale, S09 patch, S19 effets, S32 timeline, S37 live, S17 3D…
   ├─ src/canvas/     # rendus chauds : pads, plan 2D, timeline, forme d'onde, vu-mètres
   ├─ src/engine-link # client IPC typé (commandes et flux)
   └─ remote/         # page tablette servie par luma-server
```

### Threads à l'exécution

| thread | priorité | rôle |
| --- | --- | --- |
| `engine` | haute (MMCSS « Pro Audio » sous Windows) | vide la file de commandes, `tick()` à la cadence DMX (25 à 44 Hz, 40 Hz par défaut), produit la trame 4×512 |
| `dmx-out-N` | haute | un par sortie ; envoie la dernière trame (double buffer, sans verrou bloquant) |
| `audio-out` | callback cpal | joue le média et publie la position d'échantillon (horloge maître, atomique) |
| `audio-in` / `analysis` | normale | capture, FFT, onsets et BPM → `Command::AudioFeatures` |
| `midi-in` | normale | messages → `Command` |
| `server` | tokio | API HTTP, WS, OBS |
| interface | webview | rendu, envoi de commandes, abonnement aux flux |

**Minuterie Windows** : un `sleep` simple a une granularité d'environ 15,6 ms, ce qui fait trembler une trame de 25 ms. Le thread moteur utilise donc :
- `CreateWaitableTimerExW(CREATE_WAITABLE_TIMER_HIGH_RESOLUTION)` ;
- en repli, `timeBeginPeriod(1)` ;
- et une échéance absolue, pour éviter la dérive.

---

## 4. Échanges entre l'interface et le moteur natif

```
 ┌────────────── UI (WebView2 / React) ──────────────┐
 │  invoke("cmd", Command)        Channel<Frame>     │
 └───────┬───────────────────────────▲───────────────┘
         │ JSON (rare, petit)        │ binaire (25–44 Hz)
 ┌───────▼───────────────────────────┴───────────────┐
 │ luma-app : pont IPC                                │
 └───────┬───────────────────────────▲───────────────┘
 MIDI ──►│                           │
 API  ──►│   crossbeam::channel      │  snapshot (ArcSwap)
 OBS  ──►├──────► [file de Command] ─┤
 Pad  ──►│              ▼            │
 DMXin──►│      engine.tick(dt) ─────┴─► trame DMX ─► sorties
         │              └────────────────► LED APC (midi-out)
```

### 4.1 Commandes (interface → moteur)

- **Format** : `invoke("engine_command", { cmd })`, où `cmd` est un `enum Command` sérialisé en serde (tag `type`).
- **Typage** : les types TypeScript sont générés depuis Rust (`ts-rs` ou `specta`), donc aucune dérive entre les deux côtés.

**Familles de commandes** (une seule enum pour toutes les sources) :

| famille | exemples |
| --- | --- |
| Surface | `PadPress{page,col,row}`, `PadRelease`, `Fader{col,value}`, `Mute{col,on}`, `Master`, `Clear`, `Blackout`, `Tap`, `Go`, `GoBack`, `Flash{down}`, `FlashKill{down}`, `PageSet` |
| Projecteurs | `SetAttr{fixtures,attr,value}`, `Select`, `PositionXY`, `Sym` |
| Mémoires | `MemRecord{slot,mode}`, `MemRecall`, `MemRelease`, `MemSetBehavior`… |
| Effets | `EffectToggle{slot}`, `EffectStart{id}`, `EffectStopAll`, `EffectSpeed`, `EffectPreview{draft}` |
| Lecture | `Play`, `Pause`, `Seek{ms}`, `Next`, `Prev`, `Goto{idx}`, `Cartouche{n}` |
| Timeline | `SeqRecStart{tracks,mode}`, `SeqRecStop` ; l'édition des blocs passe par le store (§ 6) |
| Live / IA | `LiveMode{musical,ambiance,manual}`, `AudioFeatures{...}` (interne) |
| Sortie | `OutputConfigure{...}`, `OutputConnect`, `OutputEnable{on}` |
| Show | `ShowLoaded{id}` : le moteur recharge son état depuis le store |

- **Retour** : `Result<Ack, EngineError>`, avec un message clair. Aucune erreur silencieuse.

### 4.2 Flux (moteur → interface)

Les flux passent par un `tauri::ipc::Channel` en **octets bruts**, pas en événements JSON.

| flux | cadence | contenu |
| --- | --- | --- |
| `frame` | cadence DMX, souvent limitée à 30 Hz côté interface | 4×512 octets et état calculé par projecteur (couleur RGB affichable, intensité, pan et tilt), soit environ 2 à 10 Ko |
| `surface` | à chaque changement | état des pads et LED, faders, page, mémoires actives, effets actifs |
| `transport` | 30 Hz | position en ms, média courant, BPM, état musical (CALME, BEAT, MONTÉE, DROP, PEAK), niveaux |
| `status` | à chaque changement | sorties (voir § 8.4), MIDI, serveur, erreurs |

- Le moteur publie un **snapshot immuable** (`ArcSwap`). Le pont le lit sans bloquer le tick.
- Si l'interface prend du retard, les images intermédiaires sont **abandonnées**, jamais mises en file.
- **Canvas** (`requestAnimationFrame`), directement depuis ce flux : le plan 2D, la timeline, la forme d'onde et les grands vu-mètres, dont le nombre d'éléments n'est pas borné.
- **DOM accessible** : la grille de pads (`role=grid`) et les faders (`role=slider`), pour le clavier et le lecteur d'écran. Les mises à jour à chaque image écrivent des variables CSS via `ref`, sans re-render React. Voir `replica/design/components.md`.

### 4.3 Sécurité en live

- Un watchdog surveille la webview. Si elle ne répond plus, le moteur continue. Un redémarrage de la fenêtre resynchronise l'interface depuis le snapshot.
- Quitter Luma, ou un plantage du moteur, déclenche une dernière trame « hold » ou « blackout », au choix dans les réglages, avant la fermeture des ports.
- Tests : `engine_survives_ui_freeze` (simulé en bloquant le pont) et `last_frame_on_exit`.

---

## 5. Moteur de fusion : les règles

C'est le **cœur caché** relevé par la recon. On utilise le vocabulaire standard des consoles :
- **HTP** (Highest Takes Precedence) pour l'intensité ;
- **LTP** (Latest Takes Precedence) pour les autres attributs.

### 5.1 Modèle

- **Attributs** : `Dimmer`, `Color(RGB linéaire)`, `ColorWheel`, `Strobe`, `Pan`, `Tilt`, `PanTiltSpeed`, `Gobo`, `GoboRot`, `Prism`, `Zoom`, `Focus`, `Special(n)`.
- Le moteur calcule un **état logique** par projecteur et par attribut. Le **patch** le convertit ensuite en canaux DMX :
  - conversion couleur vers RGBW/A/UV ou index de roue ;
  - 16 bits ;
  - plage utile ;
  - bande strobe ;
  - limites et inversions pan/tilt.

### 5.2 Pile de couches

Chaque image, les couches sont évaluées du bas vers le haut :

| ordre | couche | règle |
| --- | --- | --- |
| 1 | **Valeurs par défaut du patch** | base (dimmer 0, pan/tilt au centre, valeur par défaut du canal) |
| 2 | **Séquence / timeline** du média en mode Séquence | LTP sur ce que contiennent ses blocs ; intensité de groupe pondérée par le bloc |
| 3 | **IA lumière / Live** | LTP couleur et position, intensité plafonnée par `max_level` du groupe |
| 4 | **Manuel : pads et faders de groupe** | la couleur du pad est en LTP ; le fader de groupe **multiplie** l'intensité du groupe |
| 5 | **Mémoires actives** | **partielles** : une mémoire n'écrit que les attributs enregistrés. Intensité en HTP entre mémoires, pondérée par le fader de colonne MEM ; autres attributs en LTP par ordre d'activation |
| 6 | **Effets** (E1–E8, FX) | modulent la valeur sous-jacente (Dimmer : multiplication ; Color/Pan/Tilt : remplacement ou décalage selon la forme). AMP = fader FX. Exclusifs par défaut, superposés si l'option est cochée |
| 7 | **Overrides temporaires** | Flash, Flash solo, FLASH KILL, pad couleur sur fader baissé, action manuelle pendant une séquence |
| 8 | **Globaux** | mute de colonne → 0 ; master × ; **Blackout** → dimmer 0 (prioritaire sur tout) ; sortie DMX coupée → aucun envoi |

### 5.3 Correspondance avec les comportements documentés

| comportement | règle moteur | test |
| --- | --- | --- |
| Mémoire « juste un gobo » levée par-dessus un look | couche 5, n'écrit que `Gobo` | `partial_memory_only_touches_its_attrs` |
| Pad mémoire en interrupteur (un autre pad de la même colonne la remplace) | exclusion par colonne | `toggle_replaces_in_column` |
| Flash / Flash solo | couche 7, active tant que la touche est maintenue ; solo = masque des autres mémoires | `flash_solo_masks_others_while_held` |
| FLASH KILL + pad | couche 7 : seul le groupe visé garde son intensité | `flash_kill_isolates_group` |
| FLASH (bouton) | intensité des mémoires actives forcée à 100 % tant qu'il est maintenu | `flash_all_memories_full` |
| Override pendant Play Lumière, puis retour | une action manuelle sur un groupe crée un override à fondu ; relâchement ou CLEAR → retour à la couche 2 | `manual_override_returns_to_timeline` |
| Hors des blocs de la timeline, le manuel reste actif ; un bloc **Noir** force le noir | couche 2 vide = transparente ; bloc Noir = dimmer 0 en LTP | `rec_gap_keeps_manual`, `black_block_forces_dark` |
| Changer de page ne change pas la lumière | la page ne réaffecte que la surface, jamais l'état | `page_change_is_lightless` |
| Effet d'intensité sans couleur = rien de visible | Dimmer multiplie une couleur nulle | `dim_effect_needs_color` |
| Plafond IA par groupe | couche 3, borne `max_level` | `ai_group_cap` |
| Fondus (mémoire, cue, bloc) | interpolation temporelle sur l'horloge maître, depuis l'état **effectivement atteint** | `fade_restarts_from_reached_state` |

> Ce tableau sert de **spécification des premiers tests** de `luma-engine`. Ils sont écrits avant le code (TDD) et passent sans matériel.

---

## 6. Stockage

### 6.1 Fichiers

| fichier | format | emplacement | rôle |
| --- | --- | --- | --- |
| `*.lumashow` | SQLite (schéma `replica/schema.sql`) | choisi par l'utilisateur | **un show complet** : patch, groupes, mémoires, effets, playlist, séquences, layouts, réglages du show |
| `library.db` | SQLite en lecture seule et FTS5 | dans l'installation | bibliothèque de fixtures OFL et QLC+ convertie à la compilation |
| `user-library.db` | SQLite | `%APPDATA%\Luma\` | fixtures créées ou importées par l'utilisateur (« Mes projecteurs »), effets personnels réutilisables. **Lot 7 (1re partie)** : pour l'instant un JSON par profil dans `%APPDATA%\Luma\library\` ; la base viendra avec OFL/QLC+ embarqués |
| `settings.json` | JSON | `%APPDATA%\Luma\` | réglages machine : sorties, ports MIDI, raccourcis, API, derniers shows |
| `recovery/*.lumashow` | SQLite | `%LOCALAPPDATA%\Luma\recovery\` | sauvegarde automatique toutes les 30 s, et après chaque modification structurante |
| Médias | fichiers d'origine | référencés par chemin **relatif au show** et par chemin absolu de secours | jamais copiés par défaut ; option « Rassembler les médias » |
| Exports | `.lumapatch`, `.lumaseq`, `.lumafx` (JSON) | — | partage d'un patch, d'une séquence ou d'un effet entre shows. Extensions propres, pas celles de MyStrow |

### 6.2 Règles SQLite

- **Identifiants** : UUID v7 en `TEXT`, générés par l'application. SQLite n'a pas `gen_random_uuid()`.
- **Pas de colonne propriétaire ni de RLS.**
  - Le fichier est local et mono-utilisateur. L'accès est géré par les permissions du système de fichiers.
  - Les règles du skill pour le web (owner, RLS) ne s'appliquent pas.
- **Dates** : `TEXT` ISO-8601 UTC (`strftime('%Y-%m-%dT%H:%M:%fZ')`).
- **Temps du show** en `INTEGER` millisecondes.
- **Charges imbriquées en colonnes JSON**, validées par `json_valid` :
  - couches d'effet ;
  - valeurs des cues ;
  - contenu des blocs ;
  - modes des fixtures.

  Normaliser « cue × projecteur × attribut » ferait exploser le nombre de lignes et ralentirait l'ouverture.
- **Contraintes réelles** : `CHECK` sur les adresses 1–512, les univers 1–4, les enums et les plages 0–100. `UNIQUE` sur :
  - la case mémoire (page, col, row) ;
  - les slots E1–E8 ;
  - le code de groupe ;
  - l'ordre de la playlist.
- **Pas d'unicité sur (univers, adresse)** : deux projecteurs identiques à la même adresse est un usage voulu. Le chevauchement est une **alerte** (vue `v_address_overlaps`), pas une contrainte.
- **Clés étrangères** activées (`PRAGMA foreign_keys=ON`) avec un `ON DELETE` décidé pour chacune.
- **Migrations** : `PRAGMA user_version` et des scripts numérotés dans `luma-store`. Ouvrir un show plus ancien le migre dans une **copie** : l'original est conservé et l'utilisateur est prévenu.

### 6.3 Enregistrement sûr

- **Pas de WAL sur le fichier de show.** Les fichiers annexes `-wal` et `-shm` empêcheraient de copier simplement le show sur une autre machine.
- Pendant l'édition, Luma travaille sur une **copie de travail** dans `recovery/`. « Enregistrer » fait `VACUUM INTO 'show.tmp'`, puis un `fsync` et un renommage atomique vers la destination.
- Au démarrage, si une copie de récupération est plus récente que le show, Luma propose de la restaurer.

### 6.4 Undo / redo

Toutes les modifications du show passent par des commandes d'édition réversibles (`EditOp`) dans `luma-store` :
- une pile par show ;
- Ctrl+Z / Ctrl+Y dans le patch, la timeline et les effets ;
- regroupement des glissements continus en une seule opération.

---

## 7. API du moteur (contrat interne et externe)

La recon ne prévoit ni webhooks ni jobs serveur. Les « routes » sont donc :
1. les commandes IPC (§ 4) ;
2. l'**API HTTP locale**, qui reprend la sémantique publique documentée de l'original, sous un port différent ;
3. des tâches locales.

### 7.1 API HTTP locale (`luma-server`)

- **Adresse** : `http://127.0.0.1:9595/api/`. Port par défaut ≠ 8765, pour pouvoir coexister avec MyStrow.
- **Accès** : réservé à `127.0.0.1` par défaut. Sur le réseau local, une case à cocher l'active, et une **clé** est exigée dans l'en-tête `Authorization: Bearer`.
- **Réponses** : JSON `{"ok":true}` ou `{"ok":false,"error":"…"}` avec un code 4xx explicite.

| méthode et chemin | rôle | qui | entrée | sortie | flux |
| --- | --- | --- | --- | --- | --- |
| GET /api/state | état complet (faders, mémoires, effets, transport, sorties) | local / clé | — | JSON | F11 |
| GET /api/memories | 64 cases × pages : vide, active, couleur | idem | — | JSON | F11 |
| GET /api/effects | effets (usine et utilisateur) | idem | — | JSON | F11 |
| GET /api/playlist | médias, modes, position | idem | — | JSON | F11 |
| POST /api/memory/{col}.{row} | basculer une mémoire | idem | `?page=` | ok | F03, F11 |
| POST /api/effect/{nom\|slot} | lancer ou arrêter un effet | idem | — | ok / 404 | F04 |
| POST /api/effects/stop | arrêter tous les effets | idem | — | ok | — |
| POST /api/speed/{0-100} | vitesse globale des effets | idem | — | ok | — |
| POST /api/level/{col}/{v} | niveau d'un fader (0–100, ±n) | idem | — | ok | — |
| POST /api/mute/{col}/{0\|1} | mute d'une colonne | idem | — | ok | — |
| POST /api/fixtures | couleur, niveau ou strobe de projecteurs | idem | `{"events":[{"type":"color","ids":[…],"color":"#0040ff"}]}` | ok | — |
| POST /api/blackout | noir complet | idem | — | ok | — |
| POST /api/play · /pause · /next · /prev · /goto/{n} | transport | idem | — | ok | F07 |
| POST /api/cartouche/{0-3} | cartouche | idem | — | ok | — |
| POST /api/go · /goback | mémoire suivante ou précédente | idem | — | ok | F07 |
| WS /remote | télécommande tablette : flux `surface` et envoi de `Command` | appareil appairé (jeton issu du QR) | JSON | JSON | F10 |

**Sorties vers l'extérieur** :
- client **OBS WebSocket v5** : on s'abonne à `CurrentProgramSceneChanged` et on applique la table scène → action ;
- client **vMix** par son API TCP publique : on sonde l'entrée active.

**Aucun webhook.**

### 7.2 Tâches locales

| tâche | déclencheur | rôle |
| --- | --- | --- |
| Autosave | toutes les 30 s et après chaque opération structurante | copie de récupération (§ 6.3) |
| Analyse audio d'un média | premier ajout ou ouverture de la timeline | forme d'onde, beats et BPM mis en cache dans `media_analysis` |
| Découverte Art-Net | ouverture de S02, puis ArtPoll toutes les 3 s | liste des nodes et statut confirmé |
| Re-scan MIDI | branchement ou débranchement | détection de l'APC mini mk2 et resynchronisation des LED |
| Départ programmé | heure choisie | `Command::Goto(0)` et `Play` |
| Index de la bibliothèque | compilation (build.rs) | conversion OFL et QLC+ vers `library.db` |

---

## 8. Protocoles

### 8.1 Art-Net 4 (UDP 6454)

- **ArtDMX** (OpCode 0x5000) :
  - séquence 1–255, incrémentée par paquet et par univers ;
  - adresse de port sur 15 bits (Net, Sub-Net, Universe) ;
  - longueur paire de 2 à 512.
  - Envoi **unicast** vers l'IP du node aiguillé. Broadcast seulement en option, et déconseillé.
- **ArtPoll / ArtPollReply** (0x2000 / 0x2100) :
  - découverte ;
  - lecture du nom, de l'IP et des ports du node.
- **Cadence** : la trame est renvoyée même sans changement, au moins toutes les 1 s (keep-alive), et sinon à la cadence du moteur.
- **Socket** : avec `SO_REUSEADDR`, l'écoute des ArtPollReply cohabite avec un autre logiciel. **Une seule application doit émettre vers un node donné.**
- **Aiguillage** : chaque ligne 1–4 a un univers Luma, un univers Art-Net et un node (IP), avec un état actif, miroir ou désactivé.

### 8.2 USB-DMX

- **ENTTEC DMX USB Pro** (et compatibles) :
  - trame API : `0x7E`, label, longueur LSB/MSB, données, `0xE7` ;
  - label 6 = « Output Only Send DMX » avec start code 0 et 512 canaux ;
  - port série virtuel (vitesse ignorée).
- **ENTTEC Open DMX / FTDI simple** :
  - 250 000 baud, 8N2 ;
  - **break ≥ 92 µs** (on vise environ 110 µs) et **MAB ≥ 12 µs**, générés par le logiciel ;
  - start code 0 puis 512 octets.
  - Avec D2XX : `FT_SetBreakOn/Off`.
  - Avec le port COM VCP (votre configuration indique COM3) : le break passe par `SetCommBreak`, dont le timing est moins précis. **Il est à mesurer.**
- **Un univers par interface USB.** Plusieurs univers demandent de l'Art-Net.
- **Port exclusif** : en cas d'échec d'ouverture, l'interface affiche « Port occupé par un autre logiciel ». **MyStrow doit être fermé** pendant les tests sur COM3.

### 8.3 MIDI

- **Entrées** : Note On/Off (pads) et Control Change (faders), via `midir`.
- **APC mini mk2** :
  - mapping des notes et CC selon **le document de protocole publié par Akai** (à télécharger depuis le site d'Akai, avec votre accord) ;
  - LED RGB des pads pilotées par Note On (vélocité = couleur de palette, canal = luminosité ou clignotement) ou par SysEx RGB ;
  - **tout doit être vérifié sur le contrôleur réel.**
- **MIDI Clock** : 24 impulsions par noire (`0xF8`), Start, Stop et Continue (`0xFA`, `0xFC`, `0xFB`). Le BPM est lissé sur environ 2 temps.
- **Profils** : un fichier JSON par contrôleur (structure, notes et CC, palette de LED). L'assistant de mapping (S24) en crée un nouveau.

### 8.4 Statuts affichés (honnêteté matérielle)

| sortie | « Connecté » seulement si… | sinon |
| --- | --- | --- |
| Art-Net | un **ArtPollReply** de cette IP a été reçu depuis moins de 10 s | « Envoi en cours, node non confirmé » (orange) |
| USB | le port est **ouvert** sans erreur et l'écriture ne renvoie pas d'erreur | « Déconnecté » ou « Port occupé » (rouge) |
| Simulation | jamais « connecté » | badge permanent **SIMULATION, aucune sortie physique** |
| MIDI | port ouvert, et pour l'APC une réponse SysEx d'identité reçue si le modèle la fournit | « Contrôleur non détecté » |

> **Note : le DMX512 est unidirectionnel.** Une sortie USB ouverte ne prouve pas que les projecteurs reçoivent le signal. L'interface ne l'affirme jamais.

### 8.5 Autres

- HTTP/1.1 et WebSocket (axum) pour l'API et la télécommande.
- OBS WebSocket v5 (auth SHA-256).
- vMix : API TCP 8099.
- Entrée DMX depuis une console : réception ArtDMX sur un univers configuré en entrée, puis table canal → tranche.

---

## 9. Audio, vidéo et horloge

- **Lecture** :
  - `symphonia` décode le média, et `cpal` le joue sur le périphérique choisi ;
  - le callback compte les échantillons joués, ce qui donne `position_ms` (atomique), l'**horloge maître** ;
  - le volume par média et le master sont appliqués dans le callback ;
  - les fondus d'entrée et de sortie sont des rampes.
- **Analyse** (thread séparé, les données ne passent jamais par la webview) :
  - FFT de 2048 points avec un saut de 512 ;
  - bandes : graves 20–250 Hz, médiums 250 Hz–4 kHz, aigus 4–20 kHz ;
  - RMS ;
  - flux spectral pour les onsets ;
  - autocorrélation et filtre de tempo (40–200 BPM) ;
  - machine à états CALME, BEAT, MONTÉE, DROP, PEAK sur l'énergie lissée et ses dérivées ;
  - **pré-analyse hors ligne** des fichiers de la playlist, avec beats exacts mis en cache.
- **Sources du mode Live** : sortie système (loopback WASAPI), micro ou ligne, MIDI Clock.
- **Vidéo** :
  - fenêtre Tauri plein écran sur le moniteur choisi, avec un `<video>` asservi à l'horloge maître ;
  - recalage si l'écart dépasse 40 ms ;
  - la déformation 4 coins se fait en CSS `matrix3d` ;
  - **repli libmpv** si un format n'est pas lu (§ 12).
- **Images et pages web** : fenêtre de sortie (`<img>` ou `<iframe>`).

---

## 10. Plans 2D et 3D

- **Plan 2D** : canvas 2D alimenté par le flux `frame` (couleur et intensité par projecteur). Le placement est enregistré dans `fixtures.pos2d_*`.
- **Plan 3D** : three.js dans un panneau ou une fenêtre séparée.
  - Faisceaux : cônes avec un shader volumétrique additif (atténuation en profondeur et brouillard), gobo projeté par une texture de spot.
  - Pan et tilt appliqués depuis l'état logique, en respectant les limites du patch.
  - Qualité Bas, Moyen ou Haut : nombre d'échantillons du shader et ombres.
  - Décors : **créés par nous** en GLB, plus l'import GLB/GLTF de l'utilisateur.
- **Isolation** : la 3D lit le même flux que le reste et n'écrit **jamais** de lumière. Elle peut ramer sans affecter la sortie DMX.

---

## 11. Les points délicats

| sujet | réponse |
| --- | --- |
| Gigue du timer | minuterie haute résolution et échéance absolue (§ 3) ; mesure du jitter exposée dans le Moniteur DMX |
| Courses entre sources | une seule file de commandes consommée par un seul thread, donc pas de verrou sur l'état |
| Interface lente | snapshots avec abandon d'images ; le moteur ne bloque jamais sur l'IPC |
| Idempotence | les commandes toggle de l'API sont explicites (`/memory` bascule, `?state=on` force un état) pour qu'un automate puisse rejouer sans effet de bord |
| Conflits de port | DMX USB, MIDI (exclusif sous Windows), HTTP 9595 : message clair, pas de nouvel essai en boucle |
| Pare-feu Windows | première émission Art-Net ou écoute HTTP sur le LAN : demande système ; le diagnostic l'explique |
| Fichiers médias déplacés | chemin relatif, puis absolu, puis recherche par nom dans le dossier du show ; sinon « Localiser… » |
| Fixtures hétérogènes | un convertisseur par format vers `Profile`, avec relecture d'import (S13) et canaux inconnus mappés en `Special` |
| Perte de données | copie de travail, autosave, enregistrement atomique, migration dans une copie |
| Plantage | `panic = "abort"` refusé dans le moteur ; chaque thread est sous `catch_unwind` et redémarré, avec journal dans `%LOCALAPPDATA%\Luma\logs` |
| Fuseaux horaires | seul le départ programmé utilise l'heure locale ; tout le reste est en temps relatif du show |
| RGPD | aucune donnée envoyée : pas de compte, pas de télémétrie par défaut |
| Coexistence avec MyStrow | port API différent ; Art-Net avec `SO_REUSEADDR` ; COM et MIDI exclusifs, donc fermer MyStrow pour les tests matériels |

---

## 12. Vérifications ouvertes avant de s'engager

| # | question | comment | conséquence si non |
| --- | --- | --- | --- |
| V1 | `cpal` sait-il capturer la sortie système (loopback WASAPI) ? | prototype de 30 lignes | utiliser la crate `wasapi` pour la capture Windows |
| V2 | WebView2 lit-il MKV et AVI ? | fichier test dans une fenêtre Tauri | repli libmpv (compilation LGPL) dans une fenêtre native |
| V3 | Le break et le MAB via VCP (COM3) respectent-ils les minimums DMX ? | oscilloscope, analyseur logique ou projecteur réel | imposer D2XX pour l'Open DMX |
| V4 | Protocole LED de l'APC mini mk2 | document Akai et contrôleur branché | adapter `luma-midi` |
| V5 | Licence de redistribution FTDI D2XX | relire la licence actuelle | demander à l'utilisateur d'installer le pilote lui-même |
| V6 | Performances de la 3D volumétrique sur la carte graphique de la machine | scène de 30 projecteurs | niveau « Bas » par défaut |

### Matrice de vérification matérielle

Tous les statuts sont « non testé » au départ.

| sortie / périphérique | test | statut |
| --- | --- | --- |
| Simulation | tests automatiques et plan 2D | **testé** (tests luma-dmx, runtime, luma-app ; interface) |
| Art-Net (node réel) | ArtPollReply reçu et projecteur qui réagit | **non testé** : aucun node sur le réseau le 2026-11-29 |
| Art-Net (sans matériel) | paquets ArtDMX reçus par un socket UDP en boucle locale | **testé** (test `loopback_routes_mirror_and_honest_status`) |
| ENTTEC Open DMX | projecteur qui réagit et timing mesuré | **non testé** : aucune interface FTDI branchée. COM3 sur cette machine = port série Intel AMT, refusé par Luma |
| ENTTEC DMX USB Pro | réponse label 3 puis projecteur qui réagit | **non testé** sur matériel ; protocole testé sur port simulé |
| APC mini mk2 | pads, faders, LED | **non testé** : aucun contrôleur AKAI branché le 2026-11-29 |
| Capture loopback | jauge qui bouge avec Spotify | non testé |
| MIDI Clock (loopMIDI et VirtualDJ) | BPM stable | non testé |
| 2e écran vidéo | lecture synchronisée | non testé |

---

## 13. Ordre de construction

1. **Tranche verticale** (prouve la pile de bout en bout) :
   - **Écrans** : S01 réduit (1 colonne de pads et son fader, bouton DMX), S09 et S11 réduits (un profil RGB générique, adresse, univers), S02 (IP Art-Net) et le badge Simulation.
   - **Tables** : `show_meta`, `profiles`, `fixtures`, `groups`, `group_members`.
   - **Commandes** : `PadPress`, `Fader`, `Blackout`, `OutputConfigure`, `OutputConnect`.
   - **Flux** : `frame`, `status`.
   - **Fin de l'étape** : enregistrer et ouvrir le show ; un rond change de couleur sur le plan 2D ; les trames atteignent la sortie (Simulation) à cadence régulière ; la lumière ne se coupe pas quand l'interface gèle.
2. **Fonctionnalités indispensables (MVP, lots de la recon § 13)** :
   - `dmx-core` et `output` : 4 univers, aiguillage, ArtPoll, ENTTEC Pro et Open DMX (S02–S04, S07).
   - `fixtures` et `patch` : `library.db` (OFL et QLC+), import `.qxf`, multi-modes, couleurs RGBW/roue, 16 bits, auto-adresse, chevauchements, undo (S09–S14).
   - `groups`, `live` et `engine` : 6 groupes, surface 8 colonnes, mémoires partielles, fondus, CLEAR, blackout, TAP, **règles du § 5 entièrement testées** (S01, S20).
   - `stage-2d` (S01, S15).
   - `player` : playlist audio, modes par média, horloge maître (S01, S31).
   - `midi` : APC mini mk2 et LED (S23).
   - `project` : enregistrer, ouvrir, autosave et récupération.
3. **Fonctionnalités importantes, par lot** :
   - Lot 2 : effets et lyres (S16, S19).
   - Lot 3 : timeline et REC (S32–S34).
   - Lot 4 : IA et Live (S35–S37).
   - Lot 5 : 3D (S17, S18).
   - Lot 6 : vidéo, cartouches, API, télécommande, OBS (S27–S29, S38–S40).
4. **Fonctionnalités optionnelles**, puis les corrections issues de replica-entrepreneur, une fois cette étape lancée.

---

## 14. Chiffres

- **Tables** : 21 (`replica/schema.sql`).
- **Commandes IPC** : environ 45.
- **Routes HTTP** : 20 (19 HTTP et 1 WS).
- **Crates** : 9.
- **Fenêtres** : principale, 3D, sortie vidéo.
