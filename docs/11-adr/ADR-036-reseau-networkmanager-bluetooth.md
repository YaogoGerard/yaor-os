# ADR-036 — Réseau : NetworkManager, wpa_supplicant, Bluetooth (lot J4)

**Statut :** Accepté
**Date :** 22/12/2026
**Décisionnaire(s) :** Porteur YAOR (décisions D2–D5 tranchées le 22/12/2026)
**Décisions liées :** ADR-013 (réseau systemd-networkd/iwd — **supersédée**),
ADR-004 (systemd), ADR-009 (composants modernes), ADR-020 (Wi-Fi sans OpenSSL),
ADR-035 (session et authentification)

## Contexte

Le lot J4 de la roadmap de complétion (`docs/01-product/07-roadmap-completion.md`)
demande « NetworkManager : gestion Wi-Fi/Ethernet/VPN, stockage des identifiants
dans le trousseau (J2) ; Bluetooth : bluez + applet panneau ».

Or l'**ADR-013** (14/10/2026) avait explicitement écarté NetworkManager
 (« aucun démon réseau secondaire (NetworkManager) n'est embarqué ») au profit de
`systemd-networkd` (filaire) + `systemd-resolved` (DNS) + `iwd` (Wi-Fi). L'exigence
**REQ-SW-024** exige un réseau filaire opérationnel (DHCP + résolution) et le Wi-Fi
« **sans second démon réseau** » — or la pile actuelle compte *deux* gestionnaires
indépendants (networkd + iwd).

Le porteur a validé le 22/12/2026 l'inversion de l'ADR-013 et les arbitrages
ci-dessous. NetworkManager devient le **gestionnaire réseau unique** : un seul
démon pilote filaire + Wi-Fi + VPN, ce qui *réduit* le nombre de démons réseau
(par rapport à networkd + iwd) et conforme REQ-SW-024.

## Options envisagées

- **Gestionnaire** : conserver networkd + iwd (ADR-013) *vs* NetworkManager comme
  gestionnaire unique. NM offre une API D-Bus stable (pour le panneau), la gestion
  VPN, Ethernet/Wi-Fi dans un seul démon ; il est plus lourd (dépendances) mais
  l'incrément J4 le justifie (Wi-Fi/Ethernet/VPN/Bluetooth d'un coup).
- **Backend Wi-Fi** : `wpa_supplicant` (référence, compatibilité maximale — WPA2/WPA3,
  EAP, WPS) *vs* `iwd` (moderne, léger, déjà vendorisé). Le porteur a tranché
  **wpa_supplicant** (D2) : compatibilité maximale, combo classique éprouvé.
- **Secrets Wi-Fi** : `system-connections` NM (root 0600) *vs* dialecte Secret
  Service freedesktop dans `yaor-keyring`. La pratique de l'industrie (GNOME, KDE)
  stocke les PSK Wi-Fi dans `system-connections` **même quand Secret Service est
  présent** ; le dialecte Secret Service (sessions DH, `Prompt`) reste un besoin
  réel mais **distinct** (navigateurs, Git via libsecret — backlog J2). Le porteur a
  tranché **system-connections** (D3) : J4 reste dans les temps, le dialecte Secret
  Service devient un incrément dédié.
- **VPN** : WireGuard (module noyau mainline + `wireguard-tools`, léger) *vs*
  OpenVPN (lourd) *vs* aucun plugin. Le porteur a tranché **WireGuard seul** (D5) ;
  OpenVPN/strongSwan → backlog.
- **Bluetooth** : `bluez` (bluetoothd) + applet panneau ; les profils audio
  (A2DP/HSP/HFP) relèvent du contrôle **par flux/périphérique** = lot J5.

## Décision

- **D1 — NetworkManager, gestionnaire réseau unique** (supersède l'ADR-013) :
  NM pilote Ethernet **et** Wi-Fi (DHCP inclus) ; `systemd-resolved` est **conservé**
  pour la résolution de noms (NM s'y intègre) ; `systemd-networkd` et `iwd` sont
  **retirés** de l'image (un seul démon réseau — REQ-SW-024).
- **D2 — Backend Wi-Fi : `wpa_supplicant`** (NM le délègue la 802.11). `iwd` retiré.
- **D3 — Secrets Wi-Fi : `system-connections`** (`/etc/NetworkManager/system-connections/`,
  root 0600 — comportement par défaut NM, pratique GNOME/KDE). Le **dialecte Secret
  Service** (`org.freedesktop.secrets` dans `yaor-keyring`) devient un **incrément
  dédié** (besoin : navigateurs/Git via libsecret) — pas un prérequis du Wi-Fi NM.
- **D4 — `yaor-sessiond` minimal** (déféré de J3/D2 vers J4) : démon utilisateur
  pilotant le **cycle de vie du trousseau** de la session — déverrouillage à la
  connexion (secret de session détenu du greeter, hook J2), verrouillage à la
  suspension/déconnexion. Le greeter conserve son flux SIGHUP actuel.
- **D5 — VPN : WireGuard seul** (module noyau `CONFIG_WIREGUARD` + `wireguard-tools`
  : `wg(8)`, `wg-quick(8)`). OpenVPN/strongSwan → backlog.
- **D6 — Bluetooth : `bluez`** (`bluetoothd`, API D-Bus `org.bluez`) + **applet
  panneau** (marche/arrêt, scan, appairement, connexion). Les **profils audio**
  (A2DP/HSP/HFP, routage par périphérique) → **J5** (audio).

## Versions vendorisées (`sources/manifest.tsv`, épinglées + SHA-256)

| Paquet | Version | Rôle |
|---|---|---|
| NetworkManager | 1.58.1 | Gestionnaire réseau unique (D1) |
| wpa_supplicant | 2.12.2 | Backend Wi-Fi (D2) |
| libnl | 3.12.0 | Netlink pour NM/wpa_supplicant |
| bluez | 5.88 | `bluetoothd` + outils (D6) |
| wireguard-tools | 1.0.20260223 | `wg`/`wg-quick` (D5) |

Dépendances déjà présentes : glib 2.88, dbus 1.16, openssl 3.6.5 (TLS
wpa_supplicant), libcap, readline, ncurses, json-c, libgudev/libudev, libsystemd,
polkit, curl, util-linux (libuuid). Dépendances **optionnelles de NM désactivées**
au build (meson) : ModemManager/WWAN, ppp (dial-up), OVS, selinux, audit, Qt,
docs/tests, newt, gnutls (OpenSSL à la place), etc.

## Noyau (`config/kernel-live.fragment`)

- `CONFIG_WIREGUARD=y` — module WireGuard intègré (D5).
- `CONFIG_BT=y` (+ `BT_BREDR`, `BT_LE`, `BT_RFCOMM`, `BT_BNEP`, `BT_HIDP`) — pile
  Bluetooth (D6) ; `CONFIG_BT_HCIVHCI=y` — **adaptateur virtuel** (permet de valider
  `bluetoothd`/l'appairement sous QEMU sans matériel) ; transports et pilotes
  constructeurs en **modules** (`BT_HCIBTUSB*`, `BT_HCIUART*`, `BT_INTEL`, `BT_BCM`,
  `BT_MTK`, `BT_QCA` — udev les charge selon le matériel, comme le Wi-Fi).

## Conséquences

- **Positives :** gestionnaire réseau **unique** (conforme REQ-SW-024, mieux que
  networkd + iwd) ; API D-Bus stable pour le panneau (Wi-Fi/Ethernet/VPN/Bluetooth) ;
  VPN WireGuard léger ; Bluetooth couvert (audio → J5) ; secrets Wi-Fi selon la
  pratique de l'industrie.
- **Négatives / risques :** NetworkManager est plus lourd que networkd (dépendances,
  surface de configuration) — atténué par le désactivement des options inutiles ;
  **reconstruction du noyau** (WireGuard + Bluetooth) et de l'image ; la QA QEMU se
  fait **sans matériel Wi-Fi/Bluetooth réel** — validation par démons + API D-Bus +
  Ethernet virtio-net (banc à compléter : `-netdev user -device virtio-net-pci`) +
  adaptateur Bluetooth virtuel (`BT_HCIVHCI`) ; le retrait de networkd/iwd touche la
  configuration réseau par défaut (à documenter).
- **Suivi :** lot J4 — vendor (manifeste), noyau (fragment), build chroot
  (NetworkManager + wpa_supplicant + bluez + wireguard-tools + libnl), unités
  systemd (NetworkManager, bluetooth), retrait networkd/iwd, applets panneau
  (Wi-Fi via NM D-Bus, Bluetooth), `yaor-sessiond` (D4), QA (E2E T9/T10 + battery),
  docs (rapport § 4l). Le **dialecte Secret Service** (`yaor-keyring`) et
  **OpenVPN/strongSwan** restent au backlog ; l'investigation artifact-vs-scan-out
  0x20 (J3) est greffée en candidat.
- **Livrée le 22/12/2026** (rapport § 4l) : tout le suivi ci-dessus est fait, à
  cette précision près que l'adaptateur Bluetooth virtuel (`BT_HCIVHCI`) ne se
  crée pas au boot sous QEMU — `bluetoothd` et son API D-Bus sont validés en VM,
  l'appairage sur matériel (enregistrement de l'agent `KeyboardDisplay`, fumages
  Wi-Fi/Bluetooth). Deux pièges terrain consignés au rapport : la racine des
  adaptateurs BlueZ est `/org/bluez`, et l'enregistrement des agents a migré de
  `Adapter1.RegisterAgent` vers `AgentManager1.RegisterAgent(o s)` (capacité
  obligatoire).
