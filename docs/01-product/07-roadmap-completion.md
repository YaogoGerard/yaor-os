# Roadmap de complétion du bureau — chantiers J1 à J8

**Statut :** Référence — établie par le porteur le 21/12/2026.
**Objet :** « Pour un bureau utilisable tous les jours » — l'ordre ci-dessous
est l'ordre d'attaque. Chaque chantier se livre reconstruit (ISO), validé en
QEMU (E2E + spécifique au lot) et documenté (rapport de test).

## Contexte

Le dépôt référencait une « roadmap de complétion » (ADR-014, ADR-034,
ADR-035, rapport de test) sans jamais la contenir. Le présent document en
fait foi : ordre, périmètre, avancement, audit d'état. Les étiquettes de
lots d'ADR-035 (trousseau « J3 », verrouillage « J4 », capture « J8 »)
sont **réalignées** sur la numérotation canonique J1–J8 ci-dessous — J0
(socle session/PAM, antérieur à cette liste) conserve son numéro.

## Ordre canonique

| Lot | Objet | État |
|---|---|---|
| J0 | Socle session/PAM : compte `yaor` (UID 1000), PAM dédié, seatd, linger | ✅ livré 20/12/2026 (`1e7ae9a`, rapport § 4h) |
| J1 | Agent polkit : `yaor-polkit-agent` (bus système, dialogue yaor-app, helper setuid, surveillant polkitd) | ✅ livré 21/12/2026 (`32e467c` + `ee1dd00`, rapport § 4i) |
| J2 | Trousseau de clés : API native `org.yaor.keyring` (option B — dialecte Secret Service → J4) | ✅ livré 21/12/2026 (`96acbfa`, rapport § 4j) |
| J3 | Verrouillage et écran de connexion : `yaor-lock` (ext-session-lock-v1) + `yaor-greeter` | ✅ livré 22/12/2026 (`a03e098` + correctifs, rapport § 4k) |
| J4 | Réseau : NetworkManager et Bluetooth | ✅ livré 22/12/2026 (`ecf843f`→`7301254`, rapport § 4l) |
| J5 | Audio : contrôle PipeWire par application/périphérique | à venir |
| J6 | Montage USB et corbeille (côté utilisateur) | à venir |
| J7 | Outil de capture d'écran | à venir |
| J8 | Protocoles manquants (compositor) | à venir |

## Détail par chantier

### J2 — Trousseau de clés

Les navigateurs, Git et les clients mail (via libsecret) dépendent de
l'API **Secret Service freedesktop** (`org.freedesktop.secrets`) ;
NetworkManager (J4) y stockera les PSK Wi-Fi. **Décision du porteur
(21/12/2026, option B)** : J2 livre d'abord l'**API native YAOR**
(`org.yaor.keyring`) — le dialecte Secret Service freedesktop (sessions
DH gnome-keyring, `Prompt` asynchrones) devient l'incrément J4, quand un
client réel (NetworkManager) permettra de valider la compatibilité ;
l'enquête du 21/12 a montré qu'aucun provider ni libsecret/libgcrypt
n'est dans l'image. Le trousseau :

- crate `yaor-keyring` : démon (activation D-Bus standard), CLI de
  gestion, invite GUI (squelette yaor-app, pattern J1) ;
- crypto au repos : **argon2id** (KDF, m=64 Mio/t=3/p=1 — pic transitoire à
  l'ouverture seulement, rien de résident : ADR-031, E-10) +
  **ChaCha20-Poly1305** (AEAD) ; crates RustCrypto venduedées par
  `01_download.sh` (décision B ADR-035, builds hors-ligne ADR-016/018) ;
- ouverture : mot de passe **vérifié par PAM** (`yaor-auth`, service
  `yaor-auth`) **et** dérivé pour la clé maîtresse — un seul secret, jamais
  en argv/env/journaux (décision C ADR-035) ;
- auto-déverrouillage à la connexion : hook conçu en J2, implémenté en J3
  (le greeter détiendra le secret de session) ;
- coffre : fichier chiffré versionné sous
  `~/.local/share/yaor/keyring/` (0600, écriture atomique).

### J3 — Verrouillage et écran de connexion

**Périmètre ajusté (décisions D2/D3 du porteur, 21/12 — ADR-035 notes
J3)** : pas de démon `yaor-sessiond` en J3 (→ J4) ; le greeter parle au
compositor par SIGHUP et au trousseau par D-Bus ; greeter = fenêtre
yaor-app centrée ; verrouillage automatique par inactivité configurable,
**désactivé par défaut**.

- `yaor-app` gagne un mode `session_lock` (socle) ; `yaor-lock`
  (écran de verrou : horloge, utilisateur, champ masqué) vérifie PAM
  (`yaor-lock`, identité seule) sur fil dédié ;
- déclencheurs : Mod+L, `yaor-ctl lock` (fichier trigger + SIGHUP),
  inactivité (`[session] idle-lock`, `idle_lock_after` 600 s par défaut,
  inhibiteurs `idle-inhibit-v1` respectés) — slot dédié du lanceur (pas
  de doublon) ;
- **déverrouillage d'urgence** Mod+Shift+L : intercepté par le
  compositor même verrouillé, sans authentification (client de verrou
  mort — smithay ne déverrouille pas —, mot de passe oublié) ; patch
  smithay `forget_locked_outputs` (le protocole n'a pas de déverrouillage
  serveur) ;
- `yaor-greeter` : drapeau `/etc/yaor/greeter` → seul client de la
  session (liste des utilisateurs uid ≥ 1000, PAM `yaor-auth`) ; succès →
  fichier done + `UnlockWithSecret` au trousseau (**re-vérification PAM
  obligatoire**) + SIGHUP → bureau. **Autologin reste le défaut jusqu'à
  J4** ;
- QA : E2E T7 (verrouillage complet + urgence) et T8 (mode greeter) ;
  sendkey QEMU 11 : Super = `meta_l`.

### J4 — Réseau : NetworkManager et Bluetooth

**Livré** (décisions D1–D6 du porteur, ADR-036) :

- **NetworkManager, gestionnaire unique** (D1) : Ethernet **et** Wi-Fi, DHCP
  inclus ; `systemd-networkd` et `iwd` retirés de l'image (un seul démon
  réseau — REQ-SW-024) ; `systemd-resolved` conservé comme backend DNS.
  Wi-Fi délégué à `wpa_supplicant` (D2) ; secrets dans `system-connections`
  (D3 — le dialecte Secret Service `org.freedesktop.secrets` est un
  incrément dédié, pas un prérequis du Wi-Fi) ;
- **VPN : WireGuard seul** (D5) : module noyau `CONFIG_WIREGUARD` +
  `wireguard-tools` (`wg`, `wg-quick`) ; OpenVPN/strongSwan au backlog ;
- **Bluetooth** (D6) : `bluez` (`bluetoothd`, API `org.bluez`) + applet dans
  le centre de contrôle — marche/arrêt de l'adaptateur, recherche, liste des
  appareils (connecter/déconnecter/appairer) et **dialogue d'appairage**
  porté par un agent `org.bluez.Agent1` (capacité `KeyboardDisplay`, refus
  sans réponse de l'utilisateur — jamais d'acceptation automatique). Les
  profils audio (A2DP/HSP/HFP) restent à J5 ;
- **`yaor-sessiond`** (D4) : démon utilisateur minimal qui **verrouille** le
  trousseau à la suspension (`PrepareForSleep` de logind) et à la fin de
  session ; l'ouverture reste au greeter (J3, `UnlockWithSecret`).

Côté code, `yaor-sys` parle au D-Bus de NetworkManager et de BlueZ
(`zbus::blocking`, backend injectable pour les tests) : les appelants
(`yaor-center`, `yaor-settings`) ont conservé leur interface. Le centre de
contrôle a gagné une 5e tuile « Bluetooth », sa section et son dialogue
d'appairage ; sa boucle d'événements se réveille désormais (`poll` sur le fd
Wayland, cadence 150 ms) pour voir arriver les demandes de l'agent.

### J5 — Audio : PipeWire par application/périphérique

pipewire/wireplumber sont globaux depuis J0 ; il manque le contrôle
**par flux** (volume/muette par application) et le **routage par
périphérique** — côté daemon comme côté applet panneau.

### J6 — Montage USB et corbeille

Le démon `udisks2` est présent (c'est son action polkit a validé J1) ;
il manque le côté utilisateur : auto-montage des supports amovibles
(mount + notification), démontage propre. Corbeille : spec XDG Trash
(`~/.local/share/Trash`, `basetrashinfo`), intégration `yaor-explorer`.

### J7 — Outil de capture

Capture d'écran avec interface ; la décision E ADR-035 borne la v1 à une
sortie en mode interactif (pas de capture vidéo ni de portal).

### J8 — Protocoles manquants (compositor)

`wlr-output-management` (kanshi/nwg-displays), contrôle gamma (veilleuse),
`cursor-shape` (curseur par application), `tearing-control` (jeux) — et le
reste de la parité Hyprland (backlog ci-dessous).

## Audit d'avancement (21/12/2026)

Ce que le desktop gère **déjà** : compositeur (XWayland, verrouillage côté
protocole, inactivité, layer-shell, dmabuf, décorations) ; panneau/centre
(volume amixer, Wi-Fi iwctl, veille) ; identité et élévation (J0/J1 :
compte `yaor`, PAM, agent polkit avec dialogue de mot de passe) ; udisk2
(démon), pipewire/wireplumber (démons globaux).

| Manque (audit porteur) | Rattachement |
|---|---|
| Écran de connexion ; programme de verrouillage (protocole seul) | J3 |
| Trousseau de clés (navigateurs, Git, clients mail) | J2 |
| NetworkManager, VPN, Ethernet avancé, Bluetooth | J4 |
| Montage automatique des clés USB, corbeille | J6 |
| Impression CUPS ; contrôle audio par app/périphérique | J5 (audio) ; CUPS : backlog |
| Veilleuse (réchauffement des couleurs) | J8 (gamma) |
| Interface de capture (protocole seul) | J7 |
| Recherche sans index de fichiers | backlog |
| AT-SPI (lecteur d'écran, loupe, clavier visuel) | backlog (ADR-006) |
| Navigateur, mail/agenda, lecteur multimédia, archives | backlog |
| Mises à jour, boutique/Flatpak, assistant 1re config (`yaor-install` à auditer) | backlog |

## Au-delà des 8 chantiers (backlog, sans numéro J)

- **Parité Hyprland** : dispositions multiples (dwindle, master), fenêtres
  en onglets, espaces scratchpad, règles de fenêtres, raccourcis par modes
  (submaps), courbes d'animation configurables, socket IPC avec flux
  d'événements pour scripts ; flou GPU (le « verre »), ombres, HDR et
  gestion des couleurs.
- **Confort** : veilleuse, index de fichiers, capture (cf. J7/J8).
- **Accessibilité** : AT-SPI (ADR-006) — lecteur d'écran, loupe, clavier
  visuel.
- **Applications** : navigateur, mail/agenda, lecteur multimédia,
  gestionnaire d'archives.
- **Cycle de vie** : mises à jour (slots A/B — REQ), boutique/Flatpak,
  assistant de première configuration.
- **Impression** : CUPS.

## Références

- ADR-035 (session, identité, décisions B/C/E), ADR-031 (Rust sous
  contrainte RAM), ADR-016/018 (build hors-ligne, vendoring), ADR-014
  (sessions/comptes/services), ADR-006 (accessibilité).
- Rapport de test : `docs/06-testing/03-test-report.md` (§ 4h J0, § 4i J1).