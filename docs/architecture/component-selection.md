# Sélection des composants : YAOR OS

> **Version** 0.3 · **Statut** En relecture · **Date** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner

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

**Aucun candidat ci-dessous n'est encore sélectionné.** Vérification documentaire limitée
aux dépôts et guides officiels consultés le 01/12/2026. La compatibilité avec Smithay/YAOR
doit être prouvée en QEMU, même quand un projet annonce le protocole WLR : YAOR expose
`wlr-layer-shell` et `wlr-foreign-toplevel-management`, mais possède aussi son protocole
privé `yaor_workspace_v1`.

| Besoin | Candidat | Réutilisable / avantages | Dépendances et écarts à valider | État |
|---|---|---|---|---|
| Barre et taskbar | [Waybar](https://github.com/Alexays/Waybar) | Le module `wlr/taskbar` consomme le protocole foreign-toplevel-manager déjà exposé par YAOR ; nombreux modules d'état et personnalisation CSS | GTK3/gtkmm et dépendances nombreuses ; modules workspace connus spécifiques à d'autres compositors ; pas de `yaor_workspace_v1` natif. GTK n'est pas dans `sources/manifest.tsv` | Candidat de PoC ; non sélectionné |
| Notifications + centre | [SwayNotificationCenter](https://github.com/ErikReider/SwayNotificationCenter) | Conforme à Freedesktop Notifications ; DND, historique, panneau et widgets ; couche GTK4 Layer Shell | GTK4 + gtk4-layer-shell + D-Bus de session ; YAOR utilise YN1 privé et n'initialise pas explicitement un bus utilisateur ; widgets ne couvrent pas encore tous les contrôles YAOR | Candidat de PoC ; bus et périmètre à tester |
| Notifications seules | [mako](https://github.com/emersion/mako) | Démon léger, implémente Freedesktop Notifications, MIT | D-Bus de session, Cairo/Pango ; pas de centre de contrôle intégré | Option minimale, non sélectionnée |
| Lanceur léger | [tofi](https://github.com/philj56/tofi) | Lancement d'applications `.desktop`, exécutable et dmenu ; rapide et configurable | UI volontairement simple ; pas de calculatrice ni de contrôle de profil intégré ; Cairo/Pango/Wayland/Harfbuzz requis, absents du manifeste actuel | Candidat simple, à tester |
| Lanceur en grille | [nwg-drawer](https://github.com/nwg-piotr/nwg-drawer) | Grille, catégories, épinglage, calcul et barre d'alimentation ; MIT | GTK3 + gtk-layer-shell + Go ; intégration compositor décrite surtout pour Sway/Hyprland ; l'amont signale des risques de stabilité | À évaluer, pas retenu |
| Lanceur unifié | [Walker](https://github.com/abenz1267/walker) + [Elephant](https://github.com/abenz1267/elephant) | Rust côté Walker ; apps, calcul, commandes, fichiers, fenêtres et WirePlumber | GTK4/gtk4-layer-shell, daemon Elephant, Protobuf ; README Elephant consulté indique que son développement est en pause | **Ne pas retenir actuellement** tant que la maintenance d'Elephant est en pause |
| Sélecteur / Alt+Tab | Aucun remplaçant retenu | Waybar taskbar peut activer des fenêtres via foreign-toplevel | Aucun client testé ne remplace la politique YAOR (Alt+Tab au relâchement, overview, espaces) | Garder le client actuel jusqu'à preuve d'équivalence |
| Réglages YAOR | Aucun remplaçant direct établi | `yaor-ctl` donne déjà une voie CLI à la configuration YAOR | Réglages profile/theme et validation TOML sont spécifiques ; ne pas choisir un panneau générique qui écrit un second format | Garder le chemin de configuration unique ; réévaluer après PoC |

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

Sources amont consultées le 01/12/2026 : Waybar README + `waybar-wlr-taskbar(5)` ;
SwayNotificationCenter README et `meson.build` ; mako README ; tofi README ; nwg-drawer
README ; Walker et Elephant README. Ce relevé est un pré-tri, pas une décision d'adoption.

> **Principe de non-duplication :** un besoin correspond à **un seul fournisseur**. Un
> composant Rust retenu **remplace** son homologue C/GNU, qui n'est pas embarqué
> (ADR-017). Non retenus pour v0.2 (maturité) : `uutils/diffutils`, `grep`, `sed`,
> `util-linux`.
>
> **Doublons écartés à l'installation :** `uutils/coreutils` livre aussi `more` et `kill`,
> déjà assurés par `util-linux` (non remplacé en v0.2) ; ils sont écartés (`SKIP_UTILS`).
> `uutils` installe en revanche `arch` et `[`, dont il devient le seul fournisseur.

Les décisions définitives doivent être enregistrées avec version et justification.