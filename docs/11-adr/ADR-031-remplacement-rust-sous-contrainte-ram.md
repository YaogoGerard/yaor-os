# ADR-031 — Remplacement maximal des clients, en Rust, sous contrainte de RAM

- **Statut** : Accepté
- **Date** : 02/12/2026
- **Décideurs** : porteur du projet, mainteneur
- **Complète** : ADR-030 (bureau complet par réutilisation)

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
| Fichiers | yazi | Rust/TUI | MIT | 43 932 | v26.9.1 (2026-09-01) | **Retenu** : gestionnaire complet (aperçu, renommage en masse, archives, recherche), aucune bibliothèque système nouvelle (Lua vendu), s'exécute dans `foot` ; remplace `yaor-files` |
| Terminal | foot | C | MIT | — | 1.21.0 | **Retenu** (fait) : le plus léger des émulateurs complets |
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

9. **Outils de build ajoutés par les clients** (07/12/2026) : deux dépendances strictement
   nécessaires à la construction, jamais installées comme composants du bureau.
   **scdoc** 1.11.2 (MIT, C sans dépendance) est exigé au configure par fuzzel 1.15.0, qui
   construit ses pages de manuel sans option pour les désactiver. **foot** 1.21.0 est
   construit avec `-Dterminfo=disabled` : ncurses 6.6 refuse la ligne `tic -e` de sa cible
   meson et la sortie compilée n'est plus au chemin annoncé, ce qui fait échouer
   `ninja install` ; l'entrée `foot`/`foot-direct` est donc compilée juste après
   l'installation par le même `tic`, sans `-e`.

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
| `text-input-v3` / `input-method-v2` | **À faire** | Smithay fournit `text_input` et `input_method` ; conditionne l'IME de foot |
| `xdg-desktop-portal` + backend | **À faire** | Absent de l'image ; bloque Flatpak et sélecteurs de fichiers |
| Barre alternative (ashell/wayle) | **ashell mesurée : non adoptée par défaut** | ashell 0.12.1 compilée hors-ligne (vendoring 937 Mio incluant iced_layershell/softbuffer/hyprland git) et exécutée en QEMU derrière `[clients.macos] bar = "ashell"` : surfaces layer-shell mappées, `ext-workspace-v1` lié (client générique confirmé), rendu tiny-skia (wgpu sans Vulkan sur virtio, repli logiciel assumé). **PSS 28,3 Mio vs `yaor-panel` 3,7–3,9 Mio (×7)** → dépasse la règle des +5 %, `yaor-panel` reste le défaut ; ashell reste sélectionnable par `[clients]`. Coûts enregistrés : bibliothèque cliente `libpulse` ajoutée à l'image (phase `pulseaudio`, daemon désactivé, ≈ 1 Mio) et `libclang` hôte monté en lecture seule pour bindgen (outil de build, jamais livré — patron ADR-019). Anomalie : une instance du premier boot est sortie silencieusement (~15 s, non reproduite au boot suivant) ; le launcher ne récoltait pas les enfants morts (corrigé : `Launcher::reap` périodique). wayle (GTK4, couramment 60–120 Mio) n'est plus candidat crédible au défaut : écart mémoire supérieur au candidat déjà mesuré |
| Gestionnaire de fichiers (yazi) | **Fait, mesuré** | `phase_yazi` + entrée `sources/manifest.tsv` + rôle `files` de `[clients]` ; `yaor-files` retiré. Preuves 07/12/2026 : `yazi --version` → 26.9.1 dans le rootfs ; lancement `foot -e yazi` rendu en QEMU (bouton taskbar « yazi: root ») ; PSS foot 6,2 Mo, yazi 22,9 Mo (application lancée à la demande, non résidente) |

Aucun composant n'est annoncé comme remplacé avant d'être compilé, mesuré et validé en
QEMU. La présente ADR autorise l'évaluation ; elle ne proclame pas les candidats adoptés.

## Conséquences

- Le dépôt gagne un rôle par client remplaçable ; `[clients]` devient la carte du bureau.
- Les phases de build s'allongent (GTK4/iced, vendoring éventuel d'une dépendance git).
- La promesse « GNOME-complet à RAM minimale » devient mesurable et falsifiable, au lieu
  d'être une intention.
