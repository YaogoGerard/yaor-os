# Modèle C4 : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Le modèle C4 décrit YAOR à quatre niveaux. Le contexte et les conteneurs suffisent ; les
composants ne sont détaillés que lorsqu'ils apportent une information utile
(`03-architecture/02-sad.md` § 5).

## 1. Contexte système

```mermaid
flowchart TB
    U[Utilisateur] --> Y[YAOR OS]
    Y --> A[Applications Linux]
    Y --> H[Matériel via Linux]
    Y --> N[Réseau local / Internet]
```

| Élément | Rôle |
|---|---|
| Utilisateur | Se connecte à une session graphique ou console |
| YAOR OS | Système d'exploitation (noyau + userland + bureau) |
| Applications Linux | Clients Wayland ou X11 exécutés par la session |
| Matériel | CPU, GPU, entrée, audio, stockage, réseau |
| Réseau | Mises à jour, résolution de noms, paquets applicatifs tiers |

## 2. Conteneurs

```mermaid
flowchart TB
    A[Applications] --> D[YAOR Desktop]
    D --> C[YAOR Compositor]
    C --> G[Pile graphique]
    G --> S[Services système]
    S --> U[Userland]
    U --> K[Noyau Linux]
    K --> H[Matériel]
```

| Conteneur | Responsabilité | Technologie |
|---|---|---|
| Applications | Clients Wayland / X11 | Wayland, XWayland |
| YAOR Desktop | Panel, dock, notifications, centre, lanceur, sélecteur, réglages | Composants YAOR en Rust (`wl_shm`, layer-shell) + clients tiers par rôle (`fuzzel`, `rio`, `luciole`, `mako` en option) |
| YAOR Compositor | Composition, fenêtrage, entrées, raccourcis, lancement d'outils | Rust, Smithay 0.7 |
| Pile graphique | EGL/GLES, DRM/KMS, entrée, audio | Mesa, libdrm, libinput, PipeWire |
| Services système | Init, logind, seatd, D-Bus, réseau, stockage | systemd, iwd, udisks2 |
| Userland | Utilitaires, bibliothèques | uutils, glibc, etc. |
| Noyau Linux | Matériel, processus, mémoire, réseau | Linux |

## 3. Diagramme as-built (v0.6 → v0.7)

Composants réels de l'image live `yaor-live-x86_64-0.2.0.iso` et leurs liaisons
effectives, vérifiés en QA (`06-testing/04-evidence-graphics.md` pour le socle graphique et le
panel ; `06-testing/06-handover-v07-verre.md` pour `yaor-settings` et `yaor-dock` connectés et
rendus). Les liens en pointillés représentent les livraisons prévues.

```mermaid
flowchart LR
    subgraph BOOT["Chaîne de boot"]
        LIM["Limine (ADR-023)"] --> KER["Noyau Linux custom"]
        KER --> INIT["initramfs live (EROFS + overlay)"]
        INIT --> SD["systemd"]
    end

    subgraph SVC["Services système"]
        UDEV["udev"]
        SEAT["seatd"]
        LOG["systemd-logind"]
        DBUS["D-Bus"]
        IWD["iwd (Wi-Fi)"]
        UDISK["udisks2"]
        PW["PipeWire + wireplumber"]
        USER["root (autologin, session 0)"]
    end

    subgraph DESK["Session bureau YAOR"]
        COMP["yaor-compositor\n(Smithay 0.7 vendoré,\ngabarit anvil)"]
        XWAY["Xwayland"]
        PANEL["yaor-panel\n(layer-shell Top + Overlay)"]
        DOCK["yaor-dock\n(layer-shell Top, centré)"]
        NOTIF["yaor-notifyd\n(org.freedesktop.Notifications)"]
        TOOLS["yaor-center / fuzzel (lanceur) /\nyaor-switcher / yaor-settings"]
        WT["waytest (C, xdg-shell)"]
        XWT["xwtest (C, client X11)"]
    end

    subgraph OUT["Outils produit"]
        INST["yaor-install (mode installé)"]
        SLOT["yaor-slot (A/B + rollback)"]
        CFG["yaor-config"]
    end

    MESA["mesa (EGL/GLES, llvmpipe)"]
    HW["Matériel / QEMU virtio-gpu"]

    PANEL -->|"zwlr_layer_shell_v1 + wl_shm"| COMP
    DOCK -->|"zwlr_layer_shell_v1 (Top) + wl_shm + foreign-toplevel"| COMP
    NOTIF -->|"layer-shell Overlay + wl_shm"| COMP
    TOOLS -->|"layer-shell + wp_viewporter (ADR-029)"| COMP
    WT -->|"xdg-shell + wl_shm"| COMP
    XWAY <-->|"X11 ↔ Wayland"| COMP
    XWT -->|"X11 (socket X0)"| XWAY

    COMP -->|"libseat (session)"| SEAT
    COMP -->|"libinput"| UDEV
    COMP -->|"EGL/GLES"| MESA
    MESA -->|"DRM / KMS (maître)"| HW
    UDEV -->|"evdev (clavier, souris)"| HW
    COMP -->|"session + seat"| LOG
    USER -->|"WAYLAND_DISPLAY, XDG_RUNTIME_DIR"| PANEL
    CFG -->|"desktop.toml (thème, profil, keys)"| COMP
    CFG -->|"desktop.toml (SIGHUP)"| PANEL
    CFG -->|"desktop.toml (SIGHUP)"| DOCK
    INST -->|"installe slot B"| SLOT
```

### Principes de lecture

- **Un seul Desktop Core** : `yaor-config` et le profil pilotent la politique de
  fenêtrage ; les profils sont des configurations, pas trois systèmes
  (`03-architecture/02-sad.md`).
- Le compositor est **maître DRM/KMS** (session libseat via `logind` par défaut, `seatd`
  en repli ; session encore root en v0.7, voir ADR-025) ; les couches
  layer-shell (Top, Overlay) sont rendues au-dessus de l'espace de fenêtrage, leurs zones
  exclusives soustraites de la zone utile du tiling.
- `yaor-panel` est le point d'entrée des applications YAOR internes : il les lance avec
  l'environnement hérité (Wayland et X11).
- `yaor-dock` est un second client layer-shell : ancré bas seul, donc centré par le
  layer-map, sans zone exclusive.
- Le profil (`[profile] name`) est relu au SIGHUP par le compositor et par les clients :
  pas de protocole privé ni de gestionnaire de session ; chacun relit `desktop.toml` et
  applique sa part.
- Les outils superposés (ADR-029) n'allouent pas de surface plein écran : un bouchon
  1×1 étiré par `wp_viewporter` porte le voile, une carte de la taille réelle porte le
  contenu.
