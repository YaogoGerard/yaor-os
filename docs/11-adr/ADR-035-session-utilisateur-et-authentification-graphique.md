# ADR-035 — Session utilisateur et authentification graphique

**Statut :** Accepté (implémentations : lots J0 et J1 ; la roadmap de
complétion fait foi dans `docs/01-product/07-roadmap-completion.md` — les
étiquettes « trousseau J3 / verrouillage J4 / capture J8 » de ce document
sont réalignées en J2 / J3 / J7 par l'ordre du porteur du 21/12/2026)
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
  jamais sa session). *(Correction J2, 21/12/2026 : ce fichier — sans
  `pam_systemd`, qui pose `$XDG_RUNTIME_DIR` — éclipsait la pile vendor
  `usr/lib/pam.d/systemd-user` (correcte) et `user@<uid>` échouait au boot
  depuis J0, masqué par le repli `dbus-daemon` de `yaor-session`.
  Supprimé en J2 ; la pile vendor prime.)* `yaor-login` porte la pile de
  session (`pam_systemd` via `system-session`, REQ-SW-021) ;
  l'authentification n'est jamais appelée par une unité (pile de session
  seule).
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

## Notes d'implémentation (lot J2, 21/12/2026)

Trousseau de clés `yaor-keyring` — **option B validée par le porteur le
21/12/2026** (API native d'abord ; le dialecte Secret Service freedesktop
est l'incrément J4) :

- **API native `org.yaor.keyring`** (bus de session, activation D-Bus
  standard — coût résident nul tant qu'aucun client n'appelle) : propriété
  `Locked`, `Unlock`/`Lock`, `AddItem`/`SearchItems`/`GetSecret`/
  `SetSecret`/`DeleteItem` ; recherche par attributs (égalité exacte —
  sémantique Secret Service) puis libellé (contient). Enquête du 21/12 :
  aucun provider Secret Service dans l'image, ni libsecret ni libgcrypt ;
  le dialecte de facto (gnome-keyring) exige des sessions DH
  (`dh-ietf1024-sha256-aes128-cbc-pkcs7`) et des `Prompt` asynchrones —
  sans client réel dans l'image pour valider la compatibilité aujourd'hui.
- **Crypto** (décision B) : argon2id (m=64 Mio/t=3/p=1 — pic transitoire à
  la déverrouillage seulement, ADR-031/E-10) + ChaCha20-Poly1305 ; coffre
  versionné `~/.local/share/yaor/keyring/login.ykr` (0600, écriture
  atomique, sérialisation binaire interne, secrets effacés au drop) ;
  **mot de passe unique** : vérifié PAM (`yaor-auth`, service `yaor-auth`)
  et dérivé pour la clé maîtresse (décision C — jamais en argv/env/journaux).
- **Invite GUI** : self-spawn `yaor-keyring --prompt` (yaor-app, pattern
  J1) — trois essais, annulation = erreur D-Bus ; le démon activé par D-Bus
  n'hérite pas l'environnement du compositeur : le socket Wayland de la
  session est détecté (`$XDG_RUNTIME_DIR/wayland-*`) et passé explicitement.
- **Auto-déverrouillage à la connexion** : hook conçu (note `daemon.rs`),
  implémentation J3 (le greeter détiendra le secret de session).

### Bugs latents dénichés par J2 (corrigés)

1. **UB `read_line` en release** (`yaor-auth::tty`, présent depuis J0) :
   écriture via `as_ptr()` d'un local **immuable** recasté en `*mut` —
   l'optimiseur release (LTO) présume la valeur initiale travers l'appel
   FFI opaque : `read_line` rendait des NUL au lieu du contenu du pipe
   (« conversation failed » → `PAM_AUTHTOK_ERR`). Invisible en debug
   (smoke J0 hôte) ; **le binaire de l'image (release) était cassé**.
   Correctif : `let mut` + `as_mut_ptr()` ; les tests unitaires existants
   ne le ratent qu'en profil **release** — leçon : tests release en QA.
2. **`user@<uid>` cassé depuis J0** : `/etc/pam.d/systemd-user` (J0, sans
   `pam_systemd` — qui pose `$XDG_RUNTIME_DIR`) **éclipsait** la pile
   vendor `/usr/lib/pam.d/systemd-user` (correcte, livrée par systemd) :
   « Trying to run as user instance, but $XDG_RUNTIME_DIR is not set » à
   chaque boot — masqué par le repli `dbus-daemon` de `yaor-session`.
   Correctif : fichier J0 supprimé (la pile vendor prime, `rm -f` dans
   configure-system car le rootfs est incrémental) ; `user@1000` actif,
   unités utilisateur (`dbus`, `pipewire`, `wireplumber`) lancées.
3. **`unix_chkpwd` non setuid** : Linux-PAM 1.7 (meson) l'installe 0755
   au lieu du 4755 traditionnel — authentification `pam_unix` non-root
   impossible (démon J2, futur `yaor-lock` J4). Correctif : `chmod 4755`
   dans la phase linux-pam + garde auto-réparatrice (stamp présent mais
   bit absent → phase refaite).
4. **Section d'activation D-Bus sensible à la casse** : `[D-Bus Service]`
   est silencieusement ignoré — le parseur attend `[D-BUS Service]`
   (« not provided by any .service files »). Correctif + garde-fou.

### Validation J2 (QEMU)

Hot-swap sur l'ISO desktop J1 puis **ISO finale** `2c37fd0c…` (commit
`96acbfa`) : **E2E 7/7** ; CLI (`init`/`add`/`list`/`search`/`show`/
`check`/`rm` — stdin pipé) ; D-Bus (activation, `Locked`, `Unlock` +
invite GUI, `AddItem`, `SearchItems` libellé + attributs — les deux
entrées CLI et D-Bus dans le même coffre, `GetSecret` → « secret »,
`Lock`, garde « trousseau verrouillé ») ; `user@1000` + unités utilisateur
au boot ; `chpasswd`/`passwd` ; sanity J1 (agent polkit). Hôte : 22 tests
`yaor-keyring` + 21 `yaor-auth` verts **en debug comme en release**
(rapport § 4j).

## Notes d'implémentation (lot J3, 21/12/2026)

Verrouillage et écran de connexion — **décisions du porteur** : D2 (pas de
démon `yaor-sessiond` en J3 : le greeter parle au compositor par SIGHUP et
au trousseau par D-Bus ; `yaor-sessiond` → J4), verrouillage automatique
par inactivité configurable **désactivé par défaut**, greeter = **fenêtre
yaor-app centrée** (pas un démon greeter dédié — D3).

- **`yaor-app` gagne un mode `session_lock`** : le shell demande un verrou
  (`ext-session-lock-v1`) et expose `Reply::unlock` (unlock_and_destroy).
  Défaut `false` : aucune incidence sur les apps existantes ; sans le
  global côté compositor, la fenêtre normale subsiste (dégradation
  silencieuse). **Surface dédiée au verrou** (run QEMU 1) : une wl_surface
  porte un rôle unique — la surface de la fenêtre xdg (déjà
  `xdg_surface`) ne peut pas devenir la surface de verrou (erreur
  protocole 2 « Surface already has a role ») ; le verrou dessine sur une
  surface dédiée, la fenêtre xdg restant non committée en mode verrou
  (invisible, jamais poussée à la taskbar) et committée seule sur le
  chemin de dégradation. Pas de frame avant le premier configure du
  verrou (`CommitBeforeFirstAck`/`DimensionsMismatch` — sctk ack avant le
  handler, qui dessine).
- **`yaor-lock`** (écran de verrou) : horloge/date (`localtime_r`),
  utilisateur, champ masqué ; PAM **`yaor-lock`** (identité seule — même
  politique que `yaor-auth`) sur fil dédié (libpam bloquant) ; le secret
  ne voyage que par la fermeture (`Arc<Mutex>`, effacé après l'appel —
  leçon E0382/J2, même pattern que `verify_password` du trousseau).
  Échap ne déverrouille pas (rien à annuler sur un écran de verrou).
- **Déclencheurs du verrouillage** : raccourci `keys.lock` (Mod+L),
  `yaor-ctl lock` (fichier trigger `$XDG_RUNTIME_DIR/yaor-lock-trigger` +
  SIGHUP — le fichier est le canal, le SIGHUP seul ne dit pas pourquoi il
  est arrivé), inactivité (`[session] idle-lock`, `idle_lock_after` 600 s
  par défaut ; inhibiteurs `idle-inhibit-v1` respectés). Tous passent par
  un **slot dédié du lanceur** : les déclencheurs se succèdent sans
  doublonner le client.
- **Déverrouillage d'urgence** (`keys.unlock`, Mod+Shift+L) : intercepté
  par le compositor MÊME session verrouillée (le client de verrou ne
  reçoit jamais la touche). Smithay ne déverrouille pas un client mort
  verrouillé et `locked_outputs` est `pub(crate)` — d'où le **patch
  smithay `forget_locked_outputs`** (`patches/smithay-0.7.0-session-lock-
  force-unlock.patch`, bloc idempotent dans `04` comme le patch scan-out) :
  sans lui, le verrou suivant échouerait sur « Output is already locked ».
  Le déverrouillage forcé arrête le client, oublie les sorties, libère le
  focus, redessine le bureau — **sans authentification** (porte de sortie
  du client mort et du mot de passe oublié ; décision J3 documentée,
  révisable J4 : clé de récupération). **Garde anti-session figée**
  (run QEMU 1) : un client de verrou mort verrouillé laisserait la
  session sans issue — le slot du lanceur dit si le client vit ; mort, le
  compositor force le déverrouillage (mêmes étapes que l'urgence) sans
  attendre le raccourci.
- **`yaor-greeter`** (écran de connexion) : fenêtre yaor-app centrée (D3),
  liste des utilisateurs de session (uid ≥ 1000, shell réel —
  `/etc/passwd`), horloge, champ masqué ; PAM **`yaor-auth`** (identité
  seule — la session logind est déjà ouverte par l'unité `yaor-session`,
  sémantique documentée, J4 la corrigera avec `yaor-sessiond` + pile
  `yaor-login`). Succès : fichier done (`$XDG_RUNTIME_DIR/yaor-greeter-
  done`) + `UnlockWithSecret` au trousseau (meilleur-effort) + SIGHUP au
  compositor → il sort du mode greeter et lance les surfaces du profil.
  Échap ne ferme jamais l'écran (porte de session) ; un greeter mort sans
  done est relancé par le lanceur (récolte 5 s).
- **Auto-déverrouillage du trousseau** (hook J2) : méthode D-Bus
  **`UnlockWithSecret(s)`** — le démon **re-vérifie PAM** (`yaor-auth`)
  avant d'ouvrir le coffre : jamais de contournement de l'authentification
  (décision C). Meilleur-effort côté greeter : un coffre absent (première
  connexion) ne bloque pas la session.
- **Mode greeter** : drapeau `/etc/yaor/greeter` → le script
  `yaor-session` exporte `YAOR_GREETER=1` → le lanceur ne démarre que
  `yaor-greeter`. **Autologin reste le défaut jusqu'à J4** (pas de
  drapeau = session directe, comportement historique). Le script nettoie
  done/trigger périmés à l'ouverture.
- **QA** : `e2e-suite.py` T7 (verrouillage : refus du mot de passe faux →
  PAM juste → bureau → urgence Mod+Shift+L) et T8 (mode greeter). Sendkey
  QEMU 11 : le Super est **`meta_l`** (`leftmeta`/`super` refusés — éprouvé
  sur la VM J2 vivante) ; mot de passe de test en chiffres seuls
  (indépendant de l'agencement clavier).

### Validation J3 (QEMU)

Cinq runs diagnostiques puis validation complète sur l'ISO finale
`d619a35b…` : **E2E 9/9** (T1–T6 + T5 papier + T7 + T8) et **battery
complète** (B1 Mod+L → déverrouillage clavier ; B2 coffre réel +
`UnlockWithSecret` faux → « Mot de passe incorrect. » / juste → `()` +
`Locked=false` ; B3 idle 15 s → verrouillage automatique → urgence →
restauration). Enseignements des runs :

- **Run 1 — surface dédiée** : conflit de rôle wl_surface (une surface =
  un rôle) — la fenêtre xdg ne peut pas porter le verrou ; surface
  dédiée + garde anti-session figée (filet de sécurité crash, avec délai
  de grâce de 150 ms pour laisser le dispatch traiter un
  `unlock_and_destroy` en vol).
- **Runs 2–3 — sortie du client** : `flush()` + fermeture immédiate
  laisse la déconnexion jeter `unlock_and_destroy` en vol (H2) — la
  session restait verrouillée, la garde ne rattrapait que le crash.
  Correctif au motif de l'exemple sctk `session_lock` : **`roundtrip()`**
  (un `wl_display.sync` dont le callback serveur n'arrive qu'après le
  traitement, par ordre, de tout ce qui précède). Journal de validation :
  « déverrouillage propre reçu » côté compositor, plus jamais « client de
  verrou mort » sur le chemin nominal.
- **Runs 4–5 — artifact 0x20** : capture screendump sous charge
  (llvmpipe/virtio-gpu) — 97 % de pixels à 0x20 bien que le rendu réel
  soit vérifié (98 % du panel). Le lecteur PPM du harness avalait
  par ailleurs les pixels `0x20` légitimes (« tout whitespace » après
  maxval) — `read_ppm` corrigé (un seul délimiteur) ; T7 rendu **tolérant
  à l'artifact** (détecté et signalé, non bloquant). À investiguer
  (candidat J4) : artifact de capture vs scan-out réel.
- **Battery B1 — saisie prématurée** : des touches envoyées avant que la
  surface de verrou soit établie/focalisée sont perdues → mot de passe
  faux (PAM refuse correctement). Calme de 6 s avant saisie, 0,5 s entre
  touches (0,3 s corrompait sous charge — suite).

## Conséquences

- **Positives :** conformité `REQ-SW-021/023` ; socle direct pour J1 (polkit), J2
  (trousseau), J3 (verrouillage/connexion) — étiquettes réalignées sur la
  numérotation canonique J1–J8 (cf. roadmap) ; séparation des responsabilités root /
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
- **Suivi J2 (21/12/2026) :** trousseau `yaor-keyring` **implémenté et
  validé en QEMU** — hot-swap (débogage, quatre correctifs latents : UB
  release `yaor-auth`, `user@<uid>` J0, `unix_chkpwd` setuid, activation
  D-Bus) puis **E2E 7/7 + battery complète sur l'ISO finale** `2c37fd0c…`
  (commit `96acbfa`, rapport § 4j).
- **Suivi J3 (22/12/2026) :** verrouillage et écran de connexion
  **implémentés et validés en QEMU** — cinq runs diagnostiques (surface
  dédiée, garde anti-session figée, `roundtrip` de sortie — H2, artifact
  0x20 toléré) puis **E2E 9/9 (T7 verrouillage, T8 greeter) + battery
  complète sur l'ISO finale** `d619a35b…` (commit `a03e098` + correctifs,
  rapport § 4k). L'authentification PAM réelle est désormais validée de
  bout en bout (verrou, greeter, `UnlockWithSecret`). Prochain lot : J4
  (réseau) — `yaor-sessiond` (garde le hook d'auto-déverrouillage du
  trousseau) et l'investigation artifact-vs-scan-out 0x20 y sont greffés.
