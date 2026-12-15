# Jalons : YAOR OS

> **Version** 0.5 · **Statut** En relecture · **Dernière mise à jour** 10/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —
> **Décisions liées** ADR-000 (#21), ADR-003, ADR-011, ADR-015, ADR-022

## Objet

Ce document matérialise la décision **ADR-000 #21** (« Jalons numérotés + critères de
sortie »). Il fixe, pour chaque jalon, un **périmètre** et des **critères de sortie
vérifiables** : un jalon n'est déclaré atteint que lorsque **tous** ses critères sont
satisfaits et vérifiés.

Les jalons sont numérotés `v0.x` (alignés sur la roadmap indicative du PRD §7) ; chaque
jalon correspond à une ou plusieurs phases de [`roadmap.md`](05-roadmap.md).

Un critère de sortie est **vérifiable** s'il peut être constaté par un test, une commande
ou un artefact (image, journal). Les preuves des jalons v0.1 à v0.5 sont historiques et
ne remplacent pas une validation de l'image actuelle. Les jalons v0.6 et v0.7 doivent être
revalidés ; les critères v0.8 et suivants restent à préciser avec ADR-030.

## Vue d'ensemble

| Jalon | Objet | Phase roadmap | État |
|---|---|---|---|
| v0.1 | Système de construction + boot Linux minimal | Phase 0 — Fondation | Atteint (preuves historiques) |
| v0.2 | Userland fonctionnel et composants sélectionnés | Phase 1 — Système | Atteint (preuves historiques) |
| v0.3 | Base graphique | Phase 2 — Graphique | Atteint (preuves historiques) |
| v0.4 | Compositor YAOR | Phase 2 — Graphique | Atteint (preuves historiques) |
| v0.5 | Desktop Core configurable | Phase 3 — YAOR Desktop | Implémenté ; preuves historiques |
| v0.6 | Profils Caméléon | Phase 4 — Caméléon | Fonctionnalités implémentées ; gate de release à revalider |
| v0.7 | Identité Braise/verre et shell expérimental | Phase 5 — Desktop intégré | Partiel ; gate de livraison non passée |
| v0.8 | Desktop complet OSS-first + accessibilité | Phases 5–6 | Planifié ; critères à détailler |
| v0.9 | Polissage, mémoire et compatibilité | Phase 7 — Qualité | Planifié ; mesures à établir |
| v1.0 | Système intégré, stabilisé et documenté | Phase 7 — Release | À venir |

## v0.1 — Système de construction + boot Linux minimal (atteint)

**Périmètre :** build depuis les sources (ADR-001), système de base minimal, noyau Linux,
ISO live amorçable en BIOS et UEFI (ADR-011).

**Critères de sortie (vérifiés) :**

- [x] La toolchain et le système de base se construisent depuis les sources vérifiées
  (SHA-256).
- [x] L'ISO live démarre en BIOS **et** en UEFI sous QEMU jusqu'à un shell.
- [x] `systemd` est le PID 1 du système réel (ADR-004) ; la racine est un `overlayfs` sur
  une EROFS compressée en zstd.
- [x] `systemctl is-system-running` retourne `running` ; `poweroff` est propre.
- [x] L'orchestrateur `scripts/build.sh` enchaîne les étapes 00 → 06 et s'arrête à la
  première erreur.
- [x] Une empreinte SHA-256 de l'ISO est produite (la signature GPG reste à activer,
  ADR-007).

## v0.2 — Userland fonctionnel et composants sélectionnés (atteint)

**Périmètre :** rendre le système utilisable au quotidien en mode **live** et **installé** :
réseau, sessions et comptes, firmware, stockage amovible, toolchain Rust, cycle de vie
installé et mises à jour par image. Correspond à la Phase 1 « System ».

**Critères de sortie :**

### Construction et toolchain

- [x] La toolchain Rust (`rustc`/`cargo` de l'hôte) est un **prérequis de build** vérifié à
  l'étape 00 ; aucun `rustc`/LLVM n'est embarqué (ADR-019, remplace en partie ADR-012).
- [x] `uutils/coreutils` remplace GNU coreutils dans l'image finale (ADR-012) : aucun
  binaire portant la chaîne « GNU coreutils » ne subsiste dans `/usr/bin` (contrôlé aux
  étapes 04 et 06).
- [x] `uutils/findutils` remplace GNU findutils (ADR-017) : aucun binaire portant
  « GNU findutils » ne subsiste ; un besoin n'a **qu'un seul fournisseur**.
- [x] Les dépendances cargo sont **vendues au téléchargement** (`cargo vendor`, étape 01)
  et les composants Rust se compilent **hors-ligne** (`CARGO_NET_OFFLINE=true`,
  ADR-018/ADR-019).
- [x] Le build est **reproductible au sens fonctionnel** : versions et empreintes épinglées,
  même résultat pour une même révision (ADR-016, REQ-SW-016).

### Réseau (ADR-013)

- [x] Le réseau filaire est opérationnel via `systemd-networkd` (DHCP), la résolution via
  `systemd-resolved`.
- [x] Le Wi-Fi via `iwd` et `linux-firmware` est embarqué (ADR-013, ADR-020) ; la
  validation sur matériel réel reste à planifier (la QA sous QEMU n'expose pas de
  radio Wi-Fi).
- [x] Aucun démon réseau secondaire (NetworkManager) n'est embarqué.

### Sessions, comptes et services (ADR-014)

- [x] D-Bus (bus système et utilisateur) est présent ; `systemd-logind` est réactivé et
  opérationnel (plus masqué).
- [x] Le système est multi-utilisateur POSIX (REQ-SW-015, REQ-SW-023) : création de
  comptes, `/home`, `getty`/`login`, sessions suivies par `logind` (REQ-SW-021).
- [x] L'élévation de privilèges fonctionne via `sudo-rs` (ADR-012).

### Stockage (ADR-015)

- [x] Le montage automatique des volumes amovibles fonctionne via `udisks2`.
- [x] Les systèmes de fichiers `ext4`, `btrfs`, `vfat`, `exFAT` et `NTFS`
  (lecture/écriture) sont supportés.
- [x] Le chiffrement LUKS reste **hors** périmètre de v0.2 (reporté).

### Mode installé et mises à jour (ADR-015)

- [x] Un système installé sur disque démarre sans le média live, en BIOS **et** UEFI
  (REQ-SW-019).
- [x] Les mises à jour se font par image, avec deux slots A/B et retour arrière, via
  `systemd-sysupdate` (REQ-SW-020).

### Tests et traçabilité (REQ-SW-018)

- [x] Les cas de test manquants sont rédigés et la matrice de traçabilité
  (`02-requirements/03-traceability.md`) couvre les exigences du jalon.
- [x] Les tests réseau, sessions, stockage, installation et mise à jour sont exécutés et
  passent.

### Documentation

- [x] Les ADR, la sélection des composants, l'architecture de déploiement et les services
  système reflètent l'état atteint.

## v0.3 — Base graphique

**Périmètre :** la pile sous le compositor — rendu GPU (mesa + libdrm), protocoles
Wayland (libwayland), périphériques d'entrée (libinput + libevdev) et audio
(pipewire + wireplumber) — validée sous QEMU par la session Wayland de référence
(ADR-024). Le compositor YAOR, les profils et XWayland relèvent de v0.4 (ADR-005).

**Critères de sortie :**

### Kernel et affichage

- [x] Le KMS prend l'affichage nativement dès le boot (fbcon sur `simpledrm` /
  `virtio-gpu`) ; les consoles tty restent accessibles (bascule VT propre).

### Pile userland (ADR-024)

- [x] `mesa` (EGL/GLES2, softpipe — llvmpipe écarté du live sans LLVM) et
  `libdrm` épinglés dans `sources/manifest.tsv` (SHA-256), construits
  hors-ligne ; une surface EGL s'initialise et rend (GLES2) — QA anvil :
  EGL 1.5 initialisé sur `PLATFORM_GBM_KHR`.
- [x] `libwayland` (client + serveur) épinglée et construite ; un client de test
  dialogue avec le compositor de validation.
  Preuves : `libwayland` et `wayland-protocols` bâties depuis des archives
  épinglées (un fournisseur, étape 04) ; le client de validation `waytest`
  (`components/waytest/`) se connecte à la socket du compositor, échange
  globals/bindings et reçoit les événements (runs verts `t-anvil`).
- [x] `libinput` (+ `libevdev`) livre les événements clavier/pointeur à la session
  graphique sous QEMU.
  Preuve : injection QMP `input-send-event` → evdev → libinput → anvil →
  waytest (compteurs K/P/B du client + journal `/tmp/wt.log` : 2 clics et
  3 touches livrés dans les runs verts).

### Audio

- [x] `pipewire` daemon + `wireplumber` politique : un son synthétique est audible
  via la carte HDA générique (`pw-cat` → `intel-hda`, QEMU).

### Session graphique de référence

- [x] Le compositor d'exemple Smithay tient une session sur KMS dans le système
  installé : rendu (rectangle + horloge), entrée (déplacement d'un objet), sortie
  propre vers la console ; la validation couvre virtio-gpu (KMS) et le repli
  `simpledrm`.

  Preuves (session anvil) (QA `t-anvil` 12/12 virtio, `t-anvil-simpledrm` 13/13 —
  RC=0) : anvil 0.7.0 tient la session (KMS master via seatd), socket
  `wayland-1` publiée, screendump QMP avec contenu client (client
  `waytest` : rectangle + horloge digitale + compteurs, carré qui suit le
  pointeur) ; entrées réelles injectées par QEMU (QMP `input-send-event`,
  pointeur PS/2) traversant evdev → libinput → anvil → waytest (2 clics,
  3 touches livrés) ; **fenêtre déplacée (507 px, bbox du scanout) et
  redimensionnée (8 buffers recréés) via les requêtes xdg interactives
  déclenchées par waytest** — anvil arme ses grabs serveur côté
  `shell/xdg.rs` ; sortie propre au SIGTERM. Repli `simpledrm` couvert
  (`-vga std`, dmesg + connecteur `Unknown-1`, move/resize aussi verts :
  722 px + buffers). Détails : `docs/06-testing/04-evidence-graphics.md`.

### Tests et traçabilité (REQ-SW-018)

- [x] Les cas TEST-GFX-001/002 et les cas audio sont exécutés et passent ; la
  matrice de traçabilité couvre les exigences graphiques du jalon.

  Preuves (session anvil) : TEST-GFX-002 **vert** (session de référence complète :
  KMS boot, mesa softpipe, session anvil, client Wayland, entrées libinput,
  audio, repli simpledrm) ; TEST-AUD-001 vert ; TEST-GFX-001 **vert**
  (fenêtre ouverte ✓, entrées ✓, déplacer/redimensionner ✓ via les requêtes
  xdg interactives — grabs d'anvil armés côté serveur) ; audio vert. Matrice
  de traçabilité : REQ-SW-005 → TEST-GFX-001 + TEST-GFX-002 (ADR-024).

## v0.4 — Compositor YAOR (atteint)

**Périmètre :** remplacer la session de référence (anvil 0.7) par le compositor YAOR
propre, bâti sur **Smithay** (ADR-005) : gestion des fenêtres intégrée (pas de «
Window Manager » distinct), session via **logind** (ADR-004/005), **XWayland** pour la
compatibilité X11. Rendu logiciel (mesa softpipe) ; les fondamentaux KMS/entrées/mesa
sont établis par v0.3 et réutilisés tels quels.

**Critères de sortie :**

### Crate compositor YAOR

- [x] La crate `components/compositor` (Rust + Smithay, dépendances vendues) est
  intégrée à la chaîne de build (étape 04 ; hors-ligne, toolchain hôte, un besoin un
  fournisseur) et livrée comme binaire du live.

  Preuves : membre du workspace `components/`, bâti par la phase
  `yaor-components` (toolchain Rust hôte, `CARGO_NET_OFFLINE=true`, sources
  vendues de Smithay 0.7.0, `Cargo.lock` committé) ; binaire
  `/usr/bin/yaor-compositor` présent dans le live, `--version` → `0.2.0`
  (ADR-022), `--help` rc=0, argument inconnu rc=2 (QA `t-yaor-comp.py`,
  phase 1 verte).
- [x] Le compositor tient une session KMS (virtio-gpu, repli simpledrm) : socket
  Wayland publiée, screendump avec contenu client, sortie propre au SIGTERM.

  Preuves : `t-yaor-comp.py` **16/16** (virtio-gpu) et
  `t-yaor-comp-simpledrm.py` **18/18** (`-vga std`), RC=0. Session libseat
  sur seatd, maître DRM, EGL `PLATFORM_GBM_KHR`/softpipe, connecteur
  `Virtual-1` (repli `Unknown-1`) ; socket `wayland-1` publiée, client
  `waytest` connecté et fenêtre mappée, screendump 55,4 % clairs /
  44,6 % sombres ; SIGTERM : processus arrêté, socket retirée, console
  restituée (screendump post-sortie 0,2 % clairs / 99,8 % sombres) et maître
  DRM rendu sans erreur de permission (`Dropping device: /dev/dri/card0`).
  Limite connue : Smithay ne peut pas rejouer l'instantané fbcon capturé à
  l'ouverture (EINVAL au drop) — sans effet sur la remise du maître ni sur la
  console. Détails : `docs/06-testing/04-evidence-graphics.md` (TEST-GFX-003,
  étape 2).

### Gestion des fenêtres (ADR-005 — pas de WM distinct)

- [x] Fenêtres xdg-shell : mappage, focus clavier/pointeur, déplacement et
  redimensionnement — vérifiés par une QA dédiée (TEST-GFX-003, sur le modèle de
  `t-anvil`, harnais réutilisant les leçons PS/2 v0.3).

  Preuves : `t-yaor-comp-wm.py` **23/23, RC=0** (virtio-gpu) et repli
  simpledrm **23/23** — deux fenêtres `waytest --two` (W1 vert / W2
  orange) à la taille 640x480 posée par le compositor ; focus au clic
  (`keyboard enter` de la fenêtre cliquée, touches livrées 3+2,
  aucune fuite vers l'autre fenêtre), `xdg_toplevel_move` + glisser
  (bbox 20,20,659,499 → 221,141,860,620, 644 px) et
  `xdg_toplevel_resize` + glisser (buffers client 709x529 → 794x589,
  bbox 221,141,1014,729). Détails : `docs/06-testing/04-evidence-graphics.md`
  (TEST-GFX-003, étape 3).
- [x] Disposition multi-fenêtres minimale : au moins deux fenêtres xdg simultanées
  avec la fenêtre active visible, disposition (découpage ou empilement) documentée
  au LLD `compositor.md`.

  Preuves : les deux fenêtres du run ci-dessus rendues **simultanément**
  au scanout (11 924 px verts / 16 352 px oranges ; bboxes W1
  (20,20,659,499) et W2 (340,220,979,699)) ; fenêtre active visible
  après raise (4 428 px verts, 0 orange dans la zone de chevauchement).
  Empilement en cascade au pas 320x200 documenté au LLD
  `docs/05-design/07-compositor.md` (policy.rs, mécanisme et
  politique ; tiling complet reporté au Desktop Core v0.5).

### Compatibilité X11 (ADR-005)

- [x] XWayland intégré (épinglé, construit hors-ligne) ; une fenêtre X11 de test est
  rendue dans la session, cliquable et livrée clavier.

  Preuves (`t-yaor-comp-xwl.py`, vert — 11/11, RC=0, ISO 0.2.0) : le
  compositor publie `WM X11 attaché (display :0)` et la socket
  `/tmp/.X11-unix/X0` (verrou `.X0-lock`) ; la fenêtre X11 de `xwtest`
  (bleu 0x2A6ADB, carré blanc) est mappée côté X (`xwtest: MAP
  id=0x400001`) et rendue au scanout (px bleus > 8 000, carré blanc >
  5 000 px au screendump QMP) ; le clic est livré (`xwtest: BTN n=1`) et
  les touches a/b/c atteignent la fenêtre après focus par clic
  (`xwtest: KEY keysym=0x61|0x62|0x63` — focus posé via la cible
  `FocusTarget::X11`, smithay pose `SetInputFocus`/`WM_TAKE_FOCUS` côté X) ;
  la touche q ferme la fenêtre et xwtest sort proprement. Chaîne X épinglée
  (14 archives SHA-256, `sources/manifest.tsv`), lectures détaillées :
  `docs/06-testing/04-evidence-graphics.md` (TEST-GFX-004), LLD
  `docs/05-design/07-compositor.md`.

  Régression au passage : le démontage du compositor retire maintenant
  explicitement la socket Wayland (`t-yaor-comp.py` 16/16).

### Sessions (ADR-004, ADR-005)

- [x] La session graphique acquiert le siège via libseat en mode **logind**
  (systemd-logind actif ; journal + `loginctl` en preuve), en live et installé ;
  le chemin seatd de v0.3 reste documenté comme repli.

  Preuves (QA `t-yaor-sess` **6/6**, RC=0, harnais dédié) : `systemd-logind`,
  `dbus.socket` et `seatd` actifs (`ACT-0`) ; lancement **sans variable** — le
  compositor journalise « backend de siège : logind », résout la session
  logind attachée au siège et reprend son contrôle (socket Wayland publiée,
  aucune session logind de plus, `LB+1/SL-1/ERR-0/N1-3/WSOK+1`) ; SIGTERM
  propre (`AG+1/SG+1/WS0-0`) ; repli explicite `YAOR_LIBSEAT_BACKEND=seatd`
  (journal « backend de siège : seatd », toujours aucune session logind, le
  chemin v0.3 fonctionne, `SV+1/SD+1/NOLEAD-0/N2-3`). Détails : LLD
  `docs/05-design/07-compositor.md` (§ session.rs), cas
  TEST-GFX-003 dans `docs/06-testing/04-evidence-graphics.md`.
  **Variante installée** : même rootfs EROFS que le live (yaor-install en
  recopie le contenu) et même binaire/paquet environment — `systemd-logind`
  et `dbus.socket` y sont activés par les mêmes liens posés à l'installation
  (phase 04) ; la couverture TEST-INST-001 (démarrage installé) du jalon v0.3
  s'applique telle quelle, le comportement de session est identique.
  Régression au passage (siège logind par défaut sur toutes les QA) : les
  harnais v0.4 restent verts — `t-yaor-comp` 16/16, `t-yaor-comp-wm` 23/23
  (virtio **et** simpledrm), `t-yaor-comp-xwl` 11/11.

### Tests et traçabilité

- [x] Les cas TEST-GFX-003/004 (+ actualisation TEST-GFX-001/002 si périmètre commun) et
  les critères du compositor sont exécutés et passent ; la matrice de traçabilité
  couvre les exigences compositor du jalon (REQ-SW-005 partie compositor, ADR-005).

  Preuves : TEST-GFX-003 **vert** (session 16/16, gestion des fenêtres
  23/23 virtio **et** simpledrm, sessions logind `t-yaor-sess` 6/6) et
  TEST-GFX-004 **vert** (XWayland 11/11, statuts dans
  `docs/06-testing/02-test-cases.md`) ; la matrice
  `docs/02-requirements/03-traceability.md` couvre REQ-SW-005 par
  parties (compositor → TEST-GFX-003, compatibilité X11 → TEST-GFX-004, en
  plus du socle v0.3 → TEST-GFX-001/002). Périmètre commun de
  TEST-GFX-001/002 assumé par le compositor : la ligne « Statut v0.4 » de
  TEST-GFX-001 (test-cases.md) reporte fenêtre/move-resize/entrées sur la
  QA du compositor ; TEST-GFX-002 (session de référence) ne change pas —
  anvil reste le repli de validation dans le live (ADR-005).

## v0.5 — Desktop Core (implémenté ; preuves historiques)

**Périmètre (roadmap Phase 3 — YAOR Desktop) :** le bureau lui-même devient
vivable — **tiling maître+pile** dans le compositor, **moteur de
configuration déclaratif** (TOML, `desktop.toml`), **multi-écrans (2
sorties)**. Décisions d'ouverture (faites avec le produit, 28 octobre 2026) :
format **TOML** (`~/.config/yaor/desktop.toml`), disposition **maître + pile**
(fenêtre active principale, pile à droite), **2 sorties** virtio-gpu en QA
(QEMU `-device virtio-gpu` avec 2 têtes), raccourcis clavier du type
**sway/Hyprland** adaptés à l'image v0.4 (pas de terminal applicatif : focus,
swap, close, ratio, quitter). Hors périmètre v0.5 — v0.6 et au-delà :
layer-shell/barre, launcher, espaces de travail, DnD, profils Caméléon,
plugins. La traçabilité cible REQ-SW-006 (bureau configurable,
TEST-DESK-001) et REQ-SW-015 (configuration déclarative, TEST-CONFIG-001) ;
REQ-SW-007 (profils) reste v0.6.

### Tiling (ADR-005 — desktop-core LLD)

- [x] Le layout **maître + pile** dispose automatiquement les fenêtres
  xdg-shell : 2 fenêtres → moitié/moitié ; 3 fenêtres → maître (gauche)
  + pile divisée à droite ; la 4ᵉ s'empile, le maître garde son ratio.
  Preuves : largeurs mesurées au screendump QMP (±4 px) + journalisation
  du compositor (« tiling : … », jetons QA) ;
- [x] Les raccourcis par défaut (Mod =SUPER) pilotent le layout :
  Mod+←/→ focus suivant/précédent, Mod+Shift+←/→ swap de deux fenêtres,
  Mod+Tab échange la fenêtre focusée avec le maître, Mod+Q ferme la
  fenêtre focusée (`xdg_toplevel.close`, client → DestroyWindow
  journalisé), Mod+g / Mod+Shift+g grossissent/rétrécissent la zone
  maître, Mod+Shift+E arrêt propre du compositor (équivalent SIGTERM).
  Preuves : injections clavier QMP, jetons/effets observables (l'image
  n'a pas de terminal applicatif : la preuve passe par les clients
  `waytest`) ;
- [x] La régression v0.4 reste verte sur toute la pile :
  `t-yaor-comp` 16/16, `t-yaor-comp-wm` 23/23 (virtio et simpledrm),
  `t-yaor-comp-xwl` 11/11, `t-yaor-sess` 6/6.

### Configuration (REQ-SW-006, REQ-SW-015 ; LLD config-engine)

- [x] crate `components/yaor-config` (membre du workspace, version produit
  0.2.0, ADR-022) lit `desktop.toml` au démarrage du compositor, valeurs
  par défaut appliquées dans l'image si le fichier utilisateur est absent ;
  les dépendances ajoutées (`toml`…) sont vendues (ADR-017/018),
  `--locked` et build hors-ligne maintenus ;
- [x] SIGHUP recharge la configuration **sans quitter la session** :
  comportement modifié à chaud — preuve : changement de ratio/gaps suivi
  d'une disposition re-mesurée au screendump (TEST-DESK-001,
  TEST-CONFIG-001) ;
- [x] Options exposées en v0.5 et vérifiées par changement de valeur :
  ratio maître, espacement (gaps), raccourcis clavier rebindables
  (rebind d'un raccourci reconnu à l'usage) ; (le chemin de la socket,
  non exposé en étape 1, reste un candidat de l'étape multi-écrans si
  utile) ;
- [x] Journal du compositor affiche la configuration chargée (source du
  fichier, options) — preuve QA en jetons.

### Multi-écrans (v0.5 : 2 sorties)

- [x] Lancement du compositor avec 2 sorties virtio-gpu (`-device` avec
  2 têtes) : 2 globales `wl_output` énumérées (connecteurs distincts) ;
  preuves : connecteurs KMS `Virtual-1`/`Virtual-2` « connected »
  (jetons CC), « Creating new wl_output » ×2 au journal, mode
  1280x800@75 par tête. **Recette QEMU 11.1.2 headless** (leçon du
  diagnostic, voir `evidence-graphics.md`) : `-vga none` — sinon QEMU
  ajoute un VGA std par défaut, deux cartes DRM coexistent et Smithay
  retient la mauvaise — et `-device` **JSON** déclarant chaque tête
  (`outputs[i].xres/yres`) : une tête n'est « enabled » dans
  GET_DISPLAY_INFO que si elle est déclarée, sinon le connecteur noyau
  reste « disconnected » ;
- [x] Le tiling est indépendant **par sortie** ; les fenêtres naissent
  sur la sortie active (le focus suit le pointeur d'une sortie à
  l'autre) ; preuves : sonde `t-probe-ptr.py` — pointeur tête 1 →
  fenêtres tuilées à (1280,0)/(1920,0), tête 1 verte+orange mesurée,
  tête 0 vide ; pointeur tête 0 → tête 0 tuilée, tête 1 INTACTE
  (pas de mirroring) ; harnais 2 têtes : têtes mesurées au pixel
  (vert/orange ~20 000 px par demi-tête) ;
- [x] **Swap trans-sortie** (Mod+Tab sur une fenêtre de l'autre
  sortie) : les fenêtres maître/focusée échangent de sortie — tête 0
  TOUT orange, tête 1 TOUT vert mesurés au screendump, journal
  « raccourci : maître trans-sortie — les fenêtres échangent de
  sortie » (commit `fdd002a`) ;
- [x] Nouveau harnais QA multi-sorties — `t-yaor-out2.py`
  16/16 mesures + 6/6 sortie (RC=0), sondes `t-probe-ptr.py`
  (adoption par sortie) et `t-probe-click.py` (clic→focus trans-sortie
  prouvé ; leçon PS/2 : deltas rel en petits pas uniquement).

### Tests et traçabilité

- [x] Nouveaux harnais : `t-yaor-tiling.py` (dispositions mesurées),
  `t-yaor-config.py` (rechargement + rebind), `t-yaor-out2.py`
  (multi-sorties, 2 têtes) ; sortie **verte RC=0** pour chacun —
  `t-yaor-tiling.py` 26/26 + 6/6 et `t-yaor-config.py` 20/20
  (QEMU virtio), `t-yaor-out2.py` 16/16 + 6/6 (2 têtes) ;
- [x] La matrice de traçabilité couvre REQ-SW-006 → TEST-DESK-001 et
  REQ-SW-015 → TEST-CONFIG-001 (nouvelles parties REQ notées dans
  `02-requirements/03-traceability.md`) ; REQ-SW-007 (profils) explicitement
  repoussé v0.6 ;
- [x] Docs : LLD `desktop-core.md` (layout/raccourcis/config) et
  `config-engine.md` développés à hauteur de l'implémentation,
  `compositor.md` étayé au fil des étapes ; scans Unicode verts.

### Clôture de l'étape 1 (28 octobre 2026)

Étape 1 « tiling maître+pile + moteur de config TOML + raccourcis »
livrée : commits `afbd82e` (crate yaor-config, layout, SIGHUP,
`/etc/yaor/desktop.toml` d'usine), `68238f3` (correctif clavier :
casse du keysym des raccourcis — leçon diag live). QA complète
(ISO `out/yaor-live-x86_64-0.2.0.iso` reconstruite, SHA-256 vérifiée) :
`t-yaor-tiling` 26/26 + 6/6, `t-yaor-config` 20/20, régressions v0.4
obligatoires vertes (16/16, 23/23virtio+simpledrm, 11/11, 6/6).
Reste à v0.5 : multi-écrans (étape 2 — harnais 2 têtes virtio-gpu).

### Clôture de l'étape 2 et de v0.5 (28 octobre 2026)

Étape 2 « multi-écrans (2 sorties) » livrée : commit `fdd002a`
(swap trans-sortie au Mod+Tab, facteur `outputs_of`, adoption des
fenêtres neuves par la sortie sous le pointeur). QA complète (ISO
reconstruite du 28 oct. 04:05, SHA-256 vérifiée) : harnais 2 têtes
`t-yaor-out2` 16/16 + 6/6 — 2 `wl_output`, tiling indépendant par
tête mesuré au screendump QMP, swap trans-sortie avec inversion de
couleurs (tête 0 tout orange / tête 1 tout vert), sortie propre —,
régression single-sortie `t-yaor-tiling` 26/26 + 6/6 sur le même
binaire, régressions v0.4 obligatoires vertes (16/16, 23/23virtio+
simpledrm, 11/11, 6/6). Leçons de diagnostic documentées dans
`evidence-graphics.md` (recette QEMU multi-têtes headless, canal PS/2).

**Tous les critères de sortie de v0.5 sont cochés avec preuves**
(tiling maître+pile, raccourcis, configuration déclarative TOML +
SIGHUP, multi-écrans 2 sorties, traçabilité REQ-SW-006/015) :
jalon **v0.5 — Desktop Core** atteint. Enchaînement : v0.6 profils
Caméléon.

## Suite des jalons v0.7 → v1.0

L'état de v0.6/v0.7 est une photographie documentaire ; la validation visuelle de l'image
courante reste à faire. ADR-030 réoriente la suite vers un desktop complet construit par
réutilisation. Les critères précis de v0.8/v0.9 seront fixés après la matrice des fonctions,
la sélection des candidats et la mesure mémoire de référence. Les nouveaux critères ci-dessous
sont des portes de planification, pas des résultats déjà obtenus.

## v0.6 — Caméléon (implémenté ; clôture à revalider)

**Périmètre (roadmap Phase 4 — Caméléon)** : les trois profils
d'interface — **classique** (panneau principal type barre des tâches +
menu d'applications, fenêtres flottantes), **macOS-like** (barre
supérieure + dock), **tiling** (le socle maître+pile de v0.5, espaces
de travail) — et le **changement de profil**. Conformément à l'HLD
(`desktop-architecture.md`) : les profils sont des **configurations de
l'expérience de bureau, pas trois systèmes indépendants** — un seul
Desktop Core, coordonnant WM et UI Engine, pilote les trois.

**Décisions d'ouverture (faites avec le produit, 28 octobre 2026)** :

1. **Barre/dock/panneau = clients layer-shell dédiés** (ex. `yaor-panel`,
   `yaor-dock`) : binaires Wayland parlant `wlr_layer_shell` au
   compositor — conforme à l'HLD (UI Engine distinct du compositor),
   les thèmes et variantes de panneaux évoluent sans recompiler le
   compositor. Faisabilité vérifiée : le Smithay vendu 0.7 expose
   `WlrLayerShellState`/`layer_map_for_output` (gabarit anvil),
   aucune extension du vendoring (ADR-018) ;
2. **Quatre étapes progressives** : étape 1 — socle layer-shell dans le
   compositor (mapping par sortie, zones exclusives soustraites de la
   zone utile du tiling) + profil classique (barre, menu d'applications)
   ; **étape 1b — flottant + décorations serveur + taskbar basse**
   (REQ-SW-008 complet ; décision produit du 29 octobre 2026 : la
   taskbar du profil classique est **en bas**, Windows-like strict, et
   le volet flottant — absent des étapes initiales — est explicitement
   planifié ici) ; étape 2 — profil macOS-like (barre supérieure +
   dock) ; étape 3 — changement de profil + espaces de travail du
   profil tiling ;
3. **Menu d'applications / dock peuplés d'apps YAOR** (clients internes
   de démonstration + waytest) — pas de scan `.desktop` en v0.6
   (l'image live n'a pas d'applications tierces à lister) ;
4. **Changement de profil à chaud** via SIGHUP (même mécanisme que le
   rechargement de configuration v0.5, prouvé en QA).

Traçabilité : REQ-SW-007 → TEST-DESK-002, REQ-SW-008 → TEST-UI-001,
REQ-SW-009 → TEST-UI-002, REQ-SW-010 → TEST-UI-003 (parties requises
déjà dans la matrice). Maquettes des profils livrées dans `maquettes/ui-ux/screens/` ; identité et assets de marque
sont dans `docs/07-brand/` et `maquettes/brand/exports/`. Les critères TEST-UI-001/002/003
s'y réfèrent.

### Étape 1 — socle layer-shell + profil classique (28 octobre 2026)

Étape 1 « socle layer-shell dans le compositor + barre/menu du profil
classique » livrée : commit `da13e19` (11 fichiers, +1 200 lignes) —

- **Compositor** : global `wl_layer_shell_v1` du Smithay vendu 0.7
  (gabarit anvil, aucune extension du vendoring — ADR-018).
  `state.rs` : `surface_under` avec les couches Overlay/Top au-dessus
  des fenêtres et Bottom/Background en fond, plus
  `exclusive_layer_surface` (Top/Overlay à clavier exclusif) ;
  `shell.rs` : handler + delegate, **configure initial envoyé en
  réponse au premier commit** (modèle `ensure_initial_configure`
  d'anvil — sans lui le client layer-shell n'est jamais configuré et
  ne rend pas) ; `policy.rs` : zone utile via `non_exclusive_zone`
  (la zone exclusive 24 px de la barre retire la bande du tiling) ;
  `render.rs` : couches Top/Overlay rendues au-dessus de l'espace,
  Bottom/Background dessous ; `input.rs` : touches routées à la couche
  à clavier exclusif AVANT fenêtres et raccourcis (modèle anvil
  `KeyAction::NonEscalate`).
- **`yaor-panel`** : premier client layer-shell du système — barre
  supérieure (couche Top, ancrée gauche+droite, largeur 0 = pleine
  largeur, zone exclusive 24 px) avec bouton menu et version du
  produit ; volet menu (couche Overlay, clavier exclusif, Escape
  referme) peuplé des apps YAOR de démo waytest/xwtest (décision
  produit : pas de scan `.desktop`), lancées avec l'environnement
  hérité (`WAYLAND_DISPLAY` + `DISPLAY=:0`) ; rendu logiciel wl_shm
  Argb8888, police bitmap 5x7 intégrée (capitales + chiffres + « . ») ;
  pool SlotPool pré-dimensionné (2 slots barre + 1 slot menu — la
  croissance d'un SlotPool passe par `set_len` + remap mmap +
  `wl_shm_pool.resize`, rendue impossible à l'exécution).

QA complète (ISO reconstruite, rebuild `--from 04`) : nouveau harnais
`t-yaor-panel` **22/22 mesures + 4/4 sortie** — barre rendue en haut
de la tête 0 (25 396 px) et PAS sur la tête 1 (panneau = première
sortie) ; zone exclusive prouvée par différence (vert jamais au-dessus
de y=22 sur la tête 0, jusqu'à y=0 sur la tête 1 sans panneau) ; volet
Overlay au clic ; Escape referme (routage clavier exclusif → panel) ;
lancement des apps par le menu — délai clic → app prête **2,7 s**
(waytest 640x388 tuilée sous la barre ; xwtest : fenêtre X11 bleue
161 746 px) ; sortie propre 4/4 (panel détecte la coupure de socket,
maître DRM rendu sans erreur). Régressions vertes : `t-yaor-tiling`
26/26 + 6/6, `t-yaor-comp` 16/16, `t-yaor-comp-wm` 23/23 x2 (virtio +
simpledrm), `t-yaor-comp-xwl` 11/11, `t-yaor-sess` 6/6.

Leçons de diagnostic documentées dans `evidence-graphics.md` :
(1) configure initial d'une layer surface en réponse au premier
commit — sans lui le client attend indéfiniment ; (2) la marge d'une
layer s'empile AVEC la zone exclusive des couches inférieures (layer
map Smithay) : un `set_margin` égal à la hauteur de la barre décale le
volet de 24 px et fausse tout le hit-test — le « décrochage » de 15 s
présumé n'a jamais existé, les clics étaient traités à la seconde,
simplement pas là où on les croyait ; (3) sondage d'horodatage en
uptime invité écrit par courtes lignes (< 75 caractères — la console
série duplique parfois des octets sur les lignes longues), motifs QA
sans accent ni parenthèse.

### Habillage « ambre sur noir » + logo (28 octobre 2026)

Identité visuelle du produit appliquée au panel : palette ambre sur
noir (panneau `#101014`, bouton `#E8862E`, bordure `#B96A1F`, texte
`#F2E8DC`) et logo 24×24 incorporé en bitmap littéral
(`components/yaor-panel/src/logo.rs` — généré depuis l'emblème
`maquettes/brand/exports/yaor-os-amber-emblem.png`, fond transparent, retiré
du dépôt le 02/12/2026 — cf. `docs/07-brand/05-assets/00-index.md` ;
pas de décodeur PNG, convention « un besoin = un fournisseur »).
Emblème et déclinaisons dans `maquettes/brand/exports/` ; maquettes des profils dans
`maquettes/ui-ux/screens/`. QA : `t-yaor-panel` **23/23 + 4/4** (nouveau contrôle
« logo ambre rendu » : 100 px mesurés) ; régressions vertes (tiling
26/26 + 6/6, comp 16/16, comp-wm 23/23 ×2, comp-xwl 11/11,
sess 6/6). Leçon harnais documentée dans `evidence-graphics.md` :
détection du volet par sa bordure ambre (le fond noir du panneau est
indiscernable du fond sombre de waytest).

### Étape 1b — flottant + décorations serveur + taskbar basse (ouverte 29 octobre 2026)

Audit d'écart (29 octobre 2026, fait avec le produit) : REQ-SW-008 exige
une organisation « de type Windows-like » avec **fenêtres flottantes** —
l'étape 1 n'a livré que le socle UI (barre + menu) sur la politique de
tiling de v0.5, et le volet flottant n'était planifié dans **aucune**
étape. Décisions produit : taskbar **en bas** (Windows-like strict) ;
le flottant passe **avant** le dock (étape 2) et le tiling-propre
(étape 3). Périmètre de l'étape :

1. **Politique de WM flottante** (profil classique) : positionnement
   libre, empilement (clic → focus → surélévation), déplacement par
   grab (mécanisme v0.4 déjà là), resize par les bords ; le tiling
   maître+pile reste la politique du profil tiling — le profil choisit
   la politique (configuration du Desktop Core, HLD).
2. **Décorations serveur** : barre de titre dessinée par le compositor
   (gabarit `decorations` d'anvil, Smithay vendu), boutons fermer/
   maximiser, liseré ambre `#E8862E` sur la fenêtre focus, drag par la
   barre de titre — aucun changement des clients (pas de
   `xdg-decoration` côté client).
3. **Taskbar basse** : `yaor-panel` ancré **Bottom** (zone exclusive
   24 px), bouton YAOR (Démarrer) à gauche + **liste des fenêtres
   ouvertes** (clic → focus/minimise). Faisabilité tranchée le
   29 octobre (arbre Smithay 0.7 vendu inspecté) : liste via le
   protocole standard **`ext-foreign-toplevel-list-v1`** (module
   serveur `foreign_toplevel_list` du Smithay vendu, client via le
   wayland-protocols 0.32 vendu — pas de gabarit anvil, branchement
   maison comme la layer-shell) ; **actions** (activer/minimiser/
   fermer) via un **protocole privé minimal `yaor_toplevel_control_v1`**
   (wayland-scanner vendu, 3 requêtes identifiées par l'`identifier()`
   du handle — `ext-foreign-toplevel-management` absent du vendu).
   Décorations serveur : gabarit complet `anvil/src/shell/ssd.rs`
   (HeaderBar pointer/clic, redraw) à adapter à la palette ambre.
4. **Moteur de thème raster minimal** (réponse directe au rendu
   jugé « extrêmement pauvre », 29 octobre) : rectangles arrondis
   anti-aliasés (SDF par pixel), dégradés verticaux, police bitmap AA
   plus grande (glyphes précalculés hors-ligne, littéral), logo 64×64
   dans le volet ouvert — premiers clients : décorations + taskbar.

Critères de sortie : bureau flottant complet au clic (move/resize/
close/maximize) sous taskbar basse ; QA étendue de `t-yaor-panel`
(taskbar basse, liste de fenêtres, décorations) ; régressions vertes
(tiling 26/26+6/6 inchangé — le profil tiling ne change pas) ;
maquette `mockup-profil-classique.svg` mise à jour = cible de l'étape.

### Étape 1e — bureau réel : fond d'écran et emblème (6 novembre 2026)

Le bureau affiche les **assets du produit** au lieu de rendus
procéduraux : `desktop.toml` expose `[wallpaper]` (`path`, `fit`),
`[logo]` (`path`) et `[theme]` ; la crate `yaor-assets` (membre du
workspace) décode PNG/JPEG via la crate `image` vendue dans l'arbre
Smithay (ADR-018), et le build installe les fichiers dans
`/usr/share/yaor/` (phase `yaor_components`). Livraison : commit
`8c38949`.

- **1e.fond — compositor.** `render.rs` charge `wallpaper.path` et
  cadre l'image à la taille de la sortie : `cover` (défaut) recadre le
  débordement au centre, `fit` centre l'image entière sur le dégradé
  procédural conservé (1d.fond). Le buffer est mis en cache par
  (taille, chemin, cadrage) — un décodage par changement, jamais par
  image — et un SIGHUP reprend la nouvelle image. Repli : chemin vide,
  fichier absent ou format illisible → dégradé procédural (le bureau
  démarre toujours). Journal : `fond d'écran : <chemin> 678x452 ->
  1280x800 cover`.
- **1e.logo — panel.** `yaor-panel` lit `logo.path` (même crate
  `yaor-config`, aucun format dupliqué), réduit l'image à 24x24
  (`yaor-assets::resize`, lanczos3) et la blitte avec **mélange
  alpha** (les pixels translucides se composent sur le noir du
  panneau) ; le bitmap incorporé `logo.rs` devient le repli. Journal :
  `emblème : <chemin> 1254x1254 -> 24x24`.

**Défauts corrigés au passage** (travail 1e antérieur, jamais
recompilé) : `yaor_config::parse_color` rendait `#RRGGBBAA` dans
l'ordre RRGGBBAA alors que le contrat et les buffers Argb8888 exigent
AARRGGBB (alpha en tête) ; le test `yaor_assets::cover_size` attendait
un cadrage « contain » (400x800) sur une source portrait alors que
`cover` doit couvrir la cible (1280x2560) — la fonction était juste,
le test est corrigé.

**Vérifications exécutées** : `cargo test -p yaor-config -p yaor-assets`
**14/14** (8 + 6), `yaor-panel` **3/3** (mélange et bornes du blit
d'emblème), `cargo check --workspace --all-targets` vert, build
hors-ligne (`CARGO_NET_OFFLINE`) sur l'arbre vendu.

#### 1e.theme — palette, rayon et ombre routés

`[theme]` n'est plus de la configuration morte :

- **compositor** — `config.rs` résout la section en `Palette` (couleurs
  0xAARRGGBB, repli canonique **par couleur**, `corner_radius` borné
  2..24, `shadow` borné 0..1) et journalise le thème effectif
  (`thème : accent #E8862E … rayon 10 ombre 0.55`) ; `ssd.rs` tire du
  thème la bordure de focus, le fond de la barre de titre, les
  pastilles (survol dérivé par éclaircissement), les glyphes, le rayon
  des coins (dessin **et** géométrie des anneaux, via `ssd::corner_r`)
  et l'intensité de l'ombre. `theme_epoch()` est incrémenté à chaque
  SIGHUP et fait partie des clés de cache (barre de titre, anneaux de
  coins, ombre) : le thème change **sans quitter la session**.
- **panel** — `init_assets` charge `desktop.toml` une fois et résout
  les couleurs (barre, bouton, volet, tuiles, textes, séparateurs,
  liseré au repos dérivé par atténuation du gris secondaire).
  Journal : `thème : accent #E8862E panel #101014 source <fichier>`.

Tests : `yaor-config` 8, `yaor-assets` 6, `yaor-common` 25,
`yaor-compositor` 4 (dont résolution RGBA et bornes du thème),
`yaor-panel` 5 (mélange d'emblème, atténuation, repli couleur par
couleur) — **48/48**, `cargo check --workspace --all-targets` vert.

**Reste à faire** : la **QA QEMU** du jalon (rebuild ISO 04→06,
`t-yaor-panel` emblème/taskbar, screendump du fond d'écran,
rechargement de thème par SIGHUP) — non exécutable dans
l'environnement de rédaction (étapes 04 et 06 en root) ; un asset de
fond à la résolution native des sorties QA (l'image fournie fait
678x452, agrandie en `cover`).

### Étape 2 — profil macOS-like : dock flottant (6 novembre 2026)

Le profil macOS-like demande **barre supérieure + dock**. La barre est
livrée depuis l'étape 1 (`yaor-panel`) ; cette étape apporte le **dock**,
client layer-shell dédié `yaor-dock` — conforme à la décision d'ouverture
du jalon (barre/dock/panneau = clients séparés, jamais dans le
compositor).

- **Crate partagée `yaor-ui`** — le dock a besoin des mêmes primitives que
  le panel (canvas Argb8888, rectangles et pilules anti-aliasés par SDF,
  police bitmap 5×7, palette `[theme]`). Plutôt que de les dupliquer,
  elles sont extraites du panel dans `components/yaor-ui` : le panel les
  consomme désormais (rendu **inchangé**, seules les définitions ont
  bougé, ses tests de dessin suivent) et le dock s'en sert. S'y ajoute
  `fill_rrect_premul` (RGB prémultiplié + alpha de couverture) pour les
  surfaces **non opaques** : sans elle, les coins arrondis du dock
  laisseraient une frange sombre sur le fond d'écran.
- **`yaor-dock`** — barre en couche Top ancrée **bas seul** : le
  layer-map du compositor la **centre** horizontalement (`arrange`) et la
  zone exclusive vaut 0, donc **les fenêtres gardent tout l'écran** — à
  la différence de la taskbar du profil classique (zone exclusive de
  24 px, pleine largeur). Contenu : tuile d'emblème (lanceur, image
  `logo.path` réduite à la tuile) puis une tuile par fenêtre publiée par
  `zwlr_foreign_toplevel_management_v1` — même canal que la taskbar —
  avec l'initiale de l'app_id, un point ambre quand la fenêtre a le focus
  et une mise en évidence au survol. Clic : restauration si minimisée
  puis activation. La largeur est recalculée à chaque changement de
  liste (`set_size` + commit) : l'`arrange` du compositor renvoie un
  configure, le redessin part de la taille validée.
- **Configuration** — section `[dock]` de `desktop.toml` : `height`
  (72 px) et `icon` (56 px), **bornés par le client** (40..200 et
  24..hauteur-16) pour qu'une valeur aberrante ne casse pas le bureau.
- **Image** — `yaor-dock` est compilé puis installé dans `/usr/bin` par
  la phase `yaor_components`, avec un contrôle `--version` comme les
  autres binaires.

Tests : `yaor-ui` 12 (formes AA, prémultiplié, police, thème, blit),
`yaor-dock` 4 (géométrie et centrage, bornes, hit-test des tuiles,
initiale), `yaor-config` 9 (`[dock]` partiel), `yaor-panel` 2 (libellé de
taskbar, conversion civile), plus les suites existantes — **62/62**,
`cargo check --workspace --all-targets` vert.

**Reste à faire** : le **changement de profil** (étape 3) — élire le
profil au SIGHUP et démarrer barre/taskbar/dock en conséquence
(aujourd'hui les surfaces se lancent séparément) ; l'**agrandissement au
survol** du dock (maquette macOS) exige une surface plus haute que la
barre, donc un arbitrage d'animation ; la QA QEMU (`t-yaor-dock` : barre
centrée, tuiles des fenêtres, activation au clic, absence de zone
réservée) — non exécutable dans l'environnement de rédaction (étapes 04
et 06 en root).

### Étape 3 — changement de profil à chaud (6 novembre 2026)

Les trois profils ont désormais leurs surfaces : la barre et la taskbar
(classique, étape 1), le dock (macOS-like, étape 2), le maître+pile
(tiling, v0.5). Cette étape les rend **électifs** — un profil est une
configuration de l'expérience de bureau, pas un système distinct (HLD
`desktop-architecture`), et la bascule se fait **sans quitter la
session**, par le SIGHUP déjà utilisé pour la configuration (v0.5).

- **`[profile] name`** (`classic` | `macos` | `tiling`) dans
  `desktop.toml`, **opt-in** : section absente = comportement v0.4/v0.5
  exact (`[layout] mode` décide, aucune surface masquée — les QA
  établies ne bougent pas, d'où la section commentée dans
  `default.toml`). `DesktopConfig::layout_mode()` porte la règle
  « profil prime sur `[layout] mode` » ; le profil choisit aussi les
  surfaces : taskbar en classique et tiling, dock en macOS-like.
- **Compositor** — un seul point de vérité, `config::layout_mode()`, là
  où six lectures de `[layout] mode` étaient dispersées (politique de
  placement, décorations serveur des fenêtres Wayland et X11). Au
  SIGHUP, la bascule est journalisée (`profil : classic -> macos
  (disposition floating)`) et la disposition est ré-appliquée à la
  frame suivante : fenêtres tuilées libérées sur place (tiling →
  flottant), décorations serveur posées/retirées selon le mode.
- **Clients** — le panel et le dock relisent `desktop.toml` au SIGHUP.
  Le module `yaor_config::hup` installe un gestionnaire
  async-signal-safe (store atomique + un octet dans un tube) et les
  boucles attendent en `poll` sur le fd Wayland **et** sur le tube :
  ni minuterie, ni scrutation de fichier, réveil immédiat. Le panel
  garde sa barre et **masque sa taskbar** hors profils classique et
  tiling (zone exclusive 0 → les fenêtres récupèrent la bande de
  24 px ; région d'entrée vide → les clics traversent ; buffer
  transparent, la surface reste mappée pour revenir). Le dock fait de
  même hors profil macOS-like (surface ramenée à 1×1). Thème et
  `[dock]` sont rechargés au passage.

Tests : `yaor-config` 14 (profils élu/absent/inconnu, préséance sur
`[layout] mode`, réveil par SIGHUP réel), `yaor-dock` 5 (visibilité),
`yaor-panel` 3 (visibilité de la taskbar), `compositor` 5 (disposition
effective) — **70/70** au total, `cargo test --workspace` vert.

Reste à faire à cette date : le lancement des surfaces par le profil
(aujourd'hui le harnais QA démarre panel et dock) — **livré depuis**,
voir la section du 9 novembre.

### Espaces de travail (8 novembre 2026)

Les **espaces de travail du profil tiling** (maquette : 1-5 en barre)
sont livrés et prouvés à l'écran — la QA QEMU du changement à chaud
(TEST-UI-004) est au passage **réalisée** : le harnais t-yaor-espaces
bascule le profil par SIGHUP dans la même session (tiling → classic)
et vérifie la fusion des espaces (aucune fenêtre perdue).

- **Compositor** : cinq espaces pour le maître+pile ; le code v0.5
  reste intact (`tiled` EST l'espace courant, les autres vivent dans
  des slots « fenêtre + dernière position de tuile », même modèle que
  les minimisées). Mod+1..5 bascule, Mod+Shift+1..5 envoie la fenêtre
  focusée puis bascule (convention sway) ; au départ du maître+pile,
  les slots fusionnent. Protocole privé `yaor_workspace_v1` (crate
  `yaor-protocol`, codegen wayland-scanner vendu — ADR-018) : event
  `current`, requests `switch`/`send_focused`, mêmes gardes que les
  raccourcis. Raccourcis rebindables `[keys] workspace*` (défauts
  Mod+N / Mod+Shift+N).
- **Panel** : indicateurs 1-5 cliquables dans la barre (maquette :
  pilule discrète, actif ambre + soulignement), profil tiling seul ;
  l'espace actif arrive par `current`, le clic émet `switch`.
- **`yaor-ctl`** : `workspace` (consultation), `workspace N`
  (bascule), `send N` (envoi du focus) — client wayland minimal via
  le même protocole.

Leçons QA (t-yaor-espaces 36/36 + 5/5, banc usb-tablet absolu) :
`window_output_of` avait un repli inatteignable (le `?` direct) — les
fenêtres « arrivant » d'un autre espace n'étaient jamais re-mappées ;
le focus se pose APRÈS le re-map ; jetons de diagnostic sur les no-op
(un drop PS/2 et un no-op ne doivent pas être indiscernables) ; le
handler ABS du pointeur met `pointer_location` à jour ; le banc QEMU
du harnais embarque qemu-xhci + usb-tablet (injection ABSOLUE — l'axe
Y rel de la souris PS/2 de repli est mort) et le clic indicateur
s'auto-corrige en boucle fermée sur les positions journalisées.

Non-régression complète (ISO 22:38) : tiling 26/26 + 6, profil
24/24 + 3, float 36/36, taskbar 17/17 + 3, menu 16/16 + 3, dock
16/16 + 3.

**Lancement des surfaces par le profil** : livré le 9 novembre
(section suivante).

### Lancement des surfaces par le profil (9 novembre 2026)

Le **compositor lance lui-même les clients du shell** selon le profil
élu (`desktop.toml` `[profile] name`) — dernier point du jalon :
- **Module `launcher.rs`** : le panel (voulu des trois profils) est
  lancé à l'ouverture de session, la sortie primaire déjà configurée
  (les surfaces layer-shell trouvent une cible) ; le dock est lancé
  au passage en profil macOS-like et **terminé** en sortant (profil
  précédent capturé avant le rechargement). Les enfants héritent du
  stdio (jetons `yaor-panel:` / `yaor-dock:` dans le journal du
  compositor) et reçoivent `WAYLAND_DISPLAY` / `XDG_RUNTIME_DIR`
  depuis la socket du compositor ; SIGTERM au démontage, avant le
  retrait de la socket.
- **SIGHUP** : ordre prouvé par QA — le signal est **transmis aux
  enfants existants d'abord** (panel et dock relisent `desktop.toml`
  et se masquent/se remasquent), **puis** la réconciliation lance ou
  termine le dock. Un SIGHUP tombant sur un dock fraîchement spawné
  peut l'atteindre avant l'installation de son handler (dock tué,
  jamais rendu — leçon run 3).
- **Porte QA** : `YAOR_SHELL_AUTOSTART=0` coupe tout (défaut ON pour
  l'image réelle) ; les 33 harnais/sondes existants sont patchés pour
  garder leurs instances manuelles (deux barres layer-shell
  superposées fausseraient les mesures de pixels).

QA QEMU `t-yaor-launcher` **24/24 + 6/6** (ISO 01:29, banc
qemu-xhci + usb-tablet) — harnais du **lancement des surfaces par le profil**, sans
rapport avec l'ancien client `yaor-launcher` (retiré le 02/12/2026) : le harnais ne
démarre AUCUN client à la main (c'est la preuve) ; un panel unique au rendu (`/proc/*/comm`,
pas de `pgrep` dans l'image) ; jetons launcher (panel lancé / dock
lancé / dock arrêté / panel arrêté au démontage / SIGHUP transmis) ;
pixels par profil **dans la même session** — taskbar sombre froide
en classique (4828 px au coin), **absente en macOS-like (0 px,
dock centré au rendu)**, de retour en tiling avec les digits
d'espaces actifs (23 px) ; sortie Mod+Shift+E propre (socket
retirée, maître DRM rendu, device fermé). Rendus :
`~/yaor-qa/renders/demo-{classique,macos,tiling}.png`.
Non-régression : `t-yaor-espaces` **36/36 + 5/5**.

Leçons du banc : une ligne printf longue arrive **corrompue** dans
l'invité (un « n » parasite → TOML illisible → repli usine) —
écriture en lignes courtes séparées + `cat` de vérification avant
usage ; `pgrep` absent (pas de procps) — lecture des `comm` sous
`/proc` ; le raccourci de sortie pressait Mod+E **sans Shift** (le
canal PS/2 n'y est pour rien : séquence corrigée, retry ×4).

### Clôture de v0.4 (28 octobre 2026)

Tous les critères de sortie du jalon sont cochés avec preuves (session KMS,
gestion des fenêtres, XWayland, sessions logind, traçabilité REQ-SW-005).
Étapes de réalisation : étape 1 « crate compositor » (`deb28c3`), étape 2
« session udev/KMS, rendu et entrées » (`46ffefe`), étape 3 « gestion des
fenêtres » (`7c4edd7`), étape 4 « XWayland » (`4ee641b`), étape 5
« sessions logind » (`a3a5501`), étape 6 « traçabilité » (`2c367ce`). ISO de référence :
`yaor-live-x86_64-0.2.0.iso` (0.2.0, ADR-022), empreinte SHA-256 publiée à
côté. Enchaînement : v0.5 Desktop Core (tiling, moteur de configuration,
multi-écrans).

## v0.7 — Identité et shell expérimental (gate franchie le 10/12/2026)

**État :** Braise/verre, profils, panneaux, dock et clients YAOR sont validés en QEMU sur
l'ISO `9877368a…` (rapport `06-testing/03-test-report.md`, § 4d) ; la reconstruction
`8d7eea92…` avec le correctif E-02 est vérifiée à son tour (volet centré, § 4d). La clôture
ne vaut pas livraison v1.0 : les écarts de release (E-05/E-06 — E-02 corrigé le 10/12) et
le périmètre v0.8/v0.9 restent ouverts.

**Clôture :**

- [x] Confirmer dans QEMU l'affichage du bureau, les entrées souris/clavier et les trois
  profils sur une image issue du commit courant (classic, macOS-like, tiling ; bascule à
  chaud et retour au profil d'usine).
- [x] Comparer les captures aux maquettes et enregistrer les écarts acceptés/refusés
  (fond sombre, taskbar icônes seules, modules Tiling, tuiles du dock, lanceur).
- [x] Exécuter `qa/qa-components.sh` (16/16 PASS dans l'invité) et les sondes de clôture,
  compléter TEST-UI-006/007 et mettre à jour le rapport (sondes 8/8, 7/7, 9/9, 3/3).
- [x] Documenter les limites (fichiers, terminal, notifications standard, réseau/audio,
  réglages) sans prétendre que le shell est complet (rapport § 4d, « Limites
  fonctionnelles du shell v0.7 »).

## v0.8 — Desktop complet OSS-first et accessibilité (planifié)

**Périmètre :** conserver `yaor-compositor`, achever un desktop quotidien cohérent en
réutilisant des clients open source maintenus, puis réaliser les exigences d'accessibilité.
Le détail des candidats est dans `03-architecture/04-component-selection.md` ; aucune adoption
n'est encore décidée.

**Critères de sortie proposés — à préciser après les pilotes :**

- [ ] Matrice maquettes → parcours → composants → tests approuvée ; tous les flux
  prioritaires sont pris en charge sans écran ou bouton factice.
- [ ] Les candidats sélectionnés ont une version et des empreintes épinglées, une licence
  vérifiée, une compilation hors ligne, et un test d'intégration avec les protocoles du
  compositor YAOR.
- [ ] Un seul fournisseur par fonction ; les clients YAOR remplacés ne sont retirés qu'après
  parité fonctionnelle et réussite des tests de non-régression.
- [ ] Parcours complets : ouvrir une application, gérer fenêtres et espaces, retrouver les
  notifications, changer de profil/thème, régler les fonctions réellement disponibles,
  sortir proprement ou éteindre.
- [ ] Chacun des trois profils est cohérent visuellement ; captures aux tailles de référence
  revues et approuvées par le porteur du projet ; aucun placeholder dans le parcours principal.
- [ ] `REQ-SW-012/013` et `REQ-NF-004` sont implémentées/testées ou explicitement replanifiées
  par mise à jour approuvée du SRS ; tests clavier et contrastes réalisés.
- [ ] Baseline RAM/PSS et démarrage mesurée avant/après, sous le même profil et matériel
  virtuel ; seuil d'acceptation approuvé. REQ-NF-002 (≤ 6 Mo PSS par composant résident,
  révisée le 07/12/2026) est validée par les mesures du § 4b du rapport de test.
- [ ] `cargo check`, tests, build release, tests QEMU, compatibilité applicative et rapport
  de test PASS ou écarts signés ; aucune déclaration de release sans preuve.

**Barre « wow » :** la qualité visuelle se vérifie sur les trois profils, les parcours
principaux sont compréhensibles sans explication orale, les composants partagent la marque
Braise sans incohérence, et le comportement dégradé (GPU, volume, batterie, réseau absents)
reste lisible et honnête. Le porteur décide de l'acceptation finale après revue visuelle.

## v0.9 — Polissage et validation de release (planifié)

- [ ] Corriger les défauts visuels et ergonomiques issus des essais d'utilisabilité.
- [ ] Stabiliser les performances et la consommation mesurées ; aucun gain annoncé sans
  comparaison reproductible.
- [ ] Tester sur au moins une configuration matérielle réelle représentative, en plus de
  QEMU ; consigner les modèles et les limites.
- [ ] Réaliser un essai de restauration de `/var` et des données utilisateur.
- [ ] Relecture indépendante du produit, de la sécurité, des licences et de la documentation.

## v1.0 — Bureau intégré et documenté (cible)

Déclarer v1.0 uniquement lorsque les critères de sortie de `06-testing/01-test-strategy.md` sont
passés, les exigences obligatoires disposent de résultats actuels, la licence du dépôt et
les droits des assets sont clarifiés, et le porteur du projet accepte le desktop final.
L'API de plugins (REQ-SW-011) reste un besoin v1.0 à détailler ; elle ne bloque pas v0.8 tant
qu'aucun système de plugins n'est annoncé comme livré.
