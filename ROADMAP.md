# Feuille de route de Luma

Mise à jour : 29 novembre 2026. Source de vérité ligne par ligne : [`replica/features.csv`](replica/features.csv).

## Où en est-on

| | faites | partielles | à faire |
| --- | --- | --- | --- |
| Fonctionnalités **indispensables** (79) | 11 | 23 | 45 |
| Toutes fonctionnalités (174 hors périmètre exclu) | 13 | 29 | 132 |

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

---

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

Tout écart découvert pendant ces essais doit être corrigé avant le lot suivant.

### Lot 7 : Bibliothèque de projecteurs et patch complet (L)

C'est la condition pour piloter de vrais parcs (lyres, barres LED, stroboscopes).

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

### Lot 8 : Effets et lyres en direct (M)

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

### Lot 10 : Player audio et vidéo (L)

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

### Lot 11 : Timeline et REC Lumière (L)

- Éditeur de timeline en canvas : pistes par groupe, puis par projecteur, effet et séquence.
- Forme d'onde et beats détectés sous les pistes.
- Blocs couleur, bicouleur, mémoire, position, effet et noir, avec fondus et interpolations (instantanée, linéaire, lissée).
- Déplacer, étirer, couper, copier, verrouiller ; mode peinture ; zoom à la milliseconde ; annuler / rétablir.
- **REC Lumière** : le jeu en direct est converti en blocs, avec passes multiples (écraser ou ajouter par piste).
- **Override manuel** temporaire pendant la lecture, puis retour à la séquence.
- Export et import d'une séquence.

### Lot 12 : Analyse audio, IA lumière et mode Live (M)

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
| V1 | `cpal` sait-il capturer le son de l'ordinateur (loopback WASAPI) ? Sinon, crate `wasapi` | 12 | ouvert |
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
| Disposition de la surface fixe | rôle des colonnes non éditable | lot 8 |
| Types TypeScript écrits à la main | risque d'écart avec Rust : les générer (ts-rs / specta) | lot 7 |
| Instantanés JSON à 30 Hz | à passer en binaire si le profilage le montre | lot 13 |
| Identifiants horodatés | passer en UUID v7 avant tout import ou fusion de shows | lot 7 |
| Couleurs brutes dans quelques composants | ajouter un jeton `scrim` (règle « jetons uniquement ») | lot 8 |
| Fil de flux éventuellement orphelin après un rechargement brutal de l'interface | sans gravité, à nettoyer | lot 10 |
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
