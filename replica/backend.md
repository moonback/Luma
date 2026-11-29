# Backend et matériel : Luma

Date : 2026-11-29.
- Le skill replica-backend est prévu pour une application web (comptes, base distante, paiements, e-mails). Luma est une régie **locale et hors ligne**.
- Ce document adapte donc la liste de contrôle :
  - le « backend » est le moteur Rust ;
  - les « intégrations » sont les sorties DMX, puis le MIDI.

## Ce qui ne s'applique pas (et pourquoi)

| point du skill | décision |
| --- | --- |
| Comptes, sessions, OAuth | aucun compte : logiciel local, mono-utilisateur (recon § 11, hors périmètre) |
| Base distante, RLS, second utilisateur | un fichier SQLite par show, permissions du système de fichiers (architecture § 6) |
| Paiements, Stripe, webhooks | hors périmètre (licence de l'éditeur d'origine non reproduite) |
| E-mails, tâches planifiées serveur | aucun ; les tâches locales sont listées dans architecture § 7.2 |
| `.env.example` | aucune clé ni secret nécessaire à ce stade ; la clé de l'API réseau (lot 6) sera générée localement |

## Sorties DMX (faites ce jour)

| sortie | implémentation | preuve automatique | essai sur matériel |
| --- | --- | --- | --- |
| Simulation | `luma-dmx` | oui (tests + interface) | sans objet |
| Art-Net 4 | `luma-dmx/src/artnet.rs` : ArtDMX unicast, séquence 1–255, port-address 15 bits, ArtPoll/ArtPollReply, 4 lignes, miroir, node par ligne | paquets vérifiés octet par octet ; **envoi et réception UDP réels en boucle locale** ; statut honnête testé | **non** : aucun node visible (Ethernet en 169.254.x.x) |
| ENTTEC DMX USB Pro | `usb.rs` : label 6 (DMX) ; présence prouvée par la réponse label 3 | trames vérifiées sur port simulé ; « connecté » seulement si réponse | **non** : aucune interface FTDI branchée |
| Open DMX (FTDI) | `usb.rs` : 250 kbaud 8N2, break ≥ 92 µs, MAB ≥ 12 µs, start code + 512 | ordre break → MAB → données vérifié sur port simulé ; statut jamais « connecté » | **non** ; timing réel à mesurer (V3) |

**Garde-fous** :
- Au lancement, Luma démarre toujours en **Simulation**. Aucun socket ni port COM n'est ouvert sans clic sur « Connecter » ou « Rechercher les nodes ».
- **Les ports série qui ne sont pas des puces FTDI sont refusés.** Sur cette machine, COM3 est le port série Intel AMT, souvent pris à tort pour une interface DMX ; Luma refuse d'y écrire. C'est testé dans `usb_refuses_unknown_or_non_dmx_ports_and_keeps_output`.
- Une configuration invalide est refusée **avant** l'ouverture d'un socket, et la sortie en cours reste active.
- Le changement de sortie se fait à chaud : le moteur ne s'arrête pas, et l'ancienne sortie (port ou socket) est libérée.
- Les tests réseau sont confinés à 127.0.0.1 : aucune diffusion sur vos réseaux pendant `cargo test`.
- Le socket Art-Net utilise `SO_REUSEADDR` pour cohabiter avec un autre logiciel en écoute. **Il ne faut pas qu'un autre logiciel émette vers le même node.**

**Réglages** :
- Ils sont enregistrés dans `%APPDATA%\Luma\settings.json`, écrit de façon atomique : dernière configuration Art-Net et dernier port USB.
- Raccourci : l'aiguillage est mémorisé par machine, pas encore dans la table `output_routes` du show.

## MIDI (fait ce jour)

| élément | implémentation | preuve automatique | essai sur matériel |
| --- | --- | --- | --- |
| Liste des ports | `luma-midi` (midir) | testée sur cette machine : **aucune entrée MIDI**, une seule sortie (synthé logiciel Windows) | — |
| Profil APC mini mk2 (entrées) | `luma-midi/src/apc.rs` : pads → couleur du groupe, faders 1–8 → niveaux, fader 9 → master, boutons du bas → mute, boutons de droite 1/2 → pages, 7 → remise à zéro, 8 → noir | tous les messages possibles testés, chaque commande produite est acceptée par le moteur | **non** : aucun APC branché |
| LED RGB | SysEx RGB par pad, seuls les changements partent (~25 Hz), LED éteintes à la déconnexion | octets vérifiés ; diff testé | **non** ; format à confirmer (V4) |
| Statut | « Connecté » seulement si l'appareil répond à la requête d'identité MIDI (fabricant Akai) ; sinon « non confirmé » ; erreur d'envoi = « perdu » | testé (détection de la réponse) | **non** |
| Détection au démarrage | ouverture automatique si un port « APC mini mk2 » existe (le port secondaire MIDIIN2/MIDIOUT2 est écarté) | testé sur noms simulés ; au lancement réel : « aucun APC mini mk2 détecté » | — |

Les messages MIDI vont directement au moteur, dans la même file que la souris : ils ne passent pas par l'interface.

**Source du profil** : la description publique du protocole de l'APC mini mk2 (notes, CC, SysEx). Je n'ai pas téléchargé le document PDF d'Akai, faute d'accord pour le faire. Il faut confirmer avec le document et le contrôleur.

## À faire dans cette phase

- [x] **MIDI** (2026-11-29) : voir la section MIDI ci-dessous. MIDI Clock reporté au lot IA/Live.
- [ ] Moniteur DMX (S07) et DMX Tester (S06) : indispensables pour vérifier une installation réelle.
- [ ] Bouton global « Couper la sortie DMX » avec confirmation.
- [ ] Reconnexion automatique de la dernière sortie au démarrage (option, désactivée par défaut).
- [ ] Assistant de configuration réseau (IP du PC en 2.0.0.1/8) : il demande les droits administrateur, donc il sera fait avec votre accord.

## Essais sur matériel (vous seul pouvez les faire)

1. **Art-Net** :
   - brancher le node en Ethernet et régler l'ordinateur dans la même plage (souvent 2.x.x.x) ;
   - dans Luma, ouvrir Sortie, puis Art-Net, puis Rechercher. Le node doit apparaître ;
   - cliquer sur Connecter : le statut doit passer à « Connecté ». Monter un fader : le projecteur doit réagir.
2. **USB Pro** : brancher l'interface, puis Sortie, puis USB-DMX, puis Actualiser. Le port doit être signalé « puce FTDI » et le statut « Connecté » après connexion.
3. **Open DMX** : même chemin. Le statut restera « non confirmé », c'est normal. Seul le projecteur fait foi.
4. **APC mini mk2** :
   - brancher le contrôleur, puis lancer Luma : il s'ouvre tout seul. On peut aussi passer par Sortie › Contrôleur MIDI › Actualiser › Connecter ;
   - le statut doit passer à « Connecté » ;
   - vérifier les pads (couleur du groupe sur scène et LED), les faders, les mutes, les pages et le Noir ;
   - me signaler tout bouton qui ne fait pas ce qui est écrit dans le tableau de correspondance.
5. **Fermer MyStrow** (ou tout autre logiciel lumière) avant chaque essai.

## Liste de contrôle sécurité (adaptée)

- [x] aucun secret dans le code ni dans le bundle (recherche faite ; il n'y en a pas)
- [x] entrées validées côté Rust à chaque frontière : commandes moteur (`Command::check`), patch (`Patch::validate`), Art-Net (`ArtNetConfig::validate`), ports (liste réelle et FTDI)
- [x] aucun trafic réseau ni accès matériel sans action explicite
- [x] erreurs matérielles visibles : statut, message, notification persistante ; jamais silencieuses
- [x] `pnpm audit --prod` : aucune vulnérabilité connue
- [ ] `cargo audit` : outil non installé (à faire avec votre accord : `cargo install cargo-audit`)
- [ ] mentions de licences dans « À propos » (MPL-2.0 serialport/symphonia, CC0/Apache des fixtures) : lot suivant
