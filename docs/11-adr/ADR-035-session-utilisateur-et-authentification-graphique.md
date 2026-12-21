# ADR-035 — Session utilisateur et authentification graphique

**Statut :** Accepté (implémentation : lot J0 de la roadmap de complétion)
**Date :** 20/12/2026
**Décisionnaire(s) :** Porteur du projet (décisions A à E validées le 20/12/2026)
**Décisions liées :** ADR-004 (init systemd), ADR-014 (sessions, comptes et services),
ADR-018/019 (vendoring et toolchain Rust), ADR-025 (sécurité de session graphique),
ADR-031/034 (clients natifs du bureau)

## Contexte

La session graphique v0.2–v0.7 tourne en **root autologin** : `yaor-session.service`
démarre le compositor après l'autologin console, `HOME=/root`, runtime `/run/user/0`,
bus utilisateur root. C'est suffisant pour le banc QA (instance unique du compositor,
sept tests E2E), mais cela bloque le lot de complétion :

- `REQ-SW-021` impose que toute session s'appuie sur `systemd-logind` ; `REQ-SW-023`
  et la décision #15 imposent un système multi-utilisateur POSIX ;
- l'agent polkit (J1) a besoin d'une identité utilisateur pour élever des privilèges ;
- le trousseau (J3), le verrouillage et l'écran de connexion (J4) supposent un compte
  propriétaire et une authentification PAM ;
- l'AT-SPI et le bus D-Bus utilisateur (ADR-006, ADR-014) visent la session de
  l'utilisateur, pas celle de root.

L'ADR-014 a réintroduit la couche session (D-Bus, logind, PAM, polkit) au jalon v0.2 ;
la présente ADR tranche le **modèle de compte et d'authentification graphique** qui
manquait pour aller au bout.

## Options envisagées

- **Conserver root autologin indéfiniment** — impossible : viole `REQ-SW-021/023`,
  bloque polkit, trousseau, verrouillage et connexion.
- **Pile Linux standard** (compte dédié + `systemd-logind` + PAM + `systemd --user` +
  polkit) — cohérente avec l'ADR-004 (systemd) et l'ADR-014, nécessaire aux chantiers
  J1/J3/J4.
- **Gestionnaire de session maison** — disproportionné (même arbitrage que l'ADR-014).

## Décision

1. **Compte desktop non-root `yaor`** (décision A). UID numérique figé à l'implémentation
   (proposition : 1000), groupe primaire homonyme, membre de `wheel` et des groupes
   matériels nécessaires (`audio`, `video`, `render`, `input`, …). La session est gérée
   par `systemd-logind` + `systemd --user` (`XDG_RUNTIME_DIR=/run/user/<uid>`,
   `HOME=/home/yaor`, bus D-Bus utilisateur). `root` reste disponible en secours console
   (getty) ; un mode **autologin configurable** est conservé pour le live et les bancs
   QA (l'unité `yaor-session` bascule sur le compte `yaor`, avec repli documenté root
   pour la console de secours et le banc E2E tant que J4 n'est pas livré).
2. **Dépendances J0 vendues hors-ligne** (décision B). `zbus`/`zvariant` (D-Bus
   asynchrone : logind, polkit, portails futurs) et les crates crypto/PNG nécessaires
   (trousseau, verrouillage, capture) sont ajoutées au workspace des composants et
   vendues par `scripts/01_download.sh` — seul accès réseau du pipeline, versions
   épinglées dans `Cargo.lock`, build hors-ligne ensuite (ADR-016/018/019).
3. **Bibliothèque d'authentification partagée `yaor-auth`** (décision C). Crate du
   workspace au-dessus de la `libpam` déjà présente dans l'image : politique et UI de
   saisie mutualisées par l'agent polkit (J1), le verrouillage (J4) et la connexion
   (J4). Fichiers PAM dédiés : `yaor-auth` (vérification d'identité), `yaor-lock`
   (déverrouillage), `yaor-login` (ouverture de session). **Aucun secret en argv, en
   variable d'environnement ni dans les journaux.** L'authentification polkit passe par
   un `polkit-agent-helper-1` dédié, distinct de `yaor-auth`.
4. **Verrouillage puis connexion natifs** (décision D). Écran de verrouillage
   `yaor-lock` sur `ext-session-lock-v1` + `ext-idle-notify-v1` (côté compositor déjà
   exposés — ADR-031, état d'avancement), puis gestionnaire de connexion natif
   (`yaor-sessiond` + greeter). Le mode autologin configurable (décision A) couvre le
   live et les tests.
5. **Périmètre** (décision E). `xdg-desktop-portal` reste hors du périmètre immédiat ;
   la capture v1 (J8) se limite à une sortie en mode interactif ; VPN et OBEX sont hors
   périmètre.

## Notes d'implémentation (lot J0, 20/12/2026)

Mise en œuvre concrète de la décision A, validée par les contraintes du
compositor YAOR :

- **Compte `yaor`** : UID 1000 figé, groupe primaire homonyme, membre de
  `wheel` + `audio`/`video`/`render`/`input` + **`seat`** (GID 995, novo —
  accès à la socket seatd), mot de passe **verrouillé** (la session
  s'ouvre par `PAMName=`, jamais en clair ; le mot de passe sera défini par
  l'utilisateur en J1/J4). Linger activé (`/var/lib/systemd/linger/yaor`) :
  `user@1000.service` (gestionnaire utilisateur) démarre au boot —
  `/run/user/1000`, bus D-Bus de session et audio `--global` (pipewire /
  wireplumber) sans session de connexion.
- **Siège : seatd pour la session desktop.** La session PAM d'une unité
  système (`PAMName=yaor-login`) n'a pas de VT — donc pas de siège logind ;
  `yaor-session.service` fixe `YAOR_LIBSEAT_BACKEND=seatd` (chemin
  déterministe, déjà éprouvé en v0.3). La socket seatd est posée en
  `root:seat 0770` (`seatd -g seat`). Le backend **logind** reste le défaut
  du compositor pour les sessions de connexion (console root, puis J4) ;
  `user-runtime-dir@1000.service` (oneshot sans PAM) est réclamé en
  `Wants=`/`After=` de l'unité en garantie du runtime dir.
- **PAM** : `yaor-auth` / `yaor-lock` / `yaor-login` (services dédiés,
  chaînes communes `system-*`) + **`systemd-user`** (pile du gestionnaire
  utilisateur — sans elle, `other` refuse tout et `user@<uid>` n'ouvre
  jamais sa session). `yaor-login` porte la pile de session
  (`pam_systemd` via `system-session`, REQ-SW-021) ; l'authentification
  n'est jamais appelée par une unité (pile de session seule).
- **Crate `yaor-auth`** : FFI libpam manuel (Linux-PAM 1.7), conversation
  à rappel Rust `'static` (frontière C : `*mut Box<Prompt>`), secret effacé
  au mieux (`conversation::scrub`), résultats typés + messages français,
  `DISALLOW_NULL_AUTHTOK`. CLI `yaor-auth check <service> <user>` (saisie
  tty écho coupé). `zbus 5.19`/`zvariant 5.15` vendus (décision B) —
  consommation J1/J4.
- **Banc QA** : la session graphique tourne sous `yaor` — `qa/e2e-suite.py`
  utilise `RT=/run/user/1000` et `HOME=/home/yaor` pour `yaor-ctl`
  (résolution de configuration par HOME — `yaor-config::candidate_paths`) ;
  `qa/qa-components.sh` retombe sur le bus de `/run/user/1000`. Le shell
  série reste root (autologin ttyS0, repli console ADR-014).

## Notes d'implémentation (lot J1, 21/12/2026)

Agent polkit `yaor-polkit-agent` (crate dédié, slot `agent` du lanceur dans
les trois profils) :

- **Mécanique polkit 124** (validée dans les sources) : l'agent exporte
  `org.freedesktop.PolicyKit1.AuthenticationAgent` sur le **bus système** et
  s'enregistre via `RegisterAuthenticationAgent` avec le sujet
  `("unix-session", {"session-id": …})` (seule clé attendue ; polkit résout
  le sujet de chaque vérification vers sa session). `BeginAuthentication` :
  l'agent conduit la conversation — **le helper setuid de polkit**
  (`polkit-agent-helper-1`, service PAM `polkit-1`) fait l'authentification
  PAM et rappelle `AuthenticationAgentResponse2` en cas de succès ; l'agent
  répond par le vide (conversation en cours) ou par une erreur D-Bus
  (annulation/échec/délai). Le cookie voyage par stdin du helper (jamais
  argv). La crate `yaor-auth` n'est pas appelée par ce flux — elle reste le
  socle d'identité de J4 (`yaor-lock`, greeter) ; son CLI gagne un module
  `tty` partagé (saisie écho coupé, testée pty/pipe).
- **Dialogue** : self-spawn `yaor-polkit-agent --prompt` — fenêtre yaor-app
  (squelette J0), champ masqué pour les invites PAM, texte visible pour les
  demandes non secrètes, Échap/fenêtre fermée = annulation. Délai global
  **180 s** : au-delà, `request_cancel()` tue le helper et l'appel répond
  « authentification expirée ». Pas de retry dans le dialogue en v1 : un
  mot de passe faux ferme le dialogue (le challenge polkit est unique —
  l'appelant relance l'action).
- **Surveillant polkitd** : au redémarrage de polkitd, sa table
  `sujet → agent` est vidée ; un fil surveille `NameOwnerChanged`
  (`org.freedesktop.PolicyKit1`) et **ré-enregistre** l'agent dès que le nom
  réapparaît (sinon plus aucune authentification jusqu'au prochain départ de
  session). polkit refuse le doublon pour un sujet — l'erreur est journalisée.
- **Hazard amont polkit (documenté, non corrigé)** : `push_subject`
  (`polkitbackendduktapeauthority.c`) fait `g_assert_not_reached()` sur un
  sujet `unix-session` associé à une action enregistrée — abort de polkitd.
  Le flux udisks réel n'est **pas** touché (sujet `system-bus-name`) ; le
  hazard reste latent pour tout futur client polkit YAOR passant un sujet
  session. Décision patch vs. avoidance : reportée au porteur.
- **Correctifs PAM découverts en J1** : (1) `system-password` portait
  `try_first_pass use_authtok` — sans jeton déposé en amont, `use_authtok`
  fait échouer `pam_get_authtok()` **sans invite** (`PAM_AUTHTOK_ERR`,
  « Authentication token manipulation error ») : `chpasswd`/`passwd`/
  `newusers` cassés ; (2) shadow installe ses propres `/etc/pam.d/*` avec
  « `password include system-auth` » — or `system-auth` ne porte qu'une
  ligne auth : pile password **vide**. Corrigé : `system-password`
  épurée (`pam_unix.so yescrypt shadow`) + `chpasswd`/`newusers`/`chfn`/
  `chsh` réécrits dans `config/rootfs` (la copie config prime sur les
  paquets). Observation : shadow installe `chfn`/`chsh` **setuid root** —
  hors elevation sudo-rs, à arbitrer (suppression ?).
- **Correctif annulation/délai** : le fil travail récoltait `prompt.wait()`
  avec stdin de l'invite encore ouvert — hors succs/échec PAM (annulation,
  helper mort, délai), l'invite restait orpheline à l'écran et le fil
  bloqué jusqu'au délai. Le nettoyage ferme stdin (`drop`) : l'invite
  reçoit Eof et se ferme d'elle-même.
- **Validation** (QEMU, binaire + PAM posés par hot-swap sur l'ISO J1) :
  enregistrement, authentification yescrypt bout en bout (`tmpauthz`),
  annulation (~4 s, plus d'orphelins), délai 180 s (nettoyage complet,
  agent vivant), ré-authentification après délai, ré-enregistrements
  polkitd ×4, `chpasswd`/`passwd` yescrypt. Hôte : 25 tests
  `yaor-polkit-agent` + 21 `yaor-auth` verts. Puis **E2E 7/7 + battery
  complète sur l'ISO finale** `1417b8cf…` (rapport § 4i).

## Conséquences

- **Positives :** conformité `REQ-SW-021/023` ; socle direct pour J1 (polkit), J3
  (trousseau), J4 (verrouillage/connexion) ; séparation des responsabilités root /
  utilisateur propre à `systemd --user` ; surface d'authentification unique et testable
  (`yaor-auth`).
- **Négatives / risques :** UID/groupes figés à justifier dans l'image (migration
  possible des homes ultérieure) ; fichiers PAM à maintenir et à tester ; la migration
  de `yaor-session` touche le banc QA (les sept tests E2E tournent aujourd'hui en root
   autologin — le mode secours doit rester vert jusqu'à J4) ; reconstruction d'image et
   revalidation E2E requises.
- **Suivi :** lot J0 **implémenté et validé le 20/12/2026** — hôte : 53 suites
  vertes dont 18 tests `yaor-auth` + doctest ; QEMU : **7/7 E2E PASS** sur la
  session `yaor` (rapport § 4h de `docs/06-testing/03-test-report.md`, ISO
  desktop `fb0d3a44…`) ; ADR-014 complété (note).
- **Suivi J1 (21/12/2026) :** agent polkit `yaor-polkit-agent`
  **implémenté et validé en QEMU** — hot-swap (débogage, deux correctifs)
  puis **E2E 7/7 + battery complète sur l'ISO finale** `1417b8cf…`
  (commit `32e467c`, rapport § 4i).
  Prochain lot : J4 (`yaor-lock`, `yaor-sessiond` + greeter —
  l'authentification PAM réelle via `yaor-auth` sera validée là, le compte
  `yaor` étant verrouillé par conception en J0/J1).
