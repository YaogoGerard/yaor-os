# Configuration système (rootfs)

Cette arborescence **reflète la racine du système** : chaque fichier placé sous
`config/rootfs/` est installé au même chemin dans l'image. Par exemple,
`config/rootfs/usr/share/dbus-1/system.d/org.bluez.conf` devient
`/usr/share/dbus-1/system.d/org.bluez.conf`.

`usr/share/terminfo/x/xterm-256color` : entrée terminfo COMPILÉE (format
terminfo = données indépendantes de l'architecture) pour `yaor-terminal`
(ADR-034 — `TERM=xterm-256color` exporté par le terminal lui-même).

Elle est copiée par la **phase de configuration système** de
`scripts/04_chroot_build.sh` — `cp -a config/rootfs/. "$LFS/"` — **après**
l'installation des paquets et **avant** la construction de l'image, afin que la
configuration fournie par YAOR prime sur les fichiers par défaut des paquets.

## Contenu

| Fichier | Rôle | Référence |
|---|---|---|
| `etc/systemd/resolved.conf.d/yaor.conf` | pas de DNS de repli ni de DNSSEC — `systemd-resolved` est le backend DNS de NetworkManager (`dns=systemd-resolved`) | ADR-013, ADR-036 |
| `usr/share/dbus-1/system.d/org.bluez.conf` | politique D-Bus de `org.bluez` — bluez ne livre pas la sienne et le bus système refuse `own` par défaut (`<deny own="*"/>`) ; sans elle bluetoothd échoue au démarrage | ADR-036 (J4) |
| `etc/pam.d/*` | chaînes PAM, dont `pam_systemd`, les services dédiés `yaor-auth` / `yaor-lock` / `yaor-login` ; réécritures de `chpasswd` / `newusers` / `chfn` / `chsh` (shadow installe « `password include system-auth` » — pile password vide, J1). **Pas de `systemd-user`** : la pile vendor `usr/lib/pam.d/systemd-user` (systemd) prime — celle de J0 omittaient `pam_systemd` (qui pose `$XDG_RUNTIME_DIR`) et cassait `user@<uid>` au boot ; supprimée en J2 | ADR-014, ADR-035 (J1/J2) |
| `etc/systemd/system/seatd.service` | siège seatd (`-g seat`) pour le backend libseat de la session desktop | ADR-024, ADR-035 |
| `etc/sudoers`, `etc/sudoers.d/00-wheel` | administration par le groupe `wheel` | ADR-012, ADR-014 |
| `etc/polkit-1/rules.d/49-yaor-udisks.rules` | actions `udisks2` pour `wheel` | ADR-014 |
| `etc/polkit-1/rules.d/50-yaor-network.rules` | contrôle réseau et réglages NetworkManager pour `wheel` — sans elle, la session (sans agent polkit) ne peut pas créer ni activer un profil Wi-Fi | ADR-036 (J4) |
| `etc/repart.d/*.conf` | schéma GPT (ESP, BIOS boot, slots A/B, `/var`) | ADR-015, REQ-SW-026 |
| `etc/sysupdate.d/10-root.transfer` | mise à jour de la racine par image (slots A/B) | ADR-015, REQ-SW-020 |
| `etc/sysupdate.d/20-boot.transfer` | mise à jour du **noyau** sur l'ESP (`yaor/vmlinuz-<v>`) | ADR-015, ADR-022 |
| `etc/systemd/system/yaor-slot.service` | essai du slot / retour arrière au démarrage | ADR-015 |
| `etc/systemd/system/yaor-slot-confirm.service` | confirmation du slot démarré | ADR-015 |

## Compléments de la phase de configuration

La phase de configuration système assure aussi ce qui n'est pas un simple
fichier :

- **activer les services (J4, ADR-036)** : `systemctl enable
  NetworkManager.service` (strict — porte `[Install]`) et `bluetooth.service`
  (non bloquant : l'activation D-Bus `org.bluez` couvre le cas), plus
  `yaor-slot.service` / `yaor-slot-confirm.service`. `systemd-networkd` et
  `iwd` sont **désactivés** — NetworkManager est le gestionnaire réseau
  unique (REQ-SW-024) ; `dbus.socket` et `systemd-logind.service` n'ont pas
  de section `[Install]` : leurs paquets les activent par des liens
  symboliques posés à l'installation ;
- **retirer iwd et ses configurations** du rootfs incrémental (binaire, unité,
  `/var/lib/iwd`, `/etc/iwd`, configurations networkd `/etc/systemd/network`,
  service D-Bus `net.connman.iwd`) — NetworkManager gère le filaire comme le
  Wi-Fi (ADR-036 D1) ;
- faire pointer **`/etc/resolv.conf`** vers
  `/run/systemd/resolve/stub-resolv.conf` (NetworkManager y adosse son DNS) ;
- créer le groupe **`wheel`** ;
- créer le compte desktop **`yaor`** (UID 1000 figé, groupe primaire
  homonyme, membre de `wheel` + `audio`/`video`/`render`/`input` + `seat`,
  mot de passe verrouillé — la session graphique s'ouvre par `PAMName=`,
  jamais en clair), le groupe **`seat`** (GID 995, socket seatd) et le
  marqueur de **linger** (`/var/lib/systemd/linger/yaor` : le gestionnaire
  utilisateur `user@1000` démarre au boot — runtime dir, bus D-Bus, audio
  `--global`) ; et l'unité **`yaor-session.service`** (session du compte :
  `User=yaor`, `PAMName=yaor-login`, `YAOR_LIBSEAT_BACKEND=seatd`,
  `XDG_RUNTIME_DIR=/run/user/1000`) ; `root` demeure le secours console
  (autologin tty1/ttyS0, ADR-014).

## Règles PAM

`pam_systemd.so` (fourni par systemd) est inclus dans `system-session` : sans
lui, `logind` ne suit pas les sessions, ce que `REQ-SW-021` impose. Le
changement de mot de passe utilise **yescrypt**, l'algorithme par défaut de
`libxcrypt` (présent au lot).

Trois services **dédiés** complètent les chaînes communes (ADR-035 décision
C, crate `yaor-auth`) :

- `yaor-auth` — vérification d'identité seule (agent polkit J1, opérations
  sensibles du bureau) : `auth` + `account`, pas de session ;
- `yaor-lock` — déverrouillage de l'écran verrouillé (J4) : même politique,
  fichier séparé pour faire évoluer la règle de verrouillage seule ;
- `yaor-login` — ouverture de session (J4, `yaor-sessiond` + greeter ; et
  dès J0 l'unité `yaor-session.service` via `PAMName=`) : `auth` +
  `account` + `session` (la pile de session enregistre la session auprès de
  `logind`).

Le compte `yaor` est **verrouillé** tant qu'aucun mot de passe n'est défini
: avec le drapeau `DISALLOW_NULL_AUTHTOK` passé par `yaor-auth`, une
identité sans jeton échoue (`PAM_AUTH_ERR`) — pas de contournement
silencieux.
