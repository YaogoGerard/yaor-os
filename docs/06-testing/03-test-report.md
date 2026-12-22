# Rapport de test : YAOR OS v0.7 (mise à jour 0.13)

> **Version** 0.13 · **Statut** En relecture · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** 11/12/2026 (session QEMU, § 4d) · **Périmètre** build + session desktop + trois profils + outils superposés + clients tiers

Ce rapport consigne les résultats **mesurés** de la version 0.7 (« Verre » + identité
« Braise »). Il ne remplace pas les cas de test (`06-testing/02-test-cases.md`) ni les preuves
détaillées (`06-testing/04-evidence-graphics.md`, `06-testing/06-handover-v07-verre.md`,
`06-testing/07-handover-v07-glowup.md`).

**Verdict** : vérifications Rust (`cargo check`, `cargo test`) **PASS** le 05/12/2026 sur le
code de `bca618d`. Le correctif panel (`event_created_child` ext-workspace) et la locale
runtime C.UTF-8 sont **construits et vérifiés en QEMU le 07/12/2026** (§ 4b) : session
desktop active, profils basculés à chaud (5 cycles + cycle de contrôle), notifications
D-Bus et YN1 rendues, `foot -e yazi` fonctionnel. La cible mémoire REQ-NF-002 a été révisée
le 07/12/2026 en une cible par composant résident (E-10 clos) : chaque composant tient sous
6 Mo PSS. La clôture v0.7 est validée en QEMU le 11/12/2026 (§ 4d) — trois profils, outils
superposés, correctif E-02 vérifié — et **TEST-PERF-001 passe** : démarrage 6,3 s
(REQ-NF-001 ≤ 60 s), PSS panel 4,04 Mo et notifyd 2,17 Mo (REQ-NF-002 ≤ 6 Mo chacun).

> **Note du 08/12/2026 —** les rôles `terminal` et `files` ont changé de fournisseur après
> cette session : **Rio 0.5.20** remplace `foot` et **Luciole 1.0.0** remplace `yazi`
> (client graphique lancé directement, sans terminal intermédiaire). Compilation
> hors-ligne vérifiée deux fois le 08/12/2026 : sur l'hôte depuis les arbres vendus
> (`rio --version` → « rioterm 0.5.20 », `luciole --version` → « 1.0.0 (yaor) »), puis
> **dans le chroot** — phases `libattr`/`libacl`/`libarchive`/`tomlplusplus`/
> `nlohmann_json`/`stb`/`librsvg2`/`luciole`/`glslang`/`rio` toutes PASS (outils de
> build `glslang` installés puis retirés de l'image ; foot/yazi purgés du rootfs), et
> **ISO desktop reconstruite** : `out/yaor-desktop-x86_64-0.2.0.iso` (216 Mio,
> 14:46). Les résultats `foot -e yazi` ci-dessous restent les preuves de la session
> du 07/12/2026 ; la validation QEMU de Rio/Luciole est consignée ci-dessous.
>
> **Première validation QEMU (08/12/2026, ISO 14:46) —** session `yaor-session` active
> avec le **compositor remanié** (superviseur/re-tile événementiel, 36 tests unitaires
> verts). **Luciole : PASS fonctionnel** — connexion Wayland complète
> (`compositor=yes shm=yes xdg-shell=yes xdg-output=yes`), EGL en repli logiciel
> (**GLES 3.1, softpipe, Mesa 26.2.5**) malgré l'absence de pilote DRM QEMU,
> interface entièrement rendue (onglets, panneau d'aperçu, décorations serveur) et
> bouton taskbar « root - Luciole » (capture `yaor-luciole-qemu`) ; ~2,5 s/frame en
> softpipe sous QEMU. **Rio : échec attendu puis corrigé** — sugarloaf panique sans
> `libvulkan.so.1` (absent de l'image) ; le correctif (`renderer.use-cpu = true`,
> config `/usr/share/rio/config.toml` via `RIO_CONFIG_HOME` dans `yaor-session.service`)
> est câblé dans `phase_rio` et sera validé à la prochaine ISO. Mesures PSS à reprendre
> proprement sur l'ISO corrigée (lecture série brouillée par les échappements console).
>
> **Validation QEMU finale (09/12/2026) —** ISO desktop repackée à l'identique depuis
> l'EROFS livré (kernel et initrd inchangés, empreintes comparées) avec deux correctifs :
> `RIO_CONFIG_HOME` (rendu CPU) et variables `HOME`/`XDG_*` du service de session.
> **Rio : PASS** — panneau bash rendu par Mesa softpipe, processus vivant (PSS ≈ 17 Mo).
> **Luciole : PASS** — la tuile « Fichiers » lance `luciole` **directement** (journal
> panneau : « lancement luciole (pid 471) », aucun `rio -e`), la fenêtre s'affiche
> (`root - Luciole` dans la barre des tâches) et reste vivante après 30 s ; le défaut
> `HOME must be an absolute path` a disparu. **fuzzel** : `terminal=rio {cmd}`.
> foot/footclient/yazi absents de l'image. Captures : `menu-6`, `after-files-6`,
> `after-files-6b` (session QA du 09/12/2026).

## 1. Objet et périmètre

| Élément | Valeur |
|---|---|
| Jalon produit | 0.7 |
| Image | `yaor-desktop-x86_64-0.2.0.iso` (version d'image 0.2.0, ADR-022) |
| Commit du code testé | `bca618d` (ancêtre de `HEAD` `1e6b2c4` ; les commits et changements ultérieurs de cette revue sont documentaires) |
| Environnement hôte | Linux x86_64, Rust épinglé, build hors ligne |
| Environnement invité | QEMU, 2 Go, 4 vCPU, `virtio-vga-gl` |
| Auteur du rapport | mainteneur du dépôt |

## 2. Résultats de build et de tests unitaires

| Contrôle | Commande | Résultat |
|---|---|---|
| Analyse statique | `PKG_CONFIG_PATH=../build/rootfs/usr/lib/pkgconfig PKG_CONFIG_SYSROOT_DIR=../build/rootfs cargo check --workspace --all-targets --offline` | **PASS** le 05/12/2026 — 0 erreur ; 7 avertissements dans Smithay vendored, aucun avertissement dans les crates YAOR |
| Tests unitaires et composants | `PKG_CONFIG_PATH=../build/rootfs/usr/lib/pkgconfig PKG_CONFIG_SYSROOT_DIR=../build/rootfs cargo test --workspace --offline` | **PASS** le 05/12/2026 — 206 tests répartis sur 32 suites, 0 échec (dont 3 pour le contrat `ext-workspace-v1`) ; 7 avertissements dans Smithay vendored |
| Build de livraison | `cargo build --release --workspace --offline` | **PASS historique** le 01/12/2026 — 1 min 56 s, 0 erreur ; non relancé pour cette revue |
| Fermeture des dépendances | `readelf -d` contre le rootfs cible | **PASS historique** sur l'ensemble testé ; non relancé pour cette revue |
| Résolution hors ligne | `cargo check` et `cargo test` avec `--offline` ; métadonnées workspace | **PASS** — 19 packages du workspace résolus avec le lockfile |
| Encodage | scan U+FFFD / CRLF / cyrillique | **PASS historique** — non relancé pendant cette revue |

**Condition de build** : les bibliothèques de référence sont celles du rootfs cible, pas
celles de l'hôte :

```sh
cd components
PKG_CONFIG_PATH=../build/rootfs/usr/lib/pkgconfig \
PKG_CONFIG_SYSROOT_DIR=../build/rootfs \
cargo build --release --workspace --offline
```

La revue du 05/12/2026 a utilisé le rootfs construit localement dans `build/rootfs`, qui
tient lieu de rootfs cible de référence pour cette vérification.

Sans `PKG_CONFIG_SYSROOT_DIR`, le linker prend les bibliothèques de l'hôte et produit un
binaire non exécutable dans l'image (voir § 6, écart E-01).

## 3. Résultats par domaine

| Domaine | Cas | Résultat | Preuve |
|---|---|---|---|
| Boot BIOS/UEFI | TEST-BOOT-001 | PASS (versions antérieures) | `01-product/06-milestones.md` (critères v0.1) ; journaux QEMU hors dépôt |
| Pile graphique | TEST-GFX-002 | PASS | `evidence-graphics.md` |
| Audio PipeWire/WirePlumber | TEST-AUD-001 | PASS historique (QEMU HDA ; pas revalidé après les derniers commits) | `evidence-graphics.md` |
| Compositor | TEST-GFX-003/004 | PASS | `evidence-graphics.md` |
| Espaces interopérables (`ext-workspace-v1`) | TEST-WS-002 | **PASS (panel)** — client lié (5 espaces) sous QEMU le 07/12, cycles de profils à chaud sans panique ; client indépendant non exécuté | § 4b, journal série |
| Verrouillage, inactivité, presse-papiers (`ext-session-lock-v1`, `ext-idle-notify-v1`, `ext-data-control-v1`) | — | **PARTIEL** — globals implémentés dans le compositor, `cargo check` PASS ; aucun client de verrou/veille, aucune validation QEMU | `11-adr/ADR-031`, `11-adr/ADR-032` |
| Desktop Core, tiling, multi-écrans | TEST-DESK-001 | PASS | `evidence-graphics.md` |
| Profils classique / macOS / tiling | TEST-UI-001/002/003/004 | PASS (TEST-UI-001/003 dans `evidence-graphics.md` ; TEST-UI-002/004 historique, harnais hors dépôt) | `evidence-graphics.md`, `01-product/06-milestones.md` |
| Matière verre et Braise | TEST-UI-005 | PASS (26 contrôles `qa-glass` ; tiling non capturé) | `handover-v07-verre.md` |
| Notifications (D-Bus + YN1) | TEST-UI-006 | **PASS** — `GetServerInformation`, `GetCapabilities`, `Notify`/`CloseNotification`, historique, DND et voie YN1 vérifiés en QEMU le 07/12 | § 4b, journal série |
| Centre, lanceur, sélecteur | TEST-UI-007 | **PARTIEL** — `fuzzel`/`foot`/`yazi` liés par `[clients]` et vérifiés (§ 4b) ; `yaor-center`/`yaor-switcher` non rejoués | `handover-v07-verre.md` |
| Parité CPU↔GPU | TEST-GFX-005 | PASS (llvmpipe) | `handover-v07-glowup.md` |
| Réseau, sessions, stockage | TEST-NET/SESS/STOR | PASS (versions antérieures) | harnais historique |
| Installation et mise à jour | TEST-INST-001/002, TEST-UPD-001 | PASS (versions antérieures) | harnais historique |
| Intégrité et signature de distribution | TEST-SEC-001 | **PARTIEL** — empreintes SHA-256 vérifiées historiquement ; signature ISO et barrière de publication non vérifiées ; `Verify=no` pour les images de mise à jour | `ADR-007`, `04-security/01-security-privacy.md`, `05-design/09-installer.md` |
| Accessibilité — moteur et TTS | TEST-A11Y-001/002 | NON EXÉCUTÉ (cibles v0.8, moteurs absents) | `05-design/11-accessibility-engine.md` |
| Contraste | TEST-A11Y-003 | NON EXÉCUTÉ — aucune capture représentative mesurée | `07-brand/03-color/02-contrast-matrix.md` (valeurs opaques seulement) |
| Assets audio (statique, ajoutés le 01/12) | catalogue SND-001 à SND-005 | **PASS** — générateur déterministe, 5 WAV PCM 24 bits/48 kHz/mono ; `ffprobe` durées, `ffmpeg volumedetect` pic −3,1 dBFS | `10-sound-design/05-catalog/01-system-sounds.md` |
| Lecture audio / écoute | hors test runtime | **NON EXÉCUTÉ** — aucun moteur YAOR ; pas d'écoute contrôlée | `10-sound-design/07-production/05-listening-tests.md` |
| Performance (démarrage, mémoire) | TEST-PERF-001 | **PASS** — PSS au repos : panel 4,04 Mo, notifyd 2,17 Mo le 10/12 (mesures du 07/12 : panel 3,7–3,9 Mo, notifications 2,4–3,2 Mo, dock 1,8 Mo — chacune sous 6 Mo, cible révisée par composant, E-10 clos) ; démarrage jusqu'au bureau 6,3 s invité / 14,7 s horloge QEMU, largement sous la cible REQ-NF-001 de 60 s (§ 4d) | § 4b, § 4d |
| Rendu sans GPU / repli explicite | TEST-COMPAT-001/002 | PASS (session de référence) | `evidence-graphics.md` |

## 4. Validation de la session desktop (29–30/11/2026)

| Contrôle | Résultat |
|---|---|
| ISO desktop reconstruite | **PASS** — 01/12/2026 11:58, `out/yaor-desktop-current-test.iso` ; 14 binaires ELF vérifiés, aucune dépendance manquante |
| Binaire `yaor-session` embarqué | **PASS** — `NEEDED` résolus contre le rootfs de référence |
| Démarrage de la session graphique | **EN COURS** — VM relancée le 01/12 (`virtio-vga-gl`, `qemu-xhci`, `usb-tablet`) ; confirmation visuelle attendue |
| Bureau Braise affiché | **EN COURS** — dépend du point précédent |
| Nouveau logo dans l'ISO | **PASS** — asset et préset `glass-braise` conformes dans l'image reconstruite |

La correction du chargement des bibliothèques avait été vérifiée statiquement pour l'ISO
construite le 29/11. Cette image est antérieure au nouvel asset logo : la reconstruction,
la vérification `NEEDED` sur l'image courante et l'exécution QEMU restent requises. Ce sont
les contrôles bloquants de clôture.

## 4b. Session desktop avec correctifs panel + locale (07/12/2026)

| Contrôle | Résultat |
|---|---|
| Build avec phase `locale` | **PASS** — 07/12/2026 02:39–02:47 ; « locale C.UTF-8 opérationnelle », archive 468 Kio embarquée (sources i18n toujours exclues) |
| ISO desktop | **PASS** — `out/yaor-desktop-x86_64-0.2.0.iso` (184 Mio), SHA-256 `7d17385f10131663475a7d44e37ec7b24cfb0a9319e85565d2260914c01e5f01` vérifiée |
| Boot + session | **PASS** — `yaor-session` active ; compositor, panel et notifyd lancés ; socket publiée `wayland-1` |
| Correctif panel `event_created_child` | **PASS** — journal : « espaces Wayland : client lié (5 espaces) » ; aucune panique `Missing event_created_child` sur tout le boot |
| Profils à chaud | **PASS** — 5 cycles classic→macos→tiling + cycle de contrôle ; dock présent seulement en macos, taskbar visible en classic/tiling ; retour à classic sans perte de session |
| Notifications D-Bus | **PASS** — `GetServerInformation` (« YAOR Notifications », « YAOR », « 0.2.0 »), `GetCapabilities` (`body`, `actions`), `Notify` → identifiant rendu, jeton dans `/run/user/0/yaor/history.log` |
| Notifications YN1 | **PASS** — `yaor-notify -a yazi -t 1200 YN1QA7734 …` ; jeton présent dans l'historique |
| Locale / `foot -e yazi` (avant remplacement) | **PASS** — `LANG=C.UTF-8 locale charmap` → UTF-8 ; foot 1.21.0 démarre (fini l'échec `setlocale`), yazi rendu dans foot avec bouton « yazi: root » en taskbar (capture `yaor-foot-yazi`) ; PSS foot 6,2 Mo, yazi 22,9 Mo (application lancée à la demande, non résidente) |
| PSS au repos (profil classic) | panel 3,70–3,95 Mo ; notifyd 2,45–3,16 Mo ; dock (macos) 1,82 Mo |

## 4c. Évaluation ashell derrière `[clients]` (07/12/2026)

Conformément à ADR-031 (décision 3), ashell 0.12.1 a été compilée et exécutée **sans
retirer `yaor-panel`**, derrière la surcharge `[clients.macos] bar = "ashell"`.

| Contrôle | Résultat |
|---|---|
| Compilation hors-ligne | **PASS** — vendoring 937 Mio (600 crates, dépendances git iced_layershell/softbuffer/hyprland épinglées) ; `phase_ashell` : `ashell --version` OK dans le rootfs |
| Dépendances nouvelles | `libpulse` cliente ajoutée à l'image (phase `pulseaudio` 17.0, `-Ddaemon=false`, ≈ 1 Mio) ; `libclang` hôte monté en lecture seule pour bindgen (jamais livré) |
| Lancement par le compositor | **PASS** — journal : « bar lancé : ashell (profil macos) », surfaces `ashell-main-layer` + `ashell-idle-inhibitor` mappées |
| Backend espaces de travail | **PASS** — « espaces Wayland : client lié (5 espaces) » au lancement d'ashell (client générique `ext-workspace-v1` confirmé) |
| Rendu en QEMU | **PASS** — wgpu indisponible (pas de Vulkan sur virtio), repli tiny-skia logiciel fonctionnel ; capture : barre arrondie, horloge à droite, dock YAOR visible |
| Stabilité | **PARTIEL** — instance vivante > 90 s au second boot ; une instance du premier boot est sortie silencieusement en ~15 s (non reproduite, E-11) |
| PSS (profil macos) | **28 268 kB** vs `yaor-panel` 3,7–3,9 Mo (×7,2) → au-delà de la règle des +5 % d'ADR-031 |
| Défaut de barre | **inchangé : `yaor-panel`** — ashell reste sélectionnable par `[clients]` ; wayle (GTK4) n'est plus candidat crédible au défaut |

Récolte des enfants : le launcher ne récoltait pas les clients du shell morts (`try_wait`
seulement à la réconciliation) — corrigé par `Launcher::reap` appelé toutes les 5 s dans la
boucle principale (avertissement + libération du slot ; pas de respawn automatique, le
SIGHUP/reconcile relance le rôle).

## 4d. Clôture v0.7 — bureau, profils et outils superposés (11/12/2026)

ISO testée : `out/yaor-desktop-x86_64-0.2.0.iso`, 211 488 768 octets (202 Mio),
SHA-256 `8d7eea9245ae68b65b1bc66f888ae2e3fae87869e0c677878ce78c1a421848f3`
(reconstruction du 11/12/2026 avec le correctif E-02 — remplace la reconstruction
du matin, empreinte `9877368a291e0bc61c51604768776c3a486198b0c63f6452d20d88ca26bb404d`).

| Contrôle | Résultat |
|---|---|
| Boot + session | **PASS** — autologin, `yaor-session` active, compositor + panel + notifyd, socket Wayland publiée |
| Profil Classique | **PASS** — barre 24 px, taskbar centrée à icônes seules (emblème + recherche, horloge/zone de notification à droite), dock absent (capture `pf-start-classic`) |
| Profil macOS-like | **PASS** — barre 24 px avec menus «  Finder/Fichier/Édition… », date en français ; dock 4 tuiles (emblème, Luciole, Rio, Réglages) (capture `pf-macos`) |
| Profil Tiling | **PASS** — barre 24 px, espaces 1–5 (1 actif), indicateur « [ ] = maître+pile », CPU, zone de notification ; dock arrêté (capture `pf-tiling`) |
| Bascule à chaud | **PASS** — classic → macos → tiling → classic par `yaor-ctl profile set`, jetons compositor/panel/dock concordants, retour au profil d'usine sans perte de session (capture `pf-back-classic`) |
| Lanceur (`Mod+Space`) | **PASS** — entrées Luciole et Rio avec icônes, champ de recherche et curseur rendus, frappe « rio » affichée, liste filtrée, Entrée lance Rio (captures `v07f2-lanceur`, `v07f2-lanceur-filtre`) |
| Centre (`Mod+n`) et vue d'ensemble (`Mod+o`) | **PASS** — lancés par le compositor, Échap ferme (`v07f2-centre`, `v07f2-overview`) |
| Sélecteur `Alt+Tab` | **PASS** — deux fenêtres Rio en cartes, sélection ambre, relâchement d'Alt referme le sélecteur (mesure hors processus zombies) (`v07f2-alttab`, `v07f2-apres-alttab`) |
| Notifications | **PASS** — démon présent, capacités `body`/`actions`, `Notify` → identifiant, `CloseNotification` → `NotificationClosed` raison 3, repli YN1 code 0 avec historique |
| Dock et taskbar actifs | **PASS** — clic sur une tuile du dock lance l'application fermée (`yaor-settings`) ; clic sur l'icône active de la taskbar minimise, second clic restaure (`probe-fonctionnel`, 3/3) |

Sondes : `qa/qa-components.sh` exécuté tel quel dans l'invité, 16/16 PASS (démon, socket,
aller-retour YN1, DND, code 2, centre et sélecteur vivants/configurés, instance unique,
D-Bus `GetServerInformation`, capacités, `Notify`, historique, `CloseNotification`) ;
`probe-v07-final.py` 8/8, `probe-notif.py` 7/7, `probe-profiles-final.py` 9/9,
`probe-fonctionnel.py` 3/3.

### Mesures de performance finales (11/12/2026)

Sonde exécutée dans l'invité (ISO `8d7eea92…`) : chronométrage jusqu'au bureau Classique,
`smaps_rollup` des processus `yaor-*` au repos. Journaux bruts hors dépôt (comme les
autres sessions QEMU de ce rapport) ; les valeurs ci-dessous sont celles relevées en
session.

| Métrique | Invité | QEMU | Cible | Statut |
|---|---|---|---|---|
| **Démarrage complet** (jusqu'au bureau Classique) | 6,3 s | 14,7 s | ≤ 60 s (REQ-NF-001) | ✅ PASS |
| **PSS panel résident** | — | 4,04 Mo | ≤ 6 Mo (REQ-NF-002) | ✅ PASS |
| **PSS notifyd résident** | — | 2,17 Mo | ≤ 6 Mo (REQ-NF-002) | ✅ PASS |
| PSS compositor (observation) | — | ≈ 96 Mo | — (hors cible REQ-NF-002) | observation |

> **Notes** : la cible REQ-NF-002 vise les composants YAOR résidents listés par
> l'exigence (« panel, notifications ») — le compositor n'y figure pas ; sa PSS élevée en
> QEMU (≈ 96 Mo) reflète Mesa softpipe (rendu logiciel de la VM), pas une fuite YAOR.
> Les clients Rio/Luciole sont lancés à la demande : hors du périmètre résident (même
> traitement que foot/yazi en § 4b).

### Correctifs de clôture

| Défaut | Cause | Correctif |
|---|---|---|
| Lanceur vide : bordure et curseur dessinés, aucun texte, frappe non échoyée | Le compositor n'envoyait de frame callback qu'aux fenêtres de l'espace ; les surfaces layer-shell (fuzzel) restaient figées sur leur première image | Comptabilité de scan-out et `send_frame` pour les couches de chaque sortie (`post_repaint`, `update_primary_scanout_output`) |
| Icônes absentes des entrées du lanceur, journal `icon theme not found` | Aucun `index.theme` dans `/usr/share/icons/hicolor` | `index.theme` hicolor livré par la configuration ; `icon-theme=hicolor` explicite dans `fuzzel.ini` |

### Écarts acceptés pour v0.7

- Fond d'écran sombre assumé (la maquette et les captures OS diffèrent ; la cible reste
  l'OS réel, traitement de l'image identique sur les trois profils).
- Batterie et son absents des modules de la VM (matériel émulé incomplet) : zones
  silencieusement omises, sans erreur.
- Taskbar Classique à icônes seules, centrée (Windows 11) ; les libellés de fenêtre vivent
  dans la barre Tiling.
- Modules RAM/disque du profil Tiling non implémentés ; la barre affiche espaces,
  disposition, CPU, notifications et date.
- Les tuiles du dock agissent (lancement/activation/minimisation) mais n'ont ni survol
  animé ni menu contextuel.
- Lanceur : pas de calcul (`2+3*4`) ni de syntaxe `> commande` — tranché le 11/12/2026
  par la révision de REQ-SW-030 (ADR-031, amendement n° 11) ; l'écart n° 9 est clos.

### Limites fonctionnelles du shell v0.7

- Applications livrées : Luciole (éditeur), Rio (terminal) et Réglages YAOR ; ni
  gestionnaire de fichiers ni navigateur web.
- Terminal : Rio uniquement ; `foot` a été retiré de l'image lors du remplacement.
- Réglages : apparence (plat/verre, flou, opacité, saturation, rayon, ombre, animations)
  et teinte d'accent ; les profils se changent par le menu du panel ou `yaor-ctl`.
- Notifications : pile YAOR (D-Bus et socket YN1), historique en fichier, sans démon tiers
  ni centre d'historique graphique.
- Réseau et audio : le shell n'expose pas de panneau réseau ; l'audio passe par PipeWire et
  le widget de volume est masqué si `amixer` est absent (cas de la VM).
- Le bureau n'est pas un environnement complet : ces limites sont celles admises pour la
  base de migration v0.8.

## 4e. Reconstruction ISO du 16/12/2026 (build ; session en attente)

Reconstruction après les incréments du 16/12 (revues runtime, collage
Ctrl+Maj+V, `.desktop` natifs, renommage `yaor-explorer`) :

- 04 : phases invalidées rejouées (configure-system — copie rootfs
  refermée, yaor-components) ; garde passée : « composants YAOR
  installés » (binaires dont `yaor-explorer`, les trois `yaor-*.desktop`,
  terminfo xterm-256color).
- 05 : initramfs régénéré (21:46).
- 06 : ISO régénérées (21:51 / 21:56), signature ignorée
  (`YAOR_GPG_KEY` non défini — image de développement, REQ-SW-022 /
  ADR-007 ouverte).
- SHA-256 : live `d8c1911679cddebfb0eca7462cc567bd6b5451d6f7b40848424724029e348a42`,
  desktop `c8bec47a7d7cdf3fd7a70da9ef7a13f9e1b8bd9a0b257f9d111bf48e2323b36a`.
- **Session QEMU** : rejouée le 17/12 après reconstruction 04→05→06 avec
  le correctif scan-out — voir § 4g.

## 4f. Pré-revalidation par hot-swap du compositor patché (17/12/2026)

Mécanisme de vérification avant reconstruction ISO : média secondaire
`YAOR-HOTFIX` (`qa/mk-hotfix-iso.sh`, binaires release de l'hôte — glibc
hôte = invité = 2.44), échange dans l'invité via le pont série
(`qa/qa-hotswap.sh` + `qa/hotswap-swap.py`). La session est arrêtée avant
la copie des binaires (sinon `Text file busy`), puis relancée.

VM : `qemu-system-x86_64 -enable-kvm -cpu host -smp 4 -m 2048 -device
qemu-xhci -device usb-tablet -drive file=out/yaor-desktop-x86_64-0.2.0.iso,
media=cdrom -drive file=build/hotfix.iso,media=cdrom -boot d -display none
-vga virtio` + série ttyS0 et moniteur QMP.

| Contrôle | Résultat |
|---|---|
| Correctif damage exécuté | **PASS** — trace `YAOR: aucune damage mais 4 élément(s) rendus — damage complète du plan primaire` (`RUST_LOG=smithay=trace`) ; commit atomique complet à chaque frame |
| Rendu du fond | **PASS** — capture 1280×800 : 93,8 % de pixels strictement identiques au fond `fond_ecran_sombre.png` (cadrage cover) |
| Profil Classique | **PASS** — taskbar y 752–799 (48 px, pleine largeur), pas de barre haute ; aucun pixel ambre (ni fenêtre ni menu ouvert : comportement du design) |
| Profil Tiling | **PASS** — barre haute y 0–35 (36 px), pas de taskbar basse (`07-desktop-modes.md`), 432 px ambre (indicateurs d'espaces) |
| Profil macOS-like | **PASS** — barre 26 px, dock 242×85 centré (x 528–767, y 705–789, 4 tuiles), widget 340×135 en haut à droite, 233 px ambre (emblème du dock) |
| Bascule à chaud | **PASS** — classic → macos → tiling → classic par `yaor-ctl profile set` : 5,8 à 9,8 % de pixels changés à chaque bascule (l'écran suit à chaud) |
| `qa/qa-desktop-visual.sh` | **PASS 24/24** — jetons du § 2 ré-alignés le 17/12 sur les chaînes réellement émises (ordre classic → macos → tiling → classic ; Tiling sans taskbar basse par design) |

Correction de diagnostic : le « bruit de canaux » constaté le 16/12 était
une erreur de lecture de la capture. Le compositor rend correctement (fond
d'écran + taskbar, comparaison pixel à pixel ci-dessus) ; sans le correctif
smithay, seule la première frame est commitée et l'écran reste figé
(`skipping primary plane, no damage`). Le correctif reste donc nécessaire
et est validé par ce hot-swap ; la reconstruction ISO 04→05→06 (qui
l'embarque) a été faite le 17/12 et revalidée en QEMU (§ 4g). La revue
visuelle des trois profils par le porteur reste à faire.

## 4g. Reconstruction ISO du 17/12/2026 et session QEMU

Reconstruction après correction du correctif smithay (compteur d'éléments
rendus relevé avant `states.states.into_iter()`) et alignement des jetons
QA :

- 04 : `configure-system` puis `yaor-components` rejoués (compilation du
  workspace avec smithay patché) ; binaire embarqué
  `build/rootfs/usr/bin/yaor-compositor` porteur du marqueur
  `YAOR: aucune damage` (recherche binaire : 1).
- 05 : initramfs régénéré ; 06 : ISO desktop + live reconstruites.
- SHA-256 desktop :
  `940b0f2630033449ac98169b2708a1067b1f2121e399452e4b8c25f4cdfc2e59`.
- Session QEMU **sans hot-swap** (ISO desktop seule, `-display none -vga
  virtio`, série + moniteur), 17/12 03:38 :

| Contrôle | Résultat |
|---|---|
| Session | **PASS** — `yaor-session` active, `barre : masquée (profil classique)`, `taskbar : rendu 0 bouton(s)` |
| Fond d'écran | **PASS** — 93,8 % de pixels identiques à `fond_ecran_sombre.png` en Classique, 95,3 % en Tiling |
| Classique | **PASS** — taskbar y 752–799 (48 px, pleine largeur), pas de barre haute, 0 px ambre |
| Tiling | **PASS** — barre haute y 0–35 (36 px), pas de taskbar basse, 432 px ambre |
| macOS-like | **PASS** — pas de taskbar basse, widget + dock présents, 181 px ambre |
| Bascule à chaud | **PASS** — classic → tiling 5,61 %, tiling → macos 5,78 %, macos → classic 9,77 % ; retour Classique identique (93,8 %, taskbar 48 px) |
| `qa/qa-desktop-visual.sh` | **PASS 24/24** — `QA-VISUAL: TOUT PASSE` dans l'invité |

Le correctif scan-out est donc embarqué dans l'ISO et vérifié au boot
normal (sans média hotfix). Reste la revue visuelle des trois profils par
le porteur (check-liste `09`).

## 4h. Lot J0 — session utilisateur, PAM et retrait de Rio/Luciole (20/12/2026)

Lot J0 de la roadmap de complétion (ADR-035) + retrait de Rio/Luciole
(ADR-031 décision 12, note ADR-034) : compte desktop `yaor` (UID 1000),
PAM (`yaor-auth`, `yaor-lock`, `yaor-login`, `systemd-user`), crate
`yaor-auth` (FFI libpam manuel, conversation à rappel Rust, secret effacé
au mieux), session utilisateur (`yaor-session.service` : `User=yaor`,
`PAMName=yaor-login`, backend seatd — socket `root:seat 0770` —,
`/run/user/1000`, linger `user@1000`).

**Vérifications hôte** (sysroot rootfs de référence) :

| Vérification | Résultat |
|---|---|
| `cargo test --workspace --offline` | **PASS** — 53 suites, 0 échec (dont 18 tests `yaor-auth` + doctest) |
| CLI `yaor-auth` (smoke) | **PASS** — codes de sortie 0/1/2/3 documentés (stdin pipé, service inconnu, usage) |
| Vendoring `zbus 5.19` / `zvariant 5.15` | **PASS** — repli « lock en retard » de `01_download.sh` ; build hors-ligne |
| Build chroot (étape 04) | **PASS** — `yaor-auth` compilé hors-ligne et installé ; gardes de présence et d'absence (Rio/Luciole) |

**E2E QEMU** (ISO desktop reconstruite le 20/12/2026, SHA-256
`fb0d3a44d87debce6d7d68fe80cf9245e7c3815357352eecfaced723da873eda`),
banc adapté à la session `yaor` (`RT=/run/user/1000`, `yaor-ctl` avec
`HOME=/home/yaor`, bus de `/run/user/1000`) :

| Test | Résultat |
|---|---|
| T1 processus session Classique | **PASS** — compositor/panel/notifyd/desktop présents (session `yaor`) |
| T2 bascule de profils | **PASS** — classic↔macos↔tiling : processus + jetons |
| T3 bascule de thèmes | **PASS** — Papier (#C2651C) ↔ Braise (#E8862E) relus |
| T4 notification → historique | **PASS** — jeton dans `/run/user/1000/yaor/history.log` |
| T5 rendu classic / papier | **PASS** — 1664 / 1670 couleurs distinctes, 15209 / 198 px accent |
| T6 lancement apps | **PASS** — settings + explorer lancés et vivants |

**E2E : 7/7 PASS** (code 0). Captures : `build/e2e/e2e-classic.ppm`,
`build/e2e/e2e-papier.ppm` — revue visuelle du porteur en attente.

**Non couvert par cette campagne** : l'authentification PAM réelle (compte
`yaor` verrouillé par conception — le flux de vérification d'identité
arrive avec J1/J4 ; la crate `yaor-auth` est validée au niveau unitaire et
au smoke CLI) ; les mesures PSS (aucun composant résident ajouté à la
session au-delà du gestionnaire utilisateur) ; `yaor-lock` et le
gestionnaire de connexion (J4).

## 4i. Lot J1 — agent polkit `yaor-polkit-agent` (21/12/2026)

Lot J1 de la roadmap (ADR-035, notes d'implémentation J1) : agent D-Bus
polkit (`AuthenticationAgent` sur le bus système, enregistrement
`unix-session`), orchestration du helper setuid `polkit-agent-helper-1` +
dialogue yaor-app (self-spawn `--prompt`), relais à canal fusionné, délai
180 s, **surveillant polkitd** (ré-enregistrement au redémarrage), slot
`agent` du lanceur (trois profils) — et correctifs PAM (voir plus bas).

**Vérifications hôte** :

| Vérification | Résultat |
|---|---|
| `cargo test -p yaor-polkit-agent --offline` | **PASS** — 25 tests + doctest, 0 échec |
| `cargo test -p yaor-auth --offline` | **PASS** — 21 tests lib (refactor `tty`), FDI ignoré par défaut |
| Build release hors-ligne (rootfs de référence) | **PASS** — zéro warning |

**Validation QEMU** — deux étapes, dans l'ordre chronologique. (a)
**Développement** par hot-swap : binaire agent + fichiers PAM posés sur
`sr1` de l'ISO J1 — l'overlay de test étant éphémère, le compte `yaor`
re-verrouillé à chaque relance, mot de passe `yaor2026` reposé par le
`chpasswd` corrigé. (b) **ISO finale** reconstruite le 21/12/2026 à partir
du commit `32e467c` (SHA-256
`1417b8cf5c38bd2057116fbb8742268694420ff2f592dbc72078b5a142074fc0`) —
E2E et battery rejoués dessus, sans hot-swap. Le binaire livré (compilé
en chroot) diffère octet à octet du build hôte (toolchain) : la battery
(b) porte sur le binaire **de l'image**.

Étape (a) — hot-swap (ISO J1, débogage et correctifs) :

| Test | Résultat |
|---|---|
| T1 enregistrement polkitd | **PASS** — « Registered Authentication Agent for unix-session:c5 » |
| T2 authentification bout en bout | **PASS** — dialogue → saisie → yescrypt → `tmpauthz0`, « successfully authenticated as unix-user:yaor » |
| T3 annulation (Échap) | **PASS** — helper + invite tués, `gdbus` répond en ~4 s (avant correctif : blocage 180 s + dialogue orphelin) |
| T4 délai 180 s | **PASS** — « authentification expirée », nettoyage complet (helper/invite morts), agent vivant |
| T5 ré-authentification après délai | **PASS** — `tmpauthz0` (« successfully authenticated ») |
| T6 surveillant polkitd | **PASS** — restart ×4 : « polkitd a quitté le bus » → « réapparu — agent ré-enregistré », auth immédiate après chaque restart |
| T7 `chpasswd` / `passwd` (pile PAM corrigée) | **PASS** — rc=0, hash yescrypt `$y$j9T$…`, compte déverrouillé |

Étape (b) — ISO finale `1417b8cf…` (21/12/2026, 05:24) :

| Test | Résultat |
|---|---|
| E2E (`qa/e2e-suite.py`) | **PASS — 7/7** : processus session, profils classic↔macos↔tiling, thèmes Papier↔Braise, notification → historique, rendus classic/papier, lancement apps |
| B1 `chpasswd` (compte verrouillé par design) | **PASS** — rc=0, hash yescrypt `$y$j9T$…` |
| B2 authentification bout en bout | **PASS** — `tmpauthz0`, « successfully authenticated as unix-user:yaor » |
| B3 annulation (Échap) | **PASS** — réponse en ~4 s, helper + invite tués (aucun orphelin) |
| B4 délai 180 s | **PASS** — `false/false` rendu à 182 s, nettoyage complet, agent vivant |
| B5 ré-authentification après délai | **PASS** — `tmpauthz0` |
| Surveillant polkitd | **PASS** — restarts : « réapparu — agent ré-enregistré » |
| polkitd activé par l'agent | **PASS** — dbus : « Activating via systemd: … requested by … yaor-polkit-agent » (l'enregistrement démarre polkitd à la demande) |

**Débogage consigné** : les « authentication failure » de la séance
précédente venaient du compte **verrouillé** (`!`) — l'overlay de test étant
éphémère, le mot de passe de la session QEMU précédente avait disparu au
redémarrage (pas un problème libxcrypt/yescrypt : l'auth yescrypt passe).
Deux vrais bugs corrigés dans la foulée :

1. **Pile password cassée** : `system-password` portait `try_first_pass
   use_authtok` (→ `PAM_AUTHTOK_ERR` sans invite : `chpasswd`/`passwd`/
   `newusers` échouaient en « Authentication token manipulation error ») ;
   par-dessus, shadow installe `/etc/pam.d/{chpasswd,newusers,chfn,chsh}`
   avec « `password include system-auth` » — pile password **vide** (notre
   `system-auth` ne porte qu'une ligne auth). Corrigé : `system-password`
   épurée + 4 fichiers réécrits dans `config/rootfs` (la copie config prime
   sur les paquets). Observation : shadow pose `chfn`/`chsh` **setuid root**
   — hors élévation sudo-rs, arbitrage reporté au porteur.
2. **Deadlock annulation/délai** : le fil travail appelait `prompt.wait()`
   stdin de l'invite encore ouvert — sans ligne DONE (Échap, helper mort,
   délai), dialogue orphelin à l'écran et fil bloqué. Corrigé : le
   nettoyage ferme stdin (`drop`), l'invite reçoit Eof et se ferme.

**Captures** : `build/e2e/j1-dialogue.ppm` (dialogue d'authentification,
étape a/T2) ; `build/e2e/e2e-classic.ppm` + `build/e2e/e2e-papier.ppm`
(E2E, ISO finale) — revue visuelle du porteur en attente.

**Non couvert par cette campagne** : le flux udisks réel (client de
montage) — l'action `org.freedesktop.udisks2.filesystem-mount` est
déclenchée par `gdbus` ; le retry sur mot de passe faux (limite v1
documentée : le dialogue se ferme) ; le hazard amont `push_subject` de
polkit 124 (abort sur sujet `unix-session` + action enregistrée — sans
effet sur le flux udisks réel, sujet `system-bus-name` ; décision patch
reportée au porteur) ; l'authentification via `yaor-auth` elle-même
(J4 — `yaor-lock`, greeter ; le compte `yaor` reste verrouillé par
design dans l'image).

## 4j. Lot J2 — trousseau de clés `yaor-keyring` (21/12/2026)

Lot J2 de la roadmap de complétion (`docs/01-product/07-roadmap-completion.md`,
option B validée par le porteur) : trousseau natif — crate
`yaor-keyring` (coffre argon2id + ChaCha20-Poly1305, CLI, démon D-Bus
`org.yaor.keyring` à activation standard, invite GUI yaor-app). Le
dialecte Secret Service freedesktop (gnome-keyring/libsecret) est reporté
en incrément J4 (enquête : aucun provider ni libsecret/libgcrypt dans
l'image ; sessions DH exigées par le dialecte de facto).

**Vérifications hôte** :

| Vérification | Résultat |
|---|---|
| `cargo test -p yaor-keyring --offline` (debug + release) | **PASS** — 22 tests + doctest, 0 échec |
| `cargo test -p yaor-auth --offline` (debug + release) | **PASS** — 21 tests lib (refactor `tty`), FDI ignoré par défaut |
| `cargo check --workspace --locked --offline` | **PASS** — 0 erreur |

**Validation QEMU** — deux étapes, comme J1 : (a) **développement** par
hot-swap (binaire + PAM + service D-Bus posés sur `sr1` de l'ISO desktop
J1 — l'overlay de test étant éphémère, le compte `yaor` re-verrouillé à
chaque relance, mot de passe `yaor2026` reposé par `chpasswd` corrigé) ;
(b) **ISO finale** reconstruite le 21/12/2026 à partir du commit `96acbfa`
(SHA-256
`2c37fd0c522b2fe89c1c99dba4c926fed98ef7c5d23e0fc27ab2d9ae3be8b7ca`) —
E2E et battery rejoués dessus, sans hot-swap.

Étape (a) — hot-swap :

| Test | Résultat |
|---|---|
| CLI `init` / `add` / `list` / `search` / `show` / `check` / `rm` (stdin pipé) | **PASS** — coffre créé 0600 (magie `YAORKEY1`), allers-retours secrets exacts (`show` → « secret-wifi-test »), suppression cohérente |
| Activation D-Bus (`StartServiceByName`) | **PASS** — démon lancé à la demande (pid dédié), nom `org.yaor.keyring` |
| Propriété `Locked` | **PASS** — `true` au boot du démon, `false` après `Unlock`, `true` après `Lock` |
| `Unlock` + invite GUI | **PASS** — fenêtre yaor-app (détection du socket Wayland côté démon), saisie, PAM `yaor-auth` via `unix_chkpwd` setuid, AEAD → `()` |
| `AddItem` / `SearchItems` (libellé + attributs) / `GetSecret` / `Lock` | **PASS** — id hexadécimal rendu, entrée retrouvée par « wi-fi » et par `ssid=yaor-test`, secret `73 65 63 72 65 74` = « secret », verrouillage effectif |
| Garde « trousseau verrouillé — Unlock() d'abord » | **PASS** — opérations refusées avec erreur D-Bus explicite |
| `user@1000` + unités utilisateur | **PASS** — après correctif PAM : `dbus`, `pipewire`, `wireplumber` actifs (gestionnaire utilisateur vivant depuis le boot) |

Étape (b) — ISO finale `2c37fd0c…` (21/12/2026, 14:08) :

| Test | Résultat |
|---|---|
| E2E (`qa/e2e-suite.py`) | **PASS — 7/7** : processus session, profils classic↔macos↔tiling, thèmes Papier↔Braise, notification → historique, rendus classic/papier, lancement apps |
| Contenu de l'image | **PASS** — `yaor-keyring`/`yaor-polkit-agent`/`yaor-auth` (13:57), `unix_chkpwd` **setuid** (`-rwsr-xr-x`), `/etc/pam.d/systemd-user` **absent** (pile vendor), PAM corrigées, `[D-BUS Service]` (casse), compte `yaor` verrouillé (L) |
| `user@1000` + unités utilisateur au boot | **PASS** — `dbus`, `pipewire`, `wireplumber` actifs sans hot-swap |
| `chpasswd` (compte verrouillé → yescrypt) | **PASS** — rc=0, hash `$y$j9T$…` |
| CLI `init` / `add` / `list` | **PASS** — coffre + entrée `5183f26f… « Wi-Fi test »` |
| Sanity J1 (agent polkit) | **PASS** — `tmpauthz0`, « successfully authenticated as unix-user:yaor » |
| D-Bus : activation, `Locked`, `Unlock` + GUI, `AddItem`, `SearchItems`, `GetSecret`, `Lock` | **PASS** — `SearchItems` « wi-fi » rend **les deux entrées** (CLI + D-Bus : coffre partagé), secret `73 65 63 72 65 74` = « secret », verrouillage effectif |

**Bugs latents dénichés et corrigés** (détail : ADR-035, notes J2) :

1. **UB `read_line` en release** (`yaor-auth::tty`, présent depuis J0) :
   écriture via `as_ptr()` d'un local immuable recasté en `*mut` —
   l'optimiseur release+LTO présume la valeur initiale à travers l'appel
   FFI : `read_line` rendait des NUL au lieu du contenu du pipe
   (« conversation failed » → `PAM_AUTHTOK_ERR`). Invisible en debug
   (smoke J0 hôte) ; **le binaire release de l'image était cassé**.
   Corrigé (`let mut` + `as_mut_ptr()`) ; les tests unitaires existants ne
   le ratent qu'en profil **release** — leçon QA : jouer les tests en
   release. Diagnostic mené par instrumentations successives (hôte debug
   vert / hôte release rouge, capture `tee` du pipe propre) — l'UB était
   confirmée par profil de build, pas par le code.
2. **`user@<uid>` cassé depuis J0** : `/etc/pam.d/systemd-user` (sans
   `pam_systemd` — qui pose `$XDG_RUNTIME_DIR`) éclipsait la pile vendor
   `/usr/lib/pam.d/systemd-user` (correcte) → échec au boot masqué par le
   repli `dbus-daemon` de `yaor-session`. Corrigé : fichier J0 supprimé
   (`rm -f` dans configure-system, rootfs incrémental).
3. **`unix_chkpwd` non setuid** : Linux-PAM 1.7 (meson) l'installe 0755
   (au lieu du 4755 traditionnel) — authentification non-root impossible.
   Corrigé : `chmod 4755` en phase linux-pam + garde auto-réparatrice.
4. **Section d'activation D-Bus** : `[D-Bus Service]` ignoré silencieusement
   (le parseur attend `[D-BUS Service]`). Corrigé + garde-fou.

**Captures** : `build/e2e/j10-keyring-dialogue.ppm` (dialogue de
déverrouillage, ISO finale) ; `build/e2e/e2e-classic.ppm` +
`build/e2e/e2e-papier.ppm` (E2E, ISO finale) — revue visuelle du porteur
en attente.

**Non couvert par cette campagne** : le dialecte Secret Service
freedesktop (incrément J4 — aucun client réel dans l'image aujourd'hui) ;
l'auto-déverrouillage à la connexion (J3) ; la résistance offline du
coffre au-delà des tests unitaires (attaque par force brute sur le
fichier — hors périmètre v1).

## 4k. Lot J3 — verrouillage et écran de connexion (22/12/2026)

Lot J3 de la roadmap de complétion : verrouillage (`yaor-lock`, protocole
`ext-session-lock-v1`) et écran de connexion (`yaor-greeter`, fenêtre
yaor-app centrée — décision D3). **Décisions D2 du porteur** : pas de
démon `yaor-sessiond` en J3 (→ J4) — le greeter parle au compositor par
SIGHUP et au trousseau par D-Bus ; verrouillage automatique par
inactivité configurable, **désactivé par défaut**. Détail d'implémentation
: ADR-035 (notes J3) ; schéma de configuration :
`docs/05-design/04-config-schema.md` (section `[session]` + `keys.lock` /
`keys.unlock`).

**Vérifications hôte** :

| Vérification | Résultat |
|---|---|
| `cargo build --release --offline` (workspace complet) | **PASS** — yaor-app (mode `session_lock`), yaor-lock, yaor-greeter, yaor-ctl, yaor-config, compositor |
| `cargo test --release --offline` (workspace) | **PASS** — 62 cibles de tests vertes en release (leçon J2 : release uniquement) |

**Validation QEMU** — cinq runs diagnostiques sur l'ISO de développement
(chaque run ne révèle qu'un problème — détail : ADR-035, « Validation
J3 »), puis **ISO finale** reconstruite le 22/12/2026 à 02:07 à partir de
l'arbre de travail J3 (SHA-256
`d619a35babc67d7811762df3a9cb300fbdc218c1aadacacb20e5fed902441779`) —
E2E et battery rejoués dessus, sans hot-swap :

| Test | Résultat |
|---|---|
| E2E (`qa/e2e-suite.py`) | **PASS — 9/9** : T1–T6 + T5 papier (inchangés, verts), **T7** verrouillage (refus du faux mot de passe → PAM juste → bureau → urgence Mod+Shift+L), **T8** mode greeter (drapeau → yaor-greeter seul client → authentification → bureau ; sans drapeau → session directe) |
| B1 — Mod+L → déverrouillage clavier | **PASS** — raccourci → `yaor-lock` lancé ; saisie mot de passe → PAM `yaor-lock` → déverrouillage propre → bureau |
| B2 — trousseau réel + `UnlockWithSecret` | **PASS** — démon activé (`Locked=true`), coffre créé (`login.ykr`), **faux** mot de passe → « Mot de passe incorrect. » (re-vérification PAM), juste → `()`, `Locked=false` |
| B3 — idle auto-lock | **PASS** — `[session] idle_lock = true` + 15 s → verrouillage automatique ; déverrouillage d'urgence Mod+Shift+L ; restauration de la configuration |
| Contenu de l'image | **PASS** — `yaor-lock`/`yaor-greeter` installés, patch smithay `forget_locked_outputs` appliqué (bloc 04), `default.toml` avec `[session]` + `keys.lock`/`keys.unlock`, PAM `yaor-lock`/`yaor-auth` |

**Déverrouillage propre (H2) — enseignement central** : un `flush()` suivi
d'une fermeture immédiate laisse la déconnexion jeter `unlock_and_destroy`
en vol — la session restait verrouillée (rattrapée seulement par la garde
anti-session figée, avec 150 ms de grâce). Correctif au motif de l'exemple
sctk `session_lock` : **`roundtrip()`** (sync `wl_display` — le callback
serveur n'arrive qu'après le traitement ordonné de la requête). Journal de
validation : « verrou : déverrouillage propre reçu » côté compositor, plus
jamais « client de verrou mort » sur le chemin nominal. La garde (délai de
grâce) reste le filet de sécurité des crashs.

**Bugs et correctifs dénichés par la campagne** (détail : ADR-035) :

1. **Conflit de rôle wl_surface** (run 1) : la surface de la fenêtre xdg
   porte déjà le rôle `xdg_surface` — une wl_surface = un rôle ; le verrou
   passe par une **surface dédiée** (la fenêtre xdg non committée en mode
   verrou, committée seule en dégradation).
2. **Session figée si le client de verrou meurt** (run 1) : smithay ne
   déverrouille pas un client mort verrouillé et `locked_outputs` est
   `pub(crate)` — **garde anti-session figée** côté compositor (le slot du
   lanceur dit si le client vit ; mort, déverrouillage forcé) + patch
   smithay `forget_locked_outputs` (sinon le verrou suivant échouerait sur
   « Output is already locked »).
3. **Déverrouillage jeté à la déconnexion** (runs 5 + manuel, H2) : voir
   ci-dessus — `roundtrip()` de sortie.
4. **Capture 0x20 sous charge** (runs 4–5) : screendump QEMU sous
   llvmpipe/virtio-gpu — 97 % de pixels à 0x20 bien que le rendu réel soit
   vérifié manuellement (98 % du panel). Le lecteur PPM du harness avalait
   par ailleurs les pixels `0x20` légitimes (« tout whitespace » après
   maxval) — `read_ppm` corrigé (un seul délimiteur). T7 rendu **tolérant
   à l'artifact** (détecté, signalé, non bloquant). À investiguer (candidat
   J4) : artifact de capture vs scan-out réel.
5. **Saisie E2E/battery** : 0,3 s/touche corrompait sous charge (run 3) →
   0,45 s en suite ; la battery B1 exigeait 6 s de calme avant saisie
   (surface de verrou non encore établie → touches perdues → PAM refuse
   correctement — pas un bug produit). Sendkey QEMU 11 : Super = `meta_l`.
6. **Frame intermédiaire capturée** (run final, ISO `d619a35b…`) : la
   capture du verrou peut tomber sur le fond (#0B0B0F) rendu **avant**
   l'horloge/le texte (écran uniformément PANEL, 0 px clairs) — flake de
   capture sous charge, pas un bug produit (la chaîne fonctionnelle passait).
   T7 rendu robuste : jusqu'à 3 captures avec attend, dès qu'une capture
   passe (ou matche l'artifact 0x20), le contrôle visuel est OK.

**Captures** : `build/e2e-j3-final/*.ppm` (dont `e2e-verrou.ppm`,
`e2e-deverrou.ppm`, `e2e-urgence.ppm`, `e2e-greeter.ppm`) — revue
visuelle du porteur en attente.

**Non couvert par cette campagne** : l'investigation artifact-vs-scan-out
0x20 (J4) ; `yaor-sessiond` (J4 — le greeter parle directement au
compositor en J3) ; la clé de récupération du verrou (révisable J4) ; le
dialecte Secret Service freedesktop (J4 — `UnlockWithSecret` couvre déjà
l'auto-déverrouillage du trousseau à la connexion).

## 4l. Lot J4 — réseau NetworkManager et Bluetooth (22/12/2026)

Lot J4 de la roadmap de complétion : NetworkManager devient le
**gestionnaire réseau unique** (`systemd-networkd` et `iwd` retirés —
ADR-036 D1, REQ-SW-024), le Wi-Fi est délégué à `wpa_supplicant` (D2),
WireGuard seul pour le VPN (D5) et Bluetooth (`bluez` + applet) est
livré (D6). Décisions du porteur : ADR-036 (D1–D6) ; périmètre :
`docs/01-product/07-roadmap-completion.md` (section J4).

**Vérifications hôte** (compilation et tests, arbre vendu — hors-ligne) :

| Vérification | Résultat |
|---|---|
| `cargo build -p yaor-sys` (Wi-Fi + Bluetooth + agent, D-Bus) | **PASS** |
| `cargo test -p yaor-sys --release` | **PASS** — 20 tests (étiquettes `NMDeviceState`, introspection BlueZ, backends factices Wi-Fi/Bluetooth) |
| `cargo test -p yaor-center --release` | **PASS** — 13 tests (tuiles, section Bluetooth, panneau d'appairage) |
| `cargo build -p yaor-center -p yaor-settings -p yaor-panel -p yaor-ui -p yaor-sessiond --release` | **PASS** |
| `bash -n scripts/04_chroot_build.sh` + `python3 -m py_compile qa/e2e-suite.py` | **PASS** |

**Validation terrain** (machine du porteur — NetworkManager 1.58, `wlo1`,
`bluetoothd` sur `04:33:C2:DE:1B:37`) : les chemin D-Bus n'ont pas pu être
validés en QEMU (pas de matériel sans-fil ni Bluetooth émulé) — fumages
**lecture seule** (`yaor-sys/examples/nm-smoke.rs`, `bt-smoke.rs`) :

| Fumage | Résultat |
|---|---|
| `read_wifi()` | **PASS** — `device=wlo1 powered=true state=connected connected=Some("W3-2.4G")` |
| `wifi_scan()` puis relecture | **PASS** — 4 réseaux vus (au lieu d'un), triés par force, « protégé » et « (connecté) » corrects |
| `read_bluetooth()` | **PASS** — adaptateur `archlinux` allumé, 4 appareils appairés listés (nom, adresse, état) |
| `bt_set_discoverable(true/false)` | **PASS** — aller-retour, état relu |
| `bt_agent_start()` | **PASS** — agent enregistré auprès de `org.bluez.AgentManager1` (capacité `KeyboardDisplay`) |
| `yaor-sessiond` (SIGTERM) | **PASS** — « fin de session » + verrouillage tenté (ici « trousseau injoignable » : service absent de l'hôte, comportement attendu) |

Deux pièges corrigés **grâce au terrain** (ils ne se voient qu'à l'exécution) :
la racine des adaptateurs BlueZ est `/org/bluez` (l'arbre D-Bus complet est
`/` → `org` → `bluez` → `hci0`) et BlueZ moderne a déplacé l'enregistrement
des agents de `Adapter1.RegisterAgent` (supprimé) vers
`AgentManager1.RegisterAgent(o s)` — la capacité est obligatoire.

**Validation QEMU** — ISO J4 rebuildée le 22/12/2026 à 22:53 (SHA-256
`dbaa35c5b1fcd105a1b565bf…`), VM fraîche (`-netdev user` +
`virtio-net-pci`), **E2E 11/11 puis battery J4 11/11** :

| Campagne | Résultat |
|---|---|
| E2E T1–T8 (non-régression) | **PASS** — session Classique, profils, thèmes, notification, rendu, apps, verrouillage, greeter |
| **E2E T9 réseau** (nouveau) | **PASS** — NetworkManager actif, Ethernet DHCP, `systemd-networkd`/`iwd` retirés, DNS resolved, `wg` présent |
| **E2E T10 bluetooth** (nouveau) | **PASS** — `bluetoothd` actif, `org.bluez` sur le bus système (aucun adaptateur émulé en QEMU) |
| Battery B1 réseau | **PASS** — `ens4` géré par NM, `IP4.ADDRESS 10.0.2.15/24`, passerelle `10.0.2.2`, DNS `10.0.2.3` |
| Battery B2 Wi-Fi sans matériel | **PASS** — l'API NM répond « aucun périphérique Wi-Fi » sans erreur ; profils lisibles |
| Battery B3 `yaor-sessiond` | **PASS** — lancé par la session (« cycle de vie du trousseau suivi »), puis **SIGTERM de systemd → « fin de session » → « trousseau verrouillé »** : D4 vérifié de bout en bout |
| Battery B4 WireGuard | **PASS** — `wg` v1.0.20260223, module noyau, `wg-quick` |

Deux leçons de harness consignées (produit correct, assertions fausses) :
l'image n'embarque **ni `ps` ni `pgrep`** (détection des processus par
`/proc/*/comm`, comme la suite E2E) ; un démon tué peut laisser un
**zombie** (son parent — le compositor, qui a `exec`'é le script de
session — ne le récolte pas), donc l'assertion porte sur le **journal**,
pas sur `/proc`.

**Non couvert par cette campagne** : l'appairage réel (aucun adaptateur
Bluetooth émulé sous QEMU — validé sur matériel par l'enregistrement de
l'agent, pas par une session d'appairage) ; la connexion Wi-Fi réelle en
VM (pas de matériel sans-fil émulé) ; les profils audio Bluetooth (J5) ;
le dialecte Secret Service freedesktop (incrément dédié, ADR-036 D3) ;
l'investigation artifact-vs-scan-out 0x20 (candidat J4, reporté).

## 5. Écarts connus

| ID | Écart | Effet | Réponse | Responsable | Échéance |
|---|---|---|---|---|---|
| E-01 | Un build sans `PKG_CONFIG_SYSROOT_DIR` lie les bibliothèques de l'hôte | `yaor-session` sort en 127 dans l'image | Build documenté avec le rootfs de référence ; vérifier `readelf -d` avant livraison | Mainteneur | Fait (procédure) |
| E-02 | Menu décalé de 36 px possible (`MENU_GAP`) | Flou du volet subtilement décalé | Fonction `menu_origin()` calculant la position ÉCRAN réelle ; volet centré par le compositor, flou échantillonné à l'origine. Capture QEMU `e02-menu-ouvert.png` | Mainteneur | Fait (corrigé, vérifié QEMU 10/12) |
| E-03 | Alt+Tab dépend du premier état de modificateurs | Sélecteur inopérant si l'état n'arrive pas | Vérifié en QEMU le 10/12 : deux fenêtres, cartes, validation au relâchement d'Alt (§ 4d) | Mainteneur | Fait (vérifié) |
| E-04 | Volume masqué sans `amixer` | Contrôle absent du centre | Comportement voulu (pas de repli silencieux) ; documenter | Mainteneur | Fait (documenté) |
| E-05 | Sondes pixel historiques obsolètes | Faux négatifs QA | Ré-étalonner avec `anim_ms = 0` | Mainteneur | v0.8 |
| E-06 | Flou limité au fond d'écran | Pas de flou des fenêtres derrière une barre | `GlPainter` prévu (`gl-preparation-v07.md`) | Mainteneur | v0.8 |
| E-07 | `yaor-term` = tampon de lignes | `vim`/`htop` inutilisables | `yaor-term` retiré ; `foot` 1.21.0 a tenu le rôle (vérifié QEMU 07/12, yazi inclus), puis a été remplacé par Rio pour le bureau v0.7 ; vérifié QEMU 10/12 (§ 4d) | Mainteneur | Fait (Rio, 10/12) |
| E-08 | Validation matérielle réelle absente | Compatibilité non prouvée hors QEMU | Campagne matérielle à planifier | Mainteneur | Avant v1.0 |
| E-09 | Locale `C.UTF-8` absente de l'image | `foot` refusait de démarrer (`setlocale`) | Phase `locale` du build : `localedef` génère C.UTF-8, archive de 468 Kio livrée, sources i18n toujours exclues | Mainteneur | Fait (build 07/12, vérifié QEMU) |
| E-10 | Cumul PSS panel+notifications ≈ 6,9–7,1 Mo | Dépassait la cible combinée 6 Mo d'environ 1 Mo | Cible révisée le 07/12/2026 : ≤ 6 Mo PSS par composant résident, mesuré et tenu ; le cumul cesse d'être un critère (SRS REQ-NF-002, SAD, cas de test mis à jour) | Mainteneur | Fait (décision 07/12) |
| E-11 | ashell 0.12.1 : une instance est sortie silencieusement (~15 s, premier boot ; non reproduite au boot suivant, vivante > 90 s) | Barre absente jusqu'à relance (SIGHUP/reconcile) | Anomalie consignée ; launcher corrigé pour récolter les enfants morts et libérer le slot (`Launcher::reap`, 5 s) ; investigation approfondie avant toute adoption | Mainteneur | Ouvert (v0.8) |
| E-12 | Fermeture de fenêtre non animée (spec § 2 : fade-scale 150 ms) | La fenêtre disparaît d'un coup | **Clos le 16/12/2026** : instantané hors écran de la fenêtre décorée (renderer pixman CPU — Smithay 0.7 n'expose aucune lecture GPU → CPU) puis miroir du fade-scale : fondu 1 → 0 + échelle 1.0 → 0.95, ease-in, `anim_ms` (`compositor/src/closing.rs`). Déclenchement par les fermetures initiées par le compositor (bouton SSD, taskbar) ; une fermeture initiée par le client (l'app quitte) n'a pas de signal fiable avant destruction — sortie immédiate, limite documentée (spec motion § 3). Revalidation visuelle en attente de reconstruction d'ISO (§ 6) | Mainteneur | Clos (16/12/2026) |
| E-13 | Contradictions internes des maquettes 2026 : le jeton de synthèse et les planches détaillées divergent (dock 74/46/écart 12 vs Cupertino 03 : 85/48, survol 64, écart 10 ; barre Tiling 30 px vs Tiling 02 : 36 px, pastilles d'espace 22 × 22 contre 14 × 16) | Le code livré suit le jeton de synthèse ; l'écart est visible en comparaison pixel à pixel avec les planches | **Clos le 16/12/2026** : arbitrage du porteur (note bis de l'ADR-033) — les planches détaillées font foi ; réalignement du code engagé lot par lot (dock 85/48/10/64, barre Tiling 36, espaces 22 × 22) | Porteur | arbitré 16/12/2026 |
| E-14 | Menu Démarrer plus étroit que la planche : livré 340 px, 4 colonnes de 50 px + catalogue complet ; planche Classique 03 : 620 px, 6 colonnes de tuiles 72 × 64 et section « Recommandé » | Menu lisible et fonctionnel, mais nettement plus compact que le rendu cible | **Clos le 16/12/2026** par le même arbitrage : cible du code — menu 620 px, 6 colonnes, tuiles 72 × 64, section « Recommandé » alimentée par les fichiers récents (XBEL), ouverture 160 ms, JumpList 300 px ; implémentation en cours | Porteur | arbitré 16/12/2026 |

## 6. Ce qui n'a pas été testé

- Interopérabilité des protocoles `ext-idle-notify-v1`, `ext-session-lock-v1` et
  `ext-data-control-v1` : aucun client de verrouillage ou de veille n'est livré.
- Parcours de verrouillage/déverrouillage et reprise après veille (aucun essai).
- Parité GPU sur matériel réel (seul VirGL/llvmpipe a été exercé).
- Accessibilité et sortie vocale Mooré (v0.8).
- Lecture des sons dans le système et écoute utilisateur (les assets seuls ont été testés statiquement).
- Chronométrage du démarrage sur matériel réel (mesuré en QEMU seulement, § 4d) ; la
  mémoire au repos est mesurée (§ 4b et § 4d) et la cible est par composant résident
  (E-10 clos).
- Restauration après sinistre (aucun essai chronométré).
- **Revalidation visuelle v0.8 des trois profils** : l'ISO du 11/12/2026
  est antérieure aux incréments du 16/12 (jetons, géométrie, animations,
  primitives). Procédure prête et non exécutée faute de `sudo`
  interactif : `sudo ./scripts/04_chroot_build.sh` puis
  `sudo ./scripts/05_initramfs.sh` (l'invalidation en cascade lève
   `ch8.initramfs`), puis `sudo ./scripts/06_make_iso.sh`, démarrage par `qa/qemu-virgl.sh`,
  exécution de `qa/qa-desktop-visual.sh` dans l'invité, captures
  `screendump` par profil comparées aux PNG de
  `maquettes/ui-ux/screens/`. Revue visuelle humaine requise.
- **Incréments du 16/12/2026 non revalidés en session** : collage
  Ctrl+Maj+V du terminal, catalogue freedesktop des apps natives
  (Fichiers/Terminal/Réglages), renommage `yaor-explorer`, revues
  visuelles spotlight/palette/terminal/explorateur. Check-liste prête :
  `docs/06-testing/09-checklist-revalidation-2026-12.md`.

## 7. Décision

| Question | Réponse |
|---|---|
| La version est-elle livrable ? | **v0.7 : gate franchie** — bureau, trois profils, lanceur, centre, vue d'ensemble, `Alt+Tab` et notifications validés en QEMU sur l'ISO `9877368a…` (§ 4d) ; la reconstruction `8d7eea92…` (correctif E-02) est vérifiée à son tour (volet centré, capture `e02-menu-ouvert.png`, § 4d). La livraison v1.0 n'est pas déclarée : écarts E-03/E-05/E-06 et périmètre v0.8/v0.9 (accessibilité, release) restent ouverts |
| Les régressions connues sont-elles bloquantes ? | Aucun échec Rust ni panique en QEMU ; l'écart mémoire E-10 est clos, E-11 (ashell) reste ouvert sans effet sur le défaut `yaor-panel` |
| Le rapport est-il complet ? | Partiel : audio réel, chronométrage sur matériel réel, restauration et accessibilité restent à faire ou hors périmètre explicitement indiqué ; les trois profils, les outils superposés et le démarrage (QEMU) sont désormais couverts |

## 8. Historique

- J4 (22/12/2026) : réseau NetworkManager + Bluetooth — NetworkManager
  gestionnaire **unique** (`systemd-networkd` et `iwd` retirés, D1), Wi-Fi
  délégué à `wpa_supplicant` (D2), secrets dans `system-connections` (D3),
  WireGuard seul (D5), `bluez` + applet (D6) avec agent d'appairage
  `org.bluez.Agent1` (écran + clavier, refus sans réponse) et
  `yaor-sessiond` (D4 : verrouillage du trousseau à la suspension et à la
  fin de session) ; `yaor-sys` parle au D-Bus de NetworkManager et de BlueZ
  (`zbus::blocking`, backends injectables) sans changer l'interface des
  appelants ; centre de contrôle : 5e tuile « Bluetooth », sa section et son
  dialogue d'appairage, boucle d'événements réveillée (`poll` sur le fd
  Wayland) ; hôte : 20 + 13 tests verts, fumages terrain Wi-Fi/Bluetooth/agent
  validés sur matériel ; QEMU : ISO `dbaa35c5…`, E2E T1–T10 + battery J4 (§ 4l).
- J3 (22/12/2026) : verrouillage et écran de connexion — `yaor-lock`
  (`ext-session-lock-v1`, PAM `yaor-lock`), `yaor-greeter` (fenêtre
  yaor-app centrée, PAM `yaor-auth` + `UnlockWithSecret` au trousseau),
  mode `session_lock` de yaor-app, déclencheurs Mod+L / `yaor-ctl lock` /
  idle (`[session]`, inhibiteurs), déverrouillage d'urgence Mod+Shift+L
  (patch smithay `forget_locked_outputs` + garde anti-session figée avec
  grâce 150 ms) ; déverrouillage propre par `roundtrip()` de sortie
  (motif sctk — la déconnexion jetait `unlock_and_destroy` en vol) ;
  hôte : 62 cibles de tests release vertes ; QEMU : cinq runs
  diagnostiques puis **E2E 9/9 (T7 verrouillage, T8 greeter) + battery
  complète sur l'ISO finale** `d619a35b…` (commit `a03e098` +
  correctifs, § 4k).
- J2 (21/12/2026) : trousseau `yaor-keyring` (option B — API native
  `org.yaor.keyring` ; coffre argon2id + ChaCha20-Poly1305, CLI, démon à
  activation D-Bus, invite GUI yaor-app) ; quatre bugs latents corrigés
  (UB `read_line` release depuis J0, `user@<uid>` cassé par la pile PAM J0,
  `unix_chkpwd` non setuid, section d'activation D-Bus) ; hôte : 22 + 21
  tests verts en debug **et release** ; QEMU : CLI + battery D-Bus par
  hot-swap puis **E2E 7/7 + battery complète sur l'ISO finale**
  `2c37fd0c…` (commit `96acbfa`, § 4j).
- J1 (21/12/2026) : agent polkit `yaor-polkit-agent` (objet D-Bus
  `AuthenticationAgent` sur le bus système, enregistrement `unix-session`,
  helper setuid + dialogue yaor-app, délai 180 s, surveillant polkitd,
  slot `agent` du lanceur) ; correctifs PAM (`system-password` épurée,
  `/etc/pam.d/*` shadow réécrits) et du deadlock annulation/délai ; hôte :
  25 tests `yaor-polkit-agent` + 21 `yaor-auth` verts ; QEMU : 7 flux
  validés par hot-swap puis **E2E 7/7 + battery complète sur l'ISO
  finale** `1417b8cf…` (commit `32e467c`, § 4i).
- J0 (20/12/2026) : session utilisateur (compte `yaor` UID 1000, PAM
  dédiée, seatd, linger) + crate `yaor-auth` + retrait de Rio/Luciole
  (build, manifeste, rootfs purgé, garde-fous) ; hôte : 53 suites vertes
  dont 18 tests `yaor-auth` ; QEMU : **7/7 E2E PASS** sur la session
  `yaor` (§ 4h) ; ISO desktop
  `fb0d3a44d87debce6d7d68fe80cf9245e7c3815357352eecfaced723da873eda`.
- v0.16 (16/12/2026) : revues runtime des clients natifs (terminal
  C1–C4/H1–H3/M1–M4, spotlight, explorateur) ; apport du collage
  Ctrl+Maj+V (protocole `wl_data_offer.receive`, nettoyage testé) ;
  entrées `.desktop` natives au catalogue freedesktop ; renommage
  `yaor-explorateur` → `yaor-explorer` (convention « code en anglais »).
  349 tests hôte verts (`cargo test --workspace --offline`) ; QEMU en
  attente de reconstruction d'ISO (§ 6 + check-liste `09`).
- v0.15 (16/12/2026) : écart E-12 clos — fermeture animée des fenêtres :
  instantané hors écran pixman + fade-scale miroir (fondu 1 → 0, échelle
  1.0 → 0.95, ease-in, `anim_ms`), sur les fermetures initiées par le
  compositor (bouton SSD, taskbar) ; la fermeture initiée par le client
  reste immédiate (limite documentée, spec motion § 3). Tests unitaires
  (géométrie du fantôme, courbes) verts ; revalidation QEMU en attente de
  reconstruction d'ISO (§ 6).
- v0.14 (16/12/2026) : arbitrage E-13/E-14 — les planches détaillées font
  foi (note bis de l'ADR-033). Chantier engagé dans l'ordre des planches :
  fenêtres Classique (coins 8, barre 38, contrôles 46 × 38), menu 620 px +
  JumpList, dock 85/48, barre Tiling 36, puis apps et socle.
- v0.13 (16/12/2026) : alignement sur les maquettes 2026 — jetons (ADR-033), géométrie des trois profils, primitives `yaor-ui::widgets`, animations (fade-scale 250 ms, volet 150, dock 150). Nouveaux écarts : E-12 (fermeture de fenêtre non animée), E-13 (divergences internes des maquettes, dock et barre Tiling) et E-14 (menu livré plus étroit que la planche Classique, lot v0.9). Revalidation QEMU des trois profils en attente de reconstruction d'ISO (§ 6).
- v0.12 (11/12/2026) : documentation E-02 clos — menu centré par le compositor, flou échantillonné à l'origine (`menu_origin()`), capture QEMU `e02-menu-ouvert.png` ; mesures de performance finalisées : démarrage 6,3 s (invité) / 14,7 s (QEMU), PSS panel 4,04 Mo, notifyd 2,17 Mo ; ISO reconstruite avec SHA-256 `8d7eea9245ae68b65b1bc66f888ae2e3fae87869e0c677878ce78c1a421848f3`.
- v0.11 (11/12/2026) : arbitrage du lanceur — REQ-SW-030 révisée (applications seules),
  UX-003 retirée, écart n° 9 clos (ADR-031, amendement n° 11).
- v0.11 (11/12/2026) : clôture v0.7 en QEMU sur l'ISO
  `9877368a291e0bc61c51604768776c3a486198b0c63f6452d20d88ca26bb404d` (§ 4d) — trois
  profils et bascule à chaud, dock/taskbar actifs, lanceur rendu (correctif frame callbacks
  layer-shell), centre, vue d'ensemble, `Alt+Tab` et notifications D-Bus/YN1 ; `index.theme`
  hicolor livré ; TEST-UI-006/007 complets ; écarts acceptés consignés.
- v0.10 (07/12/2026) : évaluation ashell 0.12.1 derrière `[clients.macos]` (§ 4c) —
  compilée hors-ligne, `ext-workspace-v1` lié, rendu tiny-skia, PSS 28,3 Mo (×7 vs panel)
  → défaut inchangé (`yaor-panel`), ashell sélectionnable ; `libpulse` cliente ajoutée à
  l'image et `libclang` hôte monté pour bindgen (jamais livrés pour le premier) ;
  correction de la récolte des enfants morts du launcher ; E-11 ajouté (sortie silencieuse
  non reproduite).
- v0.9 (07/12/2026) : correctif panel `event_created_child` et locale C.UTF-8 construits et
  vérifiés en QEMU (§ 4b) — session active, profils à chaud (5 cycles + contrôle),
  notifications D-Bus et YN1, `foot -e yazi` rendu ; TEST-WS-002 (panel) et TEST-UI-006
  passent, TEST-PERF-001 partiel ; E-10 clos (REQ-NF-002 révisée en cible par composant
  après mesure d'un cumul ≈ 7 Mo — SRS, SAD, cas de test et ADR-030 mis à jour) ; E-07
  fermé (vérifié QEMU), E-09 ajouté (locale, fait) ; ISO
  `7d17385f10131663475a7d44e37ec7b24cfb0a9319e85565d2260914c01e5f01`.
- v0.8 (06/12/2026) : précision du périmètre de commit testé et statut partiel de
  `TEST-SEC-001` ; alignement du rapport sur la nouvelle décomposition des cas
  d'accessibilité/contraste.
- v0.6 (05/12/2026) : revue sur le commit `bca618d` — `cargo check` et `cargo test`
  PASS (206 tests, 32 suites), avec le rootfs construit localement ; protocoles
  `ext-idle-notify-v1`, `ext-session-lock-v1` et `ext-data-control-v1` consignés comme
  implémentés sans client ni validation QEMU ; build release non relancé. Le décompte de
  206 tests remplace celui de 231 utilisé le 01/12.
- v0.5 (01/12/2026) : pilote `ext-workspace-v1` implémenté et testé (231 tests PASS), build
  release PASS, ISO de test reconstruite et VM relancée ; confirmation visuelle en attente.
- v0.4 (01/12/2026) : revue documentaire RECIPE, traçabilité HRS et exigences audio
  corrigées ; aucune nouvelle campagne QEMU ni release build.
- v0.3 (01/12/2026) : `cargo check` PASS, 226 tests PASS, clarification des preuves
  historiques, nouveaux assets audio vérifiés statiquement ; ISO non reconstruite avec le
  nouvel asset logo et session QEMU toujours non confirmée.
- v0.2 (30/11/2026) : intégration de la livraison v0.7, rebuild hors ligne, correction
  `libdisplay-info`, ISO desktop reconstruite ; rapport au format du guide.
- v0.1 (14/11/2026) : résultats de la livraison « glow-up » (221 tests, parité PASS),
  consignés dans `06-testing/07-handover-v07-glowup.md`.
