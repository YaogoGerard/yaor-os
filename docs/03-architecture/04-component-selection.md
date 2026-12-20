# Sélection des composants : YAOR OS

> **Version** 0.5 · **Statut** En relecture · **Dernière mise à jour** 10/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## Principe

```text
Besoin
  |
Existe-t-il une solution ?
  |
 +-- Non --> Développer, de préférence en Rust
 |
 +-- Oui --> Existe-t-il une solution Rust adaptée ?
                  |
                 Oui --> évaluer maturité, maintenance, licence, performance
                  |
                 Non --> utiliser la solution existante adaptée
```

## Critères
- adéquation fonctionnelle ;
- maturité ;
- maintenance ;
- licence ;
- sécurité ;
- performance ;
- compatibilité Linux ;
- qualité de l'intégration ;
- possibilité de remplacement ;
- disponibilité d'une implémentation Rust.

## Familles évaluées

| Besoin | Candidats | Décision |
|---|---|---|
| Kernel | Linux | **Linux** |
| Core utilities | uutils/coreutils, GNU coreutils | **`uutils/coreutils`** (remplace GNU, ADR-012) |
| findutils | uutils/findutils, GNU findutils | **`uutils/findutils`** (remplace GNU, ADR-017) |
| Init et services | systemd, alternatives | **systemd** (ADR-004) |
| Réseau | systemd-networkd, NetworkManager | **`systemd-networkd` + `systemd-resolved`** (ADR-013) |
| Wi-Fi | iwd, wpa_supplicant | **`iwd`** (ADR-013) |
| Élévation de privilèges | sudo-rs, sudo, doas | **`sudo-rs`** (ADR-012) |
| Montage de volumes | udisks2, systemd-mount | **`udisks2`** (ADR-014) |
| Installateur | (aucune solution adaptée) | **`yaor-install`** + **`yaor-slot`** (internes, Rust — ADR-015) |
| Toolchain | Rust, LLVM, GCC | **GCC** (dans l'image) ; **Rust = outil de build** (`rustc`/`cargo` de l'hôte, non embarqué — ADR-019) |
| Packaging | dpkg/APT, image immuable | **image immuable** (`systemd-sysupdate`, ADR-015) |
| Compositor | Smithay et autres projets Rust | **Smithay** (ADR-005, Phase 2) |
| Rendu GPU | Mesa et alternatives | **`mesa` + `libdrm`** (ADR-024, Phase 2) |
| Audio | PipeWire, PulseAudio, ALSA pur | **`pipewire` + `wireplumber`** (ADR-024, Phase 2) |
| Protocoles Wayland | libwayland et alternatives | **`libwayland`** (ADR-024, Phase 2) |
| Périphériques d'entrée | libinput et alternatives | **`libinput` + `libevdev`** (ADR-024, Phase 2) |

## Bureau complet : candidats open source (ADR-030)

**Les candidats non marqués « Sélectionné » ne sont pas adoptés.** Vérification documentaire
limitée aux dépôts et guides officiels consultés les 01–02/12/2026. La compatibilité avec
Smithay/YAOR doit être prouvée en QEMU. YAOR expose `wlr-layer-shell`,
`wlr-foreign-toplevel-management` et, depuis le pilote v0.8, le protocole staging public
`ext-workspace-v1`. `yaor-panel` consomme maintenant ce protocole public ; le protocole
privé `yaor_workspace_v1` reste servi pour compatibilité avec `yaor-ctl` et les anciens
binaires, mais n'est plus requis par le panel.
Le profil YAOR demeure l'autorité : les clients ne redémarrent pas le compositor et les
capacités/visibilités de workspace suivent le profil effectif.

| Besoin | Candidat | Réutilisable / avantages | Dépendances et écarts à valider | État |
|---|---|---|---|---|
| Shell intégré | [Wayle](https://github.com/wayle-rs/wayle) | Rust, MIT ; barre, notifications, OSD, fond et contrôles intégrés ; GTK4 Layer Shell ; version 0.7.1 publiée le 02/11/2026 | Modules compositor ciblent Hyprland/Niri/Mango ; NetworkManager/UPower/BlueZ/power-profiles sont des dépendances optionnelles de modules, tandis que YAOR choisit networkd+iwd ; RAM et thème Braise non mesurés | PoC intégré à tester, aucune adoption |
| Barre et taskbar | [Waybar](https://github.com/Alexays/Waybar) | Le module `wlr/taskbar` consomme le foreign-toplevel déjà exposé ; nombreux modules et personnalisation CSS ; amont activement maintenu | C++/GTK3/gtkmm ; les modules workspace restent spécifiques ou absents pour YAOR ; module `ext-workspace-v1` non confirmé | Candidat de PoC pour taskbar, non sélectionné |
| Barre Rust générique | [Ashell](https://github.com/MalpenZibo/ashell) | Rust, GPL-3.0 ; backend générique documenté sur `ext-workspace-v1` + foreign-toplevel ; release 0.12.1 du 16/11/2026 | Barre seulement, pas un desktop complet ; WGPU/tiny-skia et services audio/BT/UPower à tester ; protocole staging et empreinte non mesurée | Maintenant techniquement testable grâce au global YAOR ; PoC requis |
| Notifications + centre | [SwayNotificationCenter](https://github.com/ErikReider/SwayNotificationCenter) | Release 0.12.7 du 30/11/2026 ; historique, DND, panneau ; `wlr-layer-shell` compatible | GTK4 + gtk4-layer-shell + D-Bus utilisateur ; plus besoin de passerelle depuis que `yaor-notifyd` implémente `org.freedesktop.Notifications` | Candidat de PoC si le centre YAOR devient un simple consommateur D-Bus ; non intégré |
| Notifications seules | [mako](https://github.com/emersion/mako) | Démon léger, implémente Freedesktop Notifications, MIT, release 1.11.0 en mars 2026 | D-Bus utilisateur, Cairo/Pango ; pas de centre de contrôle intégré, donc pas d'historique `yaor_notify` | **Sélectionné** (rôle `notifications`) : compilé, standards-only, remplaçable à chaud via `[clients]` ; `yaor-notifyd` reste le défaut car il alimente l'historique lu par le panel et le centre |
| Lanceur léger | [Fuzzel](https://codeberg.org/dnkl/fuzzel) | Wayland natif, MIT, release 1.15.0 en septembre 2026 ; apps `.desktop`, icônes, dmenu, thèmes | UI ciblée ; pas de calculatrice ni de réglages YAOR intégrés (hors périmètre depuis la révision de REQ-SW-030, 10/12/2026 — ADR-031) ; dépendances C à inclure dans le build hors ligne (fcft, tllist, utf8proc) | Remplacé le 16/12/2026 par `yaor-spotlight` (natif YAOR, maquette `cupertino/05`, ADR-034) ; **conservé en surcharge** du rôle `launcher` |
| Lanceur natif | `yaor-spotlight` (interne) | Carte verre 640 × 400 (planche `cupertino/05`), catalogue `.desktop` (yaor-assets) + fichiers bornés sous `$HOME`, actions dossiers (explorateur, terminal ici), instance unique, même mécanique d'injection via le rôle `[clients] launcher` | Pas d'index persistant (recherche bornée à la saisie) ; thème au thème du bureau (yaor-ui) | **Sélectionné** (rôle `launcher`, défaut depuis le 16/12/2026 — ADR-034) |
| Palette de commandes | `yaor-palette` (interne) | Ruban verre 560 en haut (planche `tiling/03`, Mod+K), espaces via yaor-ctl + applications via yaor-assets, clavier d'abord, instance unique | Dispositions/sous-commandes/historique masqués faute de mécanique YAOR (règle YAOR) ; hauteur fixe (pas de « hug » à chaud) | **Sélectionné** (palier 1, 16/12/2026 — ADR-034) |
| Lanceur riche | [Vicinae](https://github.com/vicinaehq/vicinae) | Command palette, extensions, calcul, fichiers, presse-papiers ; release 0.31 du 30/11/2026 ; option layer-shell Qt activée par défaut | C++/Qt6 + Node/TypeScript ; fonctionnalités fenêtres/espaces et empreinte à valider ; risque de coût supérieur au lanceur minimal | Option riche si Fuzzel ne suffit pas ; non sélectionnée |
| Lanceur en grille | [nwg-drawer](https://github.com/nwg-piotr/nwg-drawer) | Grille, catégories, épinglage et barre d'alimentation ; MIT | GTK3 + Go ; intégration surtout Sway/Hyprland, adaptation YAOR non démontrée | À évaluer seulement si besoin de grille |
| Lanceur unifié | [Walker](https://github.com/abenz1267/walker) + [Elephant](https://github.com/abenz1267/elephant) | Rust côté Walker ; apps, calcul, commandes, fichiers, fenêtres et WirePlumber | GTK4/gtk4-layer-shell, daemon Elephant et Protobuf ; README Elephant dit explicitement « development is on hold » | **Ne pas retenir actuellement** tant que le backend reste en pause |
| Terminal | [Rio](https://github.com/raphamorim/rio) | Rust, MIT, release 0.5.20 ; émulateur complet (scrollback, sélection, OSC 52, sixel, split, truecolor), Wayland natif ; option `-e` compatible avec le lanceur YAOR | Rendu **CPU** (`renderer.use-cpu = true`, config livrée dans `/usr/share/rio/config.toml` via `RIO_CONFIG_HOME`) : sugarloaf panique sans `libvulkan.so.1`, absent de l'image (mesa softpipe sans LLVM) ; cœur `wgpu` quand même lié (dépendance non optionnelle), filtres librashader non activés ; backend X11 coupé ; dépendances cargo vendues hors-ligne ; Rust ≥ 1.96.1 | Remplacé le 16/12/2026 par `yaor-terminal` (natif YAOR, parité scrollback + sélection — ADR-034) ; **retiré de l'image le 20/12/2026** (amendement ADR-031/034) : plus ni défaut ni surcharge. `foot` et `yaor-term` retirés, écart E-07 clos |
| Terminal natif | `yaor-terminal` (interne) | Fenêtre xdg-shell + SSD, PTY forkpty, machine VT pure testée (CSI/SGR 16+256/UTF-8/écran alternatif), JetBrains Mono rasterisée par ab_glyph (vendu hors-ligne), scrollback 2 000 + molette, sélection + copie Wayland (Ctrl+Maj+C), TIOCSWINSZ/SIGWINCH | OSC 52, sixel, splits, paste, régions, graisse : masqués (règle YAOR) ; vraie couleur quantifiée 256 | **Sélectionné** (rôle `terminal`, défaut depuis le 16/12/2026 — ADR-034) |
| Gestionnaire de fichiers | [Luciole](https://github.com/noctalia-dev/luciole) | C++23, Wayland natif (sans GTK), MIT, release 1.0.0 ; navigateur graphique complet (aperçu, archives, recherche, ACL, partages réseau, onglets) ; lancé directement comme application | C++23/GCC 16.2 (toolchain du chroot) ; nouvelles dépendances C à épingler hors-ligne (libarchive, libacl, libattr, TOML++, nlohmann_json, en-tête stb, librsvg 2.56.4 système — la 2.40.23 de GTK n'a ni `.pc` ni l'API moderne) ; GVfs et codecs restent des intégrations optionnelles | Remplacé par `yaor-explorer` (natif YAOR, ADR-034) puis **retiré de l'image le 20/12/2026** (amendement ADR-031/034), avec ses dépendances dédiées (libarchive, libacl, libattr, TOML++, nlohmann_json, stb, librsvg 2.56.4 système) ; `yaor-files` et `yazi` retirés du workspace et de l'image |
| Sélecteur / Alt+Tab | Aucun remplaçant retenu | Waybar taskbar peut activer des fenêtres via foreign-toplevel | Aucun client testé ne remplace la politique YAOR (Alt+Tab au relâchement, overview, espaces) | Garder le client actuel jusqu'à preuve d'équivalence |
| Réglages YAOR | Aucun remplaçant direct établi | `yaor-ctl` donne déjà une voie CLI à la configuration YAOR | Réglages profile/theme et validation TOML sont spécifiques ; ne pas choisir un panneau générique qui écrit un second format | Garder le chemin de configuration unique ; réévaluer après PoC |

## Shortlist et premier pilote (à valider)

La recherche du 01/12/2026 a conduit à deux remplacements effectifs : le **lanceur**
passe à Fuzzel (rôle `launcher` de `[clients]`), et le **terminal** passe à Rio (rôle
`terminal`) — `yaor-launcher` et `yaor-term` sont retirés du dépôt. Le second solde
l'écart E-07 du rapport de test (« `yaor-term` = tampon de lignes, `vim`/`htop`
inutilisables ») : Rio est un émulateur GPU complet. L'amendement du 08/12/2026 ajoute un
troisième remplacement : le **gestionnaire de fichiers** passe à **Luciole** (rôle `files`)
et `yaor-files` est retiré. Luciole est un client graphique Wayland natif : le panel le
lance directement, sans terminal intermédiaire, et il remplace aussi `yazi` et `foot`
comme implémentations par défaut des rôles `files` et `terminal`.

**Amendement du 20/12/2026 :** `rio` et `luciole` sont retirés du dépôt, du build et de
l'image (ADR-031 décision 12, ADR-034 note du 20/12/2026) : les rôles `terminal` et
`files` sont tenus exclusivement par les clients natifs `yaor-terminal` et
`yaor-explorer`, sans surcharge tierce. Les dépendances qui n'existaient que pour eux
(libarchive, libacl, libattr, TOML++, nlohmann_json, stb, librsvg 2.56.4 système,
glslang) sortent du manifeste et du build.
Les autres fonctions YAOR (barre, dock, notifications, sélecteur, réglages) restent en place :
la cohérence avec les maquettes et la signature de profil demeure un critère fort, et les
candidats restants n'ont pas encore démontré leur équivalence. La shortlist ci-dessous classe
les candidats par risque d'intégration, pas par popularité.

| Rang | Candidat | Pourquoi | Risque principal |
|---|---|---|---|
| 1 | **Ashell** (barre) | Rust, backend Wayland générique documenté sur `ext-workspace-v1` + foreign-toplevel, donc directement testable depuis le pilote v0.8 ; client isolé, retrait trivial | GPL-3.0 ; ne couvre que la barre ; pile GTK4/WGPU à chiffrer ; thème Braise à réécrire |
| 2 | **Wayle** (shell) | MIT, Rust, barre + notifications + OSD + contrôles dans un seul processus | Duplique des fonctions YAOR déjà livrées ; modules orientés Hyprland/Niri/Mango ; dépendances NM/UPower/BlueZ hors choix YAOR |
| 3 | **Fuzzel** (lanceur) | Wayland natif, MIT, très léger, remplacement direct du lanceur — **retenu**, `yaor-launcher` supprimé | Perd calculatrice et recherche d'apps YAOR (calcul retiré du périmètre le 10/12/2026, ADR-031) ; dépendances C (fcft, tllist, utf8proc) |
| — | **Rio** (terminal) | Émulateur GPU complet, Wayland natif, MIT — retenu le 08/12/2026 (`yaor-term` supprimé), **retiré le 20/12/2026** (remplacé par `yaor-terminal`, ADR-034) | Dépendances cargo vendues puis démantelées ; rendu GPU à mesurer sur llvmpipe/QEMU (mesure rendue caduque) |
| — | **Luciole** (fichiers) | Navigateur graphique Wayland natif, MIT — retenu le 08/12/2026 (`yaor-files` supprimé), **retiré le 20/12/2026** (remplacé par `yaor-explorer`, ADR-034) | C++23/GCC 16.2 ; dépendances C dédiées (libarchive, ACL, TOML++, JSON, stb, librsvg 2.56.4 système) démantelées |
| — | SwayNotificationCenter / mako | Solutions matures de notifications | Doublon avec `yaor-notifyd` : la règle « un besoin, un fournisseur » impose de retirer l'un des deux. Depuis le 07/12/2026, `yaor-notifyd` et `mako` implémentent le même contrat `org.freedesktop.Notifications`, donc le choix ne change plus le client : mako reste l'alternative standards-only, `yaor-notifyd` le défaut car il alimente l'historique `yaor_notify` |
| — | Vicinae | Palette riche | Qt6 + Node/TypeScript : coût de build hors-ligne et empreinte élevés pour un besoin déjà couvert |
| — | Walker + Elephant | Fonctions proches | Elephant est explicitement en pause amont |
| — | nwg-drawer | Grille d'applications | GTK3 + Go, intégration Sway/Hyprland non démontrée |

**Pilote proposé** : intégrer **Ashell** comme barre de test, à côté de `yaor-panel`, sans
rien retirer. Il valide en conditions réelles le contrat `ext-workspace-v1`, mesure le coût
réel de la pile GTK4 et permet de comparer honnêtement le rendu avec les maquettes. La
décision d'adoption ou d'abandon se prend après mesures PSS/RSS, captures et validation du
porteur du projet. Aucun composant YAOR n'est retiré avant cette validation.

## Portes de sélection desktop

1. Vérifier la maintenance récente, licence, format de release et politique de sécurité du
   dépôt source à la date du choix ; ne pas se baser seulement sur une capture d'écran.
2. Épingler une version et toutes ses sources/empreintes dans `sources/manifest.tsv` ; bâtir
   hors-ligne. Chiffrer les dépendances nouvelles de la pile GTK/graphics par rapport à YAOR.
3. Vérifier protocole, raccourcis, lancement, arrêt, D-Bus utilisateur, thèmes, accessibilité
   et comportement quand le matériel (volume/batterie/réseau) est absent.
4. Comparer PSS/RSS et démarrage à la baseline QEMU, dans les mêmes profils et conditions.
5. Faire valider les captures et parcours par le porteur du projet ; ne retirer l'ancien
   composant qu'après parité fonctionnelle et critère UX accepté.

Sources amont consultées les 01–02/12/2026 : Waybar README + `waybar-wlr-taskbar(5)` ;
Ashell README, protocole générique et release 0.12.1 ; Wayle guide/README et release 0.7.1 ;
SwayNotificationCenter README/release ; mako README/release ; Fuzzel README/release ;
Rio README + `misc/rio.terminfo` + `frontends/rioterm/Cargo.toml` (release 0.5.20) ;
Luciole `meson.build` + `meson_options.txt` + packaging `v1.0.0` ;
Vicinae README/CMake/release ; nwg-drawer README ; Walker/Elephant README. Les versions
et capacités doivent être revalidées au moment d'épingler les sources. Ce relevé est un
pré-tri, pas une décision d'adoption.

> **Principe de non-duplication :** un besoin correspond à **un seul fournisseur**. Un
> composant Rust retenu **remplace** son homologue C/GNU, qui n'est pas embarqué
> (ADR-017). Non retenus pour v0.2 (maturité) : `uutils/diffutils`, `grep`, `sed`,
> `util-linux`.
>
> **Doublons écartés à l'installation :** `uutils/coreutils` livre aussi `more` et `kill`,
> déjà assurés par `util-linux` (non remplacé en v0.2) ; ils sont écartés (`SKIP_UTILS`).
> `uutils` installe en revanche `arch` et `[`, dont il devient le seul fournisseur.

Les décisions définitives doivent être enregistrées avec version et justification.
