# Feuille de route de Luma

Mise à jour : 30 novembre 2026. Source de vérité ligne par ligne : [`replica/features.csv`](replica/features.csv).

## Où en est-on

| | faites | partielles | à faire |
| --- | --- | --- | --- |
| Fonctionnalités **indispensables** (79) | 43 | 31 | 5 |
| Toutes fonctionnalités (174 hors périmètre exclu) | 63 | 47 | 64 |

**Règles qui valent pour chaque lot** :
- Le moteur est testé avant l'interface (TDD sur les règles de fusion).
- Chaque fonctionnalité est réellement opérationnelle : pas de maquette ni de bouton factice.
- Aucun matériel n'est déclaré fonctionnel sans essai réel. La simulation reste toujours disponible.
- Tous les libellés, valeurs visuelles et ressources sont écrits pour Luma : rien n'est repris de la régie de référence.
- `features.csv`, `build-log.md` et les captures sont mis à jour à la fin de chaque lot.

### Définition de « fait » pour un lot

- [ ] tests Rust des nouvelles règles, 0 échec, 0 avertissement
- [ ] `pnpm --dir ui build` sans erreur
- [ ] écran vérifié à 1280×720, au clavier seul, sans erreur console
- [ ] états vide, chargement, erreur et contenu long traités
- [ ] application de bureau lancée, journal sans erreur
- [ ] `features.csv` et `build-log.md` à jour, captures dans `replica/clone-screens/`

---

## Terminé

| lot | contenu | date |
| --- | --- | --- |
| 0. Étude et cadrage | reconnaissance, architecture, design system, schéma SQL | 29/11/2026 |
| 1. Tranche verticale | moteur 40 Hz, patch générique, console, plan 2D, show `.lumashow`, application Tauri | 29/11/2026 |
| 2. Sorties (logiciel) | Art-Net 4, USB Pro, Open DMX, changement à chaud, écran Sortie, garde-fous des ports | 29/11/2026 |
| 3. MIDI (logiciel) | profil APC mini mk2, LED RGB, identification, onglet Contrôleur MIDI | 29/11/2026 |
| 4. Sécurité du travail | sauvegarde automatique, récupération après plantage, confirmation à la fermeture | 29/11/2026 |
| 5. Mémoires | REC, mémoires partielles, interrupteur, flash, flash solo, fondus, fader et mute de colonne | 29/11/2026 |
| 7. Bibliothèque et patch (1re partie) | « Mes projecteurs », import QLC+ `.qxf`, multi-modes, 16 bits, roue de couleurs, réglages lyre, annuler/rétablir, multi-sélection, dupliquer, groupes G/H, export/import `.lumapatch` | 29/11/2026 |
| 7. Bibliothèque et patch (2e partie) | éditeur de profil manuel, plage utile, RGBA, tri, assistant de nouveau patch, patch de démonstration, export CSV, plan 2D multi-sélection (rectangle, Ctrl+A, flèches), alignement et répartition | 29/11/2026 |
| 8. Effets et lyres (1re partie) | couche 6 du moteur, éditeur à couches, 8 effets d'usine + restaurer, E1–E8, exclusifs/superposés, vitesse globale, TAP, pad XY, positions mémorisées, figures pan/tilt | 29/11/2026 |
| 8. Effets et lyres (2e partie) | grouper et départ, pendule et carré, symétrie SYM, couche 7 (FLASH, FLASH KILL), bouton multifonction, menu mémoire (renommer, couleur, déplacer) | 29/11/2026 |
| 10. Player audio (1re partie) | crate `luma-audio` (symphonia + cpal), playlist dans le show, pauses fixes ou indéfinies, enchaînement automatique, volume par média et général, boucle, fondus, chemins relatifs et « Localiser », écran Playlist | 30/11/2026 |
| 11. Timeline et REC Lumière | couche 2 du moteur sur l'horloge du lecteur, éditeur canvas (pistes groupe, projecteur, effets ; forme d'onde et temps), 7 types de blocs, fondus et interpolations, déplacer, étirer, couper, copier, verrouiller, peinture, zoom à la ms, annuler/rétablir, REC Lumière à passes multiples, override manuel, export/import `.lumaseq` | 30/11/2026 |
| 12. Analyse audio, IA lumière et Live | FFT par bandes, RMS, onsets, BPM 40–200, sections ; loopback WASAPI (V1 vérifiée), entrée micro/ligne, MIDI Clock ; couche 3 (IA par règles), réglages par média, 6 effets DROP, plafonds par groupe ; mode Live Musical/Ambiance/Manuel ; génération automatique d'une séquence | 30/11/2026 |

---

## Prochaine étape recommandée

Avant d'ouvrir un nouveau lot, **un essai d'une heure dans l'application de bureau avec de vrais morceaux** :
1. ajouter 2 ou 3 morceaux de styles différents à la playlist ;
2. ouvrir la Timeline : vérifier que le BPM, les temps et les sections tombent juste à l'oreille ;
3. générer une séquence, l'éditer, la jouer ; faire une passe REC ;
4. passer un morceau en mode IA, puis essayer le mode Live sur le son de l'ordinateur.

Les seuils de l'analyse (sections, onsets) n'ont été réglés que sur des signaux synthétiques : c'est le point le plus susceptible de demander des retouches. Ensuite, dès qu'un équipement est disponible, le lot 6.

## Prochains lots (ordre recommandé)

L'ordre suit la boucle principale d'un show : **déclarer ses projecteurs → jouer en direct → suivre la musique → préparer un show complet.** Les tailles reprennent l'échelle de la recon : S = quelques jours, M = quelques semaines, L = un trimestre.

### Lot 6 : Essais sur matériel réel (S, nécessite votre matériel)

Le seul lot que je ne peux pas faire seul. Il est à mener dès qu'un équipement est disponible.

| essai | critère de réussite | statut |
| --- | --- | --- |
| Node Art-Net | apparaît dans « Rechercher », statut « Connecté », un projecteur suit un fader | non fait |
| ENTTEC DMX USB Pro | statut « Connecté » (réponse du boîtier), projecteur qui réagit | non fait |
| Open DMX (FTDI) | projecteur qui réagit sans scintillement ; break et MAB mesurés à l'oscilloscope (V3) | non fait |
| AKAI APC mini mk2 | statut « Connecté », chaque bouton conforme au tableau de correspondance, LED correctes (V4) | non fait |
| Cohabitation | MyStrow fermé puis ouvert : Luma signale clairement le port occupé | non fait |
| Lyre réelle (lots 7-8) | pan/tilt 16 bits sans saut, inversions et limites dans le bon sens, obturateur ouvert au repos, effet Cercle fluide | non fait |
| Fichiers QLC+ réels | quelques `.qxf` de la bibliothèque QLC+ (PAR, lyre, roue de couleurs) importés et patchés sans erreur | non fait |

Tout écart découvert pendant ces essais doit être corrigé avant le lot suivant.

### Lot 7 : Bibliothèque de projecteurs et patch complet (L) — 1re partie livrée

C'est la condition pour piloter de vrais parcs (lyres, barres LED, stroboscopes).

**Livré le 29/11/2026** : bibliothèque « Mes projecteurs » (`%APPDATA%\Luma\library`) avec recherche et filtre fabricant, import QLC+ `.qxf` (deux formes du format), multi-modes, pan/tilt 16 bits, roue de couleurs indexée, valeurs par défaut (pan/tilt au centre, obturateur ouvert), réglages lyre (inversions, swap, limites), annuler/rétablir (Ctrl+Z / Ctrl+Y), filtre de la liste, multi-sélection (renommer en série, dupliquer, retirer), groupes G et H, export/import `.lumapatch`.

**2e partie livrée le 29/11/2026** : éditeur de profil manuel (modes, canaux typés, valeur par défaut, plage utile ; copie modifiable des profils existants), conversion RGBA, tri de la liste, assistant de nouveau patch, patch de démonstration, export CSV, plan 2D (clic, Ctrl+clic, rectangle, Ctrl+A, flèches), alignement et répartition en une étape annulable.

**Reste à faire** (détail ci-dessous) :
- OFL et QLC+ embarqués dans `library.db` + FTS5 : demande de télécharger et redistribuer des milliers de fichiers tiers, à faire avec votre accord ;
- import OFL JSON, grandMA, GDTF ;
- UV, calibration des roues, bande strobe ;
- familles et groupes de sélection ;
- XLSX natif, plan de feu PDF ;
- panneau projecteur du plan 2D (couleur, dimmer, strobe, roue, gobo) : il demande un « programmeur » par projecteur dans le moteur ;
- essai de l'import sur de vrais fichiers de la bibliothèque QLC+.

- **Bibliothèque** :
  - Open Fixture Library (CC0) et définitions QLC+ (Apache-2.0) converties à la compilation dans `library.db` ;
  - recherche plein texte (FTS5), filtre fabricant, attribution des sources.
- **Profils** :
  - multi-modes, canaux 16 bits ;
  - plage utile par canal, bande strobe, valeurs par défaut.
- **Import** : QLC+ `.qxf` (indispensable), OFL JSON, puis XML GrandMA et GDTF.
- **Éditeur de profil manuel** (« Mes projecteurs »).
- **Couleurs** : conversion vers RGBA, UV et roue de couleurs indexée ; calibration des roues.
- **Patch** :
  - annuler / rétablir (`EditOp`, Ctrl+Z / Ctrl+Y) ;
  - tri, filtre, fiche détaillée ;
  - multi-sélection (renommer en série, grouper, supprimer) ;
  - dupliquer ;
  - assistant de nouveau patch, patch de démonstration.
- **Lyres** : limites pan/tilt, débattement, inversions, swap.
- **Groupes** : G et H, familles, groupes de sélection rapide.
- **Export et import** du patch (format propre), CSV/XLSX, plan de feu en PDF.
- **Plan 2D** : sélection (clic, rectangle, Ctrl+A, flèches), panneau projecteur (couleur, dimmer, strobe, roue, gobo), alignement et répartition.

### Lot 8 : Effets et lyres en direct (M) — 1re et 2e parties livrées

**Livré le 29/11/2026** : couche 6 du moteur (intensité multipliée, couleur et position remplacées ou décalées), écran Effets (1 à 8 couches : forme, cible tous/pairs/impairs/groupe, vitesse, amplitude, décalage, sens, min/max, 2 couleurs), 8 effets d'usine écrits pour Luma + restauration, boutons E1–E8 sur la console, effets exclusifs ou superposés, vitesse globale, TAP tempo, pad XY (souris et clavier) par groupe de lyres, positions mémorisées, figures cercle, huit, balancier pan et tilt.

**2e partie livrée le 29/11/2026** : paramètres grouper et départ, formes pendule et carré, symétrie SYM, couche 7 du moteur (FLASH : mémoires actives à 100 % ; FLASH KILL + pad : seul ce groupe reste allumé), bouton multifonction (TAP, FLASH, FLASH KILL, PAGE +1), menu mémoire (renommer, couleur du pad, déplacer).

**Reste à faire** :
- disposition éditable de la surface (S23), puis colonnes FX et POS : c'est le plus gros morceau restant, à traiter comme un lot à part ;
- paramètre fondu, sélection ordonnée ;
- presets de position prédéfinis : à définir après un essai sur lyre réelle (lot 6), sinon « Face » ou « Sol » ne pointeraient nulle part de fiable ;
- GO dans le bouton multifonction (attend les cues multiples) ; effet lié et cues multiples des mémoires ;
- REC et lancement des effets depuis l'APC (à faire avec le contrôleur branché).

- **Éditeur d'effets à couches** :
  - formes : sinus, flash, triangle, montée, descente, un par un, aléatoire, fixe ;
  - paramètres : vitesse, amplitude, décalage, groupement, sens, fondu, départ, min/max ;
  - cibles : tous, pairs, impairs, groupes, sélection ordonnée ;
  - deux couleurs par couche.
- **Lancement** : boutons E1 à E8, colonne FX, effets exclusifs ou superposés.
- **Réglages globaux** : vitesse globale, **TAP tempo**, effets d'usine écrits pour Luma, avec restauration.
- **Lyres** : pad XY, presets de position, colonne POS, symétrie, formes pan/tilt (cercle, huit, infini, balancier, pendule, carré).
- **Bouton multifonction** : TAP, GO, FLASH, FLASH KILL, PAGE+1.
- **Surface** : disposition éditable (rôle de chaque colonne par page, S23), mémoires par défaut.
- **Mémoires** : renommer, couleur du pad, déplacer, effet lié, cues multiples, fondu de couleur.
- **APC** : REC mémoire et lancement des effets depuis le contrôleur.

### Lot 9 : Diagnostic DMX (S)

Indispensable pour un montage réel :
- Moniteur DMX : canaux actifs par univers, images/s, univers non émis ;
- DMX Tester : 512 canaux, test par groupe ;
- bouton global « Couper la sortie DMX » avec confirmation ;
- diagnostic réseau et USB avec rapport copiable ;
- assistant réseau (IP du PC en 2.0.0.1/8). Il demande les droits administrateur, donc il sera fait avec votre accord.

### Lot 10 : Player audio et vidéo (L) — 1re partie livrée (audio)

**Livré le 30/11/2026** : crate `luma-audio` (décodage `symphonia`, sortie `cpal` WASAPI dans son propre fil, position publiée), playlist enregistrée dans le show, ajout de fichiers audio, pauses fixes ou indéfinies, enchaînement automatique, volume par média (suit en direct) et volume général, boucle, fondus d'entrée et de sortie, chemins relatifs au show puis « Localiser le fichier », écran Playlist (transport, avance dans le morceau, Espace). Lecture réelle vérifiée sur la sortie Realtek de la machine de développement.

**Reste à faire** :
- vidéo plein écran sur le 2e écran et déformation 4 coins (vérification V2 d'abord) ;
- lumière entre deux médias (Clear / Enchaîné) ; le mode lumière par média et l'horloge maître sont livrés avec les lots 11 et 12 ;
- « lancer avec le son précédent », glisser-déposer, cartouches, départ programmé ;
- décodage en flux pour les très longs médias (aujourd'hui décodés entièrement en mémoire).

- **Lecture audio** :
  - décodage `symphonia` (MP3, WAV, FLAC, AAC, OGG) ;
  - lecture `cpal`, dont la **position audio devient l'horloge maître** du moteur.
- **Playlist** :
  - glisser-déposer, PageUp/PageDown, Espace ;
  - volume par média et master ;
  - pauses fixes ou indéfinies, boucle, fondus, « lancer avec le son précédent ».
- **Mode lumière par média** (Manuel, IA, Séquence), appliqué au changement de morceau.
- **Fichiers déplacés** : chemins relatifs au show, puis « Localiser le fichier ».
- **Vidéo** : sortie plein écran sur le 2e écran, asservie à l'horloge. Si WebView2 ne lit pas le MKV ou l'AVI, repli sur libmpv compilé en LGPL (V2). Déformation 4 coins.
- **Autres** : cartouches, départ programmé.

### Lot 11 : Timeline et REC Lumière (L) — livré

**Livré le 30/11/2026** :
- **Moteur, couche 2** : séquence du média évaluée à la position du lecteur (atomique publié par le fil audio, lu avant chaque tick, sans verrou) ; blocs couleur, bicouleur, mémoire, position, effet, noir et « enregistré » ; fondu d'entrée depuis l'état atteint, fondu de sortie, instantané / linéaire / lissé.
- **Override** : timeline, IA et manuel se départagent par ordre d'activation (LTP) ; un fader ou un pad touché l'emporte jusqu'au bloc suivant ; « Retour séquence » et CLEAR rendent la main.
- **Éditeur** (écran Timeline) : pistes par groupe, projecteur et effets ; forme d'onde, temps et sections sous les pistes ; bibliothèque ; inspecteur ; déplacer, étirer, couper, copier/coller, verrouiller, supprimer ; mode peinture ; aimant sur les temps ; zoom jusqu'à 2 px/ms ; Ctrl+Z / Ctrl+Y ; tout au clavier.
- **REC Lumière** : pads, faders et effets des pistes armées enregistrés en blocs, passes « écraser » (blocs verrouillés gardés) ou « ajouter ».
- **Fichiers** : séquences dans le show (tables `sequences`, `seq_tracks`, `seq_blocks`, schéma inchangé) ; export/import `.lumaseq` revérifié.
- **Défaut corrigé** : `save_playlist` effaçait et réécrivait les lignes, ce qui aurait supprimé les séquences en cascade à chaque enregistrement ; il met maintenant à jour en place.

**Reste à faire** :
- fondu de retour après un override (il est instantané) ;
- glisser un élément depuis la bibliothèque (aujourd'hui : choisir puis cliquer, peindre ou Entrée) ;
- piste « séquence » distincte, enregistrement des mémoires pendant un REC ;
- essai dans la fenêtre Tauri avec un vrai morceau (édition, lecture, REC) : la logique est couverte par les tests, l'interface par l'aperçu navigateur.

- Éditeur de timeline en canvas : pistes par groupe, puis par projecteur, effet et séquence.
- Forme d'onde et beats détectés sous les pistes.
- Blocs couleur, bicouleur, mémoire, position, effet et noir, avec fondus et interpolations (instantanée, linéaire, lissée).
- Déplacer, étirer, couper, copier, verrouiller ; mode peinture ; zoom à la milliseconde ; annuler / rétablir.
- **REC Lumière** : le jeu en direct est converti en blocs, avec passes multiples (écraser ou ajouter par piste).
- **Override manuel** temporaire pendant la lecture, puis retour à la séquence.
- Export et import d'une séquence.

### Lot 12 : Analyse audio, IA lumière et mode Live (M) — livré

**Livré le 30/11/2026** :
- **Analyse** (`luma-audio`, `rustfft`) : bandes, RMS, flux spectral, BPM par autocorrélation (72, 120, 174 BPM retrouvés à ±1 sur pistes de clics), grille de temps, sections par règles ; même calcul en continu pour le Live.
- **Sources** : son de l'ordinateur en loopback WASAPI (**V1 vérifiée** : signal joué puis recapturé sur la machine de développement), entrées micro/ligne, MIDI Clock (24 impulsions par temps).
- **IA lumière** (couche 3, règles déterministes) : couleurs selon la nervosité, intensités selon l'état musical, lyres au tempo, strobe auto, 6 effets DROP, plafond par groupe (`max_level`) ; réglages généraux et par média.
- **Mode Live** (écran Live) : Musical, Ambiance, Manuel, sur n'importe quelle source ; un média en mode IA prend la main le temps du morceau.
- **Génération automatique** d'une première séquence (dominante ou arc-en-ciel, pistes choisies, effets sur drops et pics), annulable.

**Reste à faire** :
- essais sur de vrais morceaux (BPM, sections) et réglage des seuils ;
- micro réel et MIDI Clock réel (loopMIDI, VirtualDJ) non essayés ;
- cache de l'analyse dans `media_analysis` (aujourd'hui en mémoire, recalculée à chaque session) ;
- onglets Live COULEURS / MOUVEMENT / DIMMER / GOBO / STROB / SPÉCIAL.


- **Analyse** : FFT par bandes, RMS, onsets, BPM de 40 à 200, sections (calme, beat, montée, drop, pic).
- **Sources** : son de l'ordinateur (capture loopback WASAPI, à vérifier en V1), micro ou ligne, **MIDI Clock** depuis un logiciel DJ.
- **IA lumière** : couleurs, intensités et transitions générées par des règles à partir de l'audio (ce n'est pas de l'apprentissage automatique). Réglages par média, effet DROP, plafond par groupe.
- **Mode Live** sur n'importe quelle source : musical, ambiance, manuel.
- **Génération automatique** d'une première séquence sur la timeline.

### Lot 13 : Plan 3D (L)

- three.js : projecteurs et faisceaux en temps réel, vues face, dessus, côté et iso.
- Positionnement 3D (X, Y, Z, rotations, faisceau, angle).
- Faisceaux volumétriques, gobos, brouillard ; qualité réglable (vérifier les performances sur la carte graphique, V6).
- Décors **créés pour Luma**, import GLB/GLTF, trusses, écrans vidéo dans le décor.

### Lot 14 : Intégrations (M)

- API HTTP locale (mémoires, effets, niveaux, noir, playlist, état), puis accès réseau local protégé par une clé.
- Télécommande tablette dans le navigateur (QR code, même grille de pads).
- OBS (WebSocket v5) et vMix.
- Entrée DMX depuis une console.
- Raccourcis clavier personnalisables, assistant de mapping pour d'autres contrôleurs MIDI (Launchpad).
- Serveur MCP pour piloter Luma depuis un assistant IA.

### Lot 15 : Distribution (M)

- Installateur Windows NSIS (bundler Tauri), signature de code, mises à jour.
- Mentions de licences dans « À propos » ; `cargo audit` dans la vérification.
- Écran « À propos », version, journal des changements.
- Multilingue (français d'abord, puis anglais).
- Version macOS : WKWebView, interfaces USB et Art-Net à revalider.

---

## Vérifications ouvertes

Elles viennent de [`replica/architecture.md`](replica/architecture.md) § 12.

| # | question | lot concerné | statut |
| --- | --- | --- | --- |
| V1 | `cpal` sait-il capturer le son de l'ordinateur (loopback WASAPI) ? Sinon, crate `wasapi` | 12 | résolu : oui (essai du 30/11/2026, sortie Realtek) |
| V2 | WebView2 lit-il MKV et AVI ? Sinon, libmpv compilé en LGPL | 10 | ouvert |
| V3 | Le break et le MAB de l'Open DMX respectent-ils les minimums DMX ? | 6 | ouvert (matériel requis) |
| V4 | Protocole et LED de l'APC mini mk2 conformes ? | 6 | ouvert (matériel requis) |
| V5 | Licence de redistribution du pilote FTDI D2XX | 15 | ouvert |
| V6 | Performances de la 3D volumétrique | 13 | ouvert |

---

## Dette technique à résorber

| sujet | pourquoi | quand |
| --- | --- | --- |
| Aiguillage Art-Net stocké par machine | il devrait suivre le show (table `output_routes`) | lot 9 |
| Disposition de la surface fixe | rôle des colonnes non éditable ; G et H restent hors surface en attendant | lot dédié à la surface (S23), colonnes FX et POS |
| Types TypeScript écrits à la main | risque d'écart avec Rust : les générer (ts-rs / specta). Les lots 11 et 12 ont ajouté une vingtaine de types (séquences, analyse, Live) : le risque grandit | avant le lot 14 (API publique), au plus tard |
| Proportion d'ambre fixe (2 R : 1 V) | à calibrer par profil si un ambre réel s'en écarte | lot 6 (essai matériel) |
| Aperçu navigateur simplifié | il ne simule ni la couche 6 (effets) ni la lecture, le REC ou le Live ; son analyse et sa génération de séquence sont factices ; la vérité reste le moteur Rust | quand l'aperçu gênera |
| Annuler/rétablir par copie du patch entier | simple et sûr ; à remplacer par des `EditOp` si les patchs dépassent quelques centaines de machines | si besoin |
| TAP daté au tick (25 ms) | moyenne sur 4 intervalles ; passer un horodatage dans la commande si l'écart s'entend | si besoin |
| Instantanés JSON à 30 Hz | à passer en binaire si le profilage le montre | lot 13 |
| Identifiants horodatés | passer en UUID v7 avant toute fusion de shows (l'import de patch actuel remplace, il ne fusionne pas) | avant la fusion de shows |
| Couleurs brutes dans quelques composants | ajouter un jeton `scrim` (règle « jetons uniquement ») ; la timeline a aussi ses teintes de sections en dur | prochain passage sur le design system |
| Fil de flux éventuellement orphelin après un rechargement brutal de l'interface | sans gravité, à nettoyer | lot 10 |
| Analyse audio en mémoire | recalculée à chaque session (quelques secondes par morceau) ; à écrire dans `media_analysis` | quand l'attente gênera |
| Override sans fondu de retour | la timeline reprend la main d'un coup au bloc suivant | si besoin en spectacle |
| Disposition de la fenêtre principale proche de la référence | à différencier avant toute diffusion publique (replica-brand) | avant lot 15 |

---

## Hors périmètre (choix assumés)

Ces éléments ne seront pas reproduits :
- la bibliothèque propriétaire de la régie de référence ;
- ses comptes, licences et abonnements, sa synchronisation cloud ;
- ses applications pour téléphone et tablette, son boîtier matériel ;
- sa communauté de profils ;
- ses décors, gobos, logos, textes et manuel.

La liste complète, avec les raisons, est dans [`replica/recon.md`](replica/recon.md) § 11 et dans les lignes `skip` de `features.csv`.
