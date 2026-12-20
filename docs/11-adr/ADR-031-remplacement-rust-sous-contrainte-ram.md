# ADR-031 — Remplacement maximal des clients, en Rust, sous contrainte de RAM

- **Statut** : Accepté
- **Date** : 02/12/2026
- **Décideurs** : porteur du projet, mainteneur
- **Complète** : ADR-030 (bureau complet par réutilisation)
- **Amendements** : 06/12/2026 (yazi), 07/12/2026 (outils de build), 08/12/2026 (Rio,
  Luciole), 10/12/2026 (arbitrage lanceur, calcul et `> commande` retirés),
  20/12/2026 (retrait de Rio et Luciole — rôles `terminal`/`files` tenus par
  `yaor-terminal`/`yaor-explorer`, cf. décision 12)

## Contexte

ADR-030 a retenu le compositor YAOR et la réutilisation de clients open source, avec
deux remplacements effectifs : `yaor-launcher` → fuzzel, `yaor-term` → foot. Le porteur
demande d'aller au bout de la démarche : **remplacer le maximum de composants YAOR par
des clients, de préférence écrits en Rust**, pour atteindre une complétude comparable à
GNOME **sans** dépasser une empreinte mémoire minimale.

Ces deux exigences se contredisent partiellement et il faut le dire clairement :

- Les barres Rust disponibles aujourd'hui sont bâties sur **GTK4** (ironbar, wayle) ou sur
  **iced/wgpu** (ashell). Une barre GTK4 mesure couramment 60–120 Mio de RSS ; le
  `yaor-panel` actuel est un client `wl_shm` sans boîte à outils, donc structurellement
  plus léger (ordre de 10–20 Mio).
- « Aussi complet que GNOME » ne veut pas dire « une barre » : cela veut dire barre,
  notifications et centre, verrouillage de session, portails, capture d'écran,
  presse-papiers, réglages, gestionnaire de fichiers, visionneuse, terminal, lanceur.

Conséquence : **remplacer un composant déjà léger par un client plus lourd n'est un gain
que s'il apporte une fonction qui manque.** La règle appliquée ici est donc :

> On remplace quand le client tiers apporte une fonction absente ou une qualité
> supérieure **et** que sa mesure PSS reste sous le budget du profil ; on garde le
> composant YAOR quand il est déjà le plus léger à fonction égale.

## Inventaire vérifié (GitHub, 2026-12-02)

| Besoin | Candidat | Langage | Licence | Étoiles | Dernière version | Verdict |
|---|---|---|---|---|---|---|
| Barre | ironbar | Rust/GTK4 | MIT | 1 534 | v0.19.1 (2026-09-20) | **Écarté** : workspaces seulement via IPC sway/Hyprland/niri, aucun backend `ext-workspace-v1` ni foreign-toplevel générique → indicateurs morts sur YAOR |
| Barre | ashell | Rust/iced+wgpu | GPL-3.0 | 1 180 | 0.12.1 (2026-11-16) | **Candidat** : dépend de `wayland-protocols` *staging* (`ext-workspace-v1`) + `wayland-protocols-wlr` (foreign-toplevel) → compatible YAOR ; mais wgpu (llvmpipe en QEMU) et dépendance **git** `iced_layershell` à vendre |
| Barre + shell | wayle | Rust/GTK4 (relm4) | MIT | 1 030 | v0.7.1 (2026-11-02) | **Candidat à vérifier** : shell complet (barre, notifications, OSD, fond) ; backend workspace à confirmer avant toute adoption |
| Lanceur | anyrun | Rust/GTK4 | GPL-3.0 | 1 325 | v26.10.0 (2026-10-20) | **Candidat** : plugins (applications, calcul, symboles, traduction) → comble le calcul et la recherche perdus avec `yaor-launcher` ; plus lourd que fuzzel |
| Lanceur | walker | Rust/GTK4 | GPL-3.0 | 3 112 | v2.17.2 (2026-10-08) | **Candidat** : le plus actif ; exige le démon `elephant` (Protobuf) — deux processus |
| Notifications | noti | Rust | GPL-3.0 | 55 | aucune release | **Écarté** : trop jeune, aucune release, aucun historique |
| Notifications | mako | C | MIT | — | 1.11.0 | **Déjà dans l'image** comme alternative ; `yaor-notifyd` reste défaut (historique `yaor_notify`) |
| Notifications | swaync | Vala/GTK4 | MIT | 1 334 (SwayOSD) | 0.12.7 | **Écarté** : json-glib + libadwaita + vala + blueprint-compiler |
| Fichiers | strata | Rust/GTK4 | MIT | 1 740 | v1.2.2 (2026-11-24) | **Écarté** : tire gstreamer, poppler-rs, sourceview5, ashpd, resvg, ureq — des dizaines de Mio de dépendances pour un explorateur |
| Fichiers | flux | Rust/GTK4 | — | 57 | v0.8.0 | **Écarté** : trop jeune, licence à clarifier |
| Fichiers | yazi | Rust/TUI | MIT | 43 932 | v26.9.1 (2026-09-01) | **Retenu le 06/12/2026**, puis **remplacé par Luciole le 08/12/2026** : gestionnaire complet, mais TUI lancé dans un terminal ; Luciole offre la même fonction en client graphique natif |
| Terminal | foot | C | MIT | — | 1.21.0 | **Retenu le 06/12/2026**, puis **remplacé par Rio le 08/12/2026** : émulateur VT complet, mais sans rendu GPU ni split ; Rio est retenu sous la même contrainte de toolchain |
| Verrouillage | — | Rust | — | — | — | **Aucun candidat mature** → implémenter `ext-session-lock-v1` dans le compositor, ou adopter gtklock (C, GTK4) |
| Portails | xdg-desktop-portal + `-wlr` | C | LGPL | — | — | **Manquant dans l'image** — bloquant pour les applications Flatpak, la capture d'écran et les sélecteurs de fichiers |
| Visionneuse | loupe | Rust/GTK4 | GPL-3.0 | — | — | **Candidat** (Rust, GNOME) ; exige libadwaita |
| Audio | pwvucontrol | Rust/GTK4 | GPL-3.0 | — | — | **Candidat** : remplace l'absence de mixeur graphique |

## Décisions

1. **Aucun composant YAOR n'est retiré sur la seule base d'un nom ou d'une promesse.**
   Chaque remplacement passe par : présence du protocole requis côté compositor →
   compilation hors-ligne → mesure PSS/RSS dans les trois profils → validation visuelle.
2. **Les barres Rust sont évaluées en concurrence loyale**, derrière `[clients] bar`,
   sans retirer `yaor-panel` avant mesure. Le défaut reste `yaor-panel` tant que la
   mesure ne démontre pas un gain ou une parité de fonction à empreinte acceptable.
3. **ashell est le premier candidat barre** : c'est le seul dont la documentation et le
   `Cargo.toml` montrent un backend `ext-workspace-v1` générique, donc le seul qui ne
   dépend pas d'un IPC de compositeur étranger.
4. **wayle** est évalué en second : pile GTK4 déjà présente (donc pas de nouvelle
   dépendance système), licence MIT, mais backend workspace à prouver.
5. **anyrun** est retenu comme alternative `launcher` (plugins calcul/symboles) sans
   retirer fuzzel : fuzzel reste le défaut pour son empreinte.
6. **Pas de remplacement pour** : notifications (`yaor-notifyd`), dock, sélecteur,
   réglages, centre — aucun candidat Rust n'égale la fonction à empreinte inférieure.
7. **La complétude passe par les manques, pas par les doublons** : portails, verrouillage,
   inactivité, capture d'écran, presse-papiers. Ces briques n'existent pas dans YAOR ;
   les ajouter est un gain net, quel que soit le langage.
8. **Gestionnaire de fichiers → yazi** (amendement du 06/12/2026) : `yaor-files` est
   retiré et remplacé par **yazi** (MIT, Rust, rôle `files` de `[clients]`). C'est un
   client terminal, lancé par le panel dans le client `terminal` (`foot -e yazi`) : le
   coût d'un second toolkit graphique est évité, et yazi apporte une fonction absente
   (aperçu, renommage en masse, archives, recherche) à empreinte inférieure à un
   explorateur GTK4. Les dépendances cargo, dont un fork `ratatui` épinglé, sont vendues
   par `01_download.sh` (remplacement des sources **git** inclus) et compilées hors-ligne
   par `phase_yazi` (vérifié le 07/12/2026 : `yazi --version` → 26.9.1 dans le rootfs).
   Détail de build : yazi lie jemalloc ; le `build.rs` de `tikv-jemalloc-sys` lance
   « sh configure » avec un `current_dir` imposé par Rust, sans mettre `PWD` à jour, et le
   bash 5.3 du chroot (qui embarque son propre `getcwd`) échoue alors sur ce montage
   `--bind`. `phase_jemalloc` préconstruit donc jemalloc 5.3.1 avec le préfixe attendu et
   `JEMALLOC_OVERRIDE` fait sauter ce configure ; l'artefact reste sous `/build/work` et
   n'entre pas dans l'image.

11. **Arbitrage du lanceur — calcul et `> commande` retirés** (amendement du 10/12/2026) :
    REQ-SW-030 exigeait un lanceur couvrant applications, calcul et syntaxe `> commande`,
    héritage de l'ancien `yaor-launcher`. `fuzzel`, retenu comme défaut, ne fournit ni
    l'un ni l'autre, et le candidat à plugins (`anyrun`, GTK4) n'a jamais été construit ni
    mesuré. L'écart est tranché par **révision de l'exigence** plutôt que par adoption :
    (a) aucun test utilisateur réel n'a démontré le besoin (UX-003 n'a jamais été jouée) ;
    (b) un lanceur à plugins ajoute un toolkit et des processus dont l'empreinte PSS
    n'est pas mesurée, au risque de violer la règle des +5 % sans gain démontré ;
    (c) le calcul et l'exécution de commande restent accessibles par le terminal Rio
    (toujours en taskbar/dock). REQ-SW-030 est révisée en conséquence, UX-003 est retirée
    du plan de tests et l'écart n° 9 de `99-review.md` est clos. `anyrun` reste l'option
    `launcher` de `[clients]` (décision 5 inchangée) : si le besoin réapparaît, il passe
    par le circuit complet (build hors-ligne → mesure PSS → validation visuelle) avant
    toute adoption par défaut.

9. **Outils de build ajoutés par les clients** (07/12/2026) : deux dépendances strictement
   nécessaires à la construction, jamais installées comme composants du bureau.
   **scdoc** 1.11.2 (MIT, C sans dépendance) est exigé au configure par fuzzel 1.15.0, qui
   construit ses pages de manuel sans option pour les désactiver. **foot** 1.21.0 est
   construit avec `-Dterminfo=disabled` : ncurses 6.6 refuse la ligne `tic -e` de sa cible
   meson et la sortie compilée n'est plus au chemin annoncé, ce qui fait échouer
   `ninja install` ; l'entrée `foot`/`foot-direct` est donc compilée juste après
   l'installation par le même `tic`, sans `-e`.

10. **Terminal → Rio, gestionnaire de fichiers → Luciole** (amendement du 08/12/2026) :
    `foot` et `yazi` cèdent leurs rôles par défaut. **Rio 0.5.20** (MIT, Rust, rôle
    `terminal`) est retenu pour son émulateur GPU complet (scrollback, split, sixel,
    truecolor) et son option `-e` compatible avec le lanceur ; il exige Rust ≥ 1.96.1,
    couvert par la toolchain de l'hôte (1.99). Réserves mesurées le 08/12/2026 : le
    cœur `wgpu` reste lié (dépendance non optionnelle de rioterm 0.5.20 — la fonction
    `wgpu` n'ajoute que les filtres librashader, non activés) et quelques crates X11
    (x11rb, x11-dl) demeurent compilées via les défauts de `rio-backend`, sans backend
    X11 actif. **Luciole 1.0.0** (MIT, C++23/Wayland,
    rôle `files`) remplace `yazi` : client graphique natif (aperçu, archives, recherche,
    ACL), lancé **directement** par le panel sans terminal intermédiaire. Build :
    `phase_rio` (cargo vendorisé, Wayland seul) et `phase_luciole` (Meson, GCC 16.2 du
    chroot) ; sources nouvellement épinglées `libattr`, `libacl`, `libarchive`,
    `tomlplusplus`, `nlohmann_json`, `stb` et `librsvg2` 2.56.4 (la 2.40.23 de GTK
    n'est qu'un sous-projet, sans `.pc` ni API moderne). La compilation hors-ligne
    depuis les arbres vendus a été vérifiée sur l'hôte le 08/12/2026 (binaires
    produits, `--version` OK) ; la mesure PSS de Luciole et de Rio en QEMU reste à
    rejouer avant de les déclarer « adoptés » au sens de la règle des +5 %.

12. **Retrait de Rio et Luciole** (amendement du 20/12/2026) : les deux clients sont
    retirés du dépôt, du build, de la configuration et des tests. Les rôles `terminal`
    et `files` sont tenus exclusivement par les clients natifs YAOR `yaor-terminal` et
    `yaor-explorer` (ADR-034) ; `rio`/`luciole` ne restent même plus en surcharge
    documentée. Sont également retirées du manifeste et du build les dépendances qui
    n'existaient que pour eux : `libattr`, `libacl`, `libarchive`, `tomlplusplus`,
    `nlohmann_json`, `stb`, `librsvg2` 2.56.4 système (le loader SVG de gdk-pixbuf
    sort de l'image ; GTK4 conserve son sous-projet 2.40.23) et l'outil de build
    `glslang`. La règle « pas de double fournisseur » et la contrainte de RAM restent
    valables ; les clients tiers survivants (`fuzzel`, `mako` en option, `ashell`
    sélectionnable) sont inchangés. La purge du rootfs incrémental et un garde-fou
    de non-régression (`phase_yaor_components`) complètent le retrait.

## Budget et mesure

- Mesure : PSS (`smem -P`), RSS, et nombre de processus, après 60 s d'inactivité, dans
  chaque profil, sur la même image QEMU (VirGL).
- Un client tiers n'est adopté par défaut que s'il **n'augmente pas** le PSS total du
  profil de plus de 5 % **et** apporte une fonction absente ; sinon il reste sélectionnable
  par `[clients]` sans être le défaut.
- La mesure est consignée dans `docs/06-testing/03-test-report.md` avec la version exacte des
  binaires.

## État d'avancement (vérifiable)

| Élément | État | Preuve |
|---|---|---|
| `ext-idle-notify-v1` exposé | **Fait** | `IdleNotifierState` dans `state.rs`, `delegate_idle_notify!`, `notify_activity` sur chaque entrée, inhibition synchronisée avec `idle-inhibit-v1` ; `cargo check -p yaor-compositor` |
| `ext-session-lock-v1` | **Fait côté compositor** | `SessionLockManagerState` + rendu plein écran des surfaces de verrou sur fond noir, entrées routées vers le verrou ; aucun client de verrou n'est encore livré (swaylock/gtklock à évaluer) |
| `ext-data-control-v1` | **Fait** | `DataControlState` + `delegate_ext_data_control!` : gestionnaires de presse-papiers (ADR-032) |
| `ext-image-copy-capture-v1` / screencopy | **À faire** | Aucun module Smithay ; requis par les portails (capture, partage d'écran) |
| `text-input-v3` / `input-method-v2` | **À faire** | Smithay fournit `text_input` et `input_method` ; conditionne l'IME des clients du rôle `terminal` (`yaor-terminal`) |
| `xdg-desktop-portal` + backend | **À faire** | Absent de l'image ; bloque Flatpak et sélecteurs de fichiers |
| Barre alternative (ashell/wayle) | **ashell mesurée : non adoptée par défaut** | ashell 0.12.1 compilée hors-ligne (vendoring 937 Mio incluant iced_layershell/softbuffer/hyprland git) et exécutée en QEMU derrière `[clients.macos] bar = "ashell"` : surfaces layer-shell mappées, `ext-workspace-v1` lié (client générique confirmé), rendu tiny-skia (wgpu sans Vulkan sur virtio, repli logiciel assumé). **PSS 28,3 Mio vs `yaor-panel` 3,7–3,9 Mio (×7)** → dépasse la règle des +5 %, `yaor-panel` reste le défaut ; ashell reste sélectionnable par `[clients]`. Coûts enregistrés : bibliothèque cliente `libpulse` ajoutée à l'image (phase `pulseaudio`, daemon désactivé, ≈ 1 Mio) et `libclang` hôte monté en lecture seule pour bindgen (outil de build, jamais livré — patron ADR-019). Anomalie : une instance du premier boot est sortie silencieusement (~15 s, non reproduite au boot suivant) ; le launcher ne récoltait pas les enfants morts (corrigé : `Launcher::reap` périodique). wayle (GTK4, couramment 60–120 Mio) n'est plus candidat crédible au défaut : écart mémoire supérieur au candidat déjà mesuré |
| Gestionnaire de fichiers (Luciole) | **Retiré le 20/12/2026** (décision 12 — rôle tenu par `yaor-explorer`, ADR-034 ; dépendances dédiées démantelées) | Historique — `phase_luciole` + `phase_libattr`/`phase_libacl`/`phase_libarchive` + `phase_tomlplusplus`/`phase_nlohmann_json`/`phase_stb` + `phase_librsvg2` + entrées `sources/manifest.tsv` + rôle `files` de `[clients]` ; le panel lance Luciole directement. Preuves 08/12/2026 : `luciole --version` → « 1.0.0 (yaor) » (hôte + rootfs) ; rendu QEMU complet sur le compositor remanié — Wayland/xdg-shell, GLES 3.1 softpipe (repli logiciel sans pilote DRM QEMU), taskbar « root - Luciole » (capture `yaor-luciole-qemu`). Reste : PSS propre (l'échantillon série était brouillé) et lancement par la tuile du panel |
| Terminal (Rio) | **Retiré le 20/12/2026** (décision 12 — rôle tenu par `yaor-terminal`, ADR-034 ; `glslang` et terminfo démantelés) | Historique — `phase_rio` (cargo `--locked`, backend X11 coupé) + terminfo `xterm-rio` + entrée `sources/manifest.tsv` + rôle `terminal` de `[clients]`. Outil de build `glslang` 16.1.0 (`phase_glslang`, requis par le build.rs de sugarloaf) installé puis **retiré de l'image** (`remove_glslang_tool`, ADR-019) ; foot/yazi purgés (`remove_replaced_clients`). **Constat QEMU 08/12** : sugarloaf panique sans `libvulkan.so.1` (image sans Vulkan — mesa softpipe sans LLVM) → correctif câblé : config `renderer.use-cpu = true` livrée dans `/usr/share/rio/config.toml` (backend CPU de sugarloaf) + `RIO_CONFIG_HOME` dans `yaor-session.service` + copie `/root/.config/rio`. Reste : ISO corrigée, lancement et mesure PSS en QEMU |

Aucun composant n'est annoncé comme remplacé avant d'être compilé, mesuré et validé en
QEMU. La présente ADR autorise l'évaluation ; elle ne proclame pas les candidats adoptés.

## Conséquences

- Le dépôt gagne un rôle par client remplaçable ; `[clients]` devient la carte du bureau.
- Les phases de build s'allongent (GTK4/iced, vendoring éventuel d'une dépendance git).
- La promesse « GNOME-complet à RAM minimale » devient mesurable et falsifiable, au lieu
  d'être une intention.
