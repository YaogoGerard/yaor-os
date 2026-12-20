# Cas de test : YAOR OS

> **Version** 0.9 · **Statut** Brouillon · **Dernière mise à jour** 10/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Chaque cas est détaillé (préconditions, étapes, résultat attendu) avant exécution. Le
résumé ci-dessous donne la couverture ; la matrice complète est dans
`02-requirements/03-traceability.md`.

## Résumé de la couverture

| Test | Exigence |
|---|---|
| TEST-SYS-001 | REQ-SW-001 |
| TEST-ARCH-001 | REQ-SW-002 |
| TEST-ARCH-002 | REQ-SW-003 |
| TEST-ARCH-003 | REQ-SW-004 |
| TEST-ARCH-004 | REQ-SW-014 |
| TEST-GFX-001 | REQ-SW-005 |
| TEST-GFX-002 | ADR-024, REQ-SW-005 (pile) |
| TEST-GFX-003 | ADR-005, REQ-SW-005 (compositor), ADR-022, HRS-HW-003 |
| TEST-GFX-004 | ADR-005, REQ-SW-005 (compositor), ADR-024 |
| TEST-GFX-005 | REQ-NF-012 (parité CPU↔GPU) |
| TEST-AUD-001 | ADR-024, REQ-SW-033 |
| TEST-DESK-001 | REQ-SW-006 |
| TEST-DESK-002 | REQ-SW-007 |
| TEST-WS-002 | REQ-SW-034 |
| TEST-PLUGIN-001 | REQ-SW-011 |
| TEST-A11Y-001 | REQ-SW-012 |
| TEST-A11Y-002 | REQ-SW-013 |
| TEST-A11Y-003 | REQ-NF-003 (contraste) |
| TEST-NET-001 | REQ-SW-024 |
| TEST-NET-002 | REQ-SW-024 |
| TEST-NET-003 | REQ-SW-024 |
| TEST-SESS-001 | REQ-SW-021 |
| TEST-SESS-002 | REQ-SW-023 |
| TEST-SESS-003 | REQ-SW-023 |
| TEST-STOR-001 | REQ-SW-025 |
| TEST-STOR-002 | REQ-SW-025 |
| TEST-INST-001 | REQ-SW-019 |
| TEST-INST-002 | REQ-SW-026 |
| TEST-UPD-001 | REQ-SW-020 |
| TEST-SEC-001 | REQ-SW-022 |
| TEST-SEC-002 | REQ-NF-005, REQ-NF-006 |
| TEST-CONFIG-001 | REQ-SW-015 |
| TEST-CONFIG-002 | REQ-NF-009, REQ-SW-007, REQ-SW-034 (profil à chaud) |
| TEST-BUILD-001 | REQ-SW-016, HRS-HW-001 |
| TEST-BUILD-002 | REQ-NF-011 (build hors ligne) |
| TEST-BOOT-001 | REQ-SW-017, HRS-HW-004, HRS-HW-005 |
| TEST-HW-002 | HRS-HW-002 |
| TEST-TRACE-001 | REQ-SW-018 |
| TEST-UI-001 | REQ-SW-008 |
| TEST-UI-002 | REQ-SW-009 |
| TEST-UI-003 | REQ-SW-010 |
| TEST-UI-004 | REQ-SW-009, REQ-SW-010 |
| TEST-UI-005 | REQ-SW-027, REQ-SW-028 |
| TEST-UI-006 | REQ-SW-029 |
| TEST-UI-007 | REQ-SW-030 |
| TEST-KEYS-001 | REQ-SW-031 |
| TEST-PERF-001 | REQ-NF-001, REQ-NF-002, HRS-HW-007 |
| TEST-REL-001 | REQ-NF-007 |
| TEST-COMPAT-001 | REQ-NF-008 |
| TEST-COMPAT-002 | REQ-SW-032 |

## Cas détaillés (v0.1 → v0.8)


### TEST-SYS-001 — Linux Kernel
**Vérifie :** REQ-SW-001

Construire l'image, démarrer dans QEMU et vérifier que le noyau démarre.

### TEST-ARCH-001 — Réutilisation
**Vérifie :** REQ-SW-002

Examiner les composants sélectionnés et vérifier qu'une solution existante adaptée est utilisée lorsqu'elle est disponible.

### TEST-ARCH-002 — Préférence Rust
**Vérifie :** REQ-SW-003

Recenser les composants retenus et vérifier que, pour chaque besoin où une implémentation
Rust mature existe, celle-ci est privilégiée ou le choix contraire est justifié par un ADR.

### TEST-ARCH-003 — Justification des réimplémentations
**Vérifie :** REQ-SW-004

Recenser les composants développés par YAOR et vérifier que chacun remplace une solution
existante de façon documentée et justifiée (ADR, `component-selection`).

### TEST-ARCH-004 — Remplaçabilité
**Vérifie :** REQ-SW-014

Remplacer un composant externe (par exemple le fournisseur DNS) et vérifier qu'aucune autre
couche ne nécessite de modification majeure.

### TEST-GFX-001 — Compositor
**Vérifie :** REQ-SW-005

Démarrer l'environnement graphique, ouvrir une fenêtre, puis la déplacer et la redimensionner.

Statut v0.3 (QA `t-anvil.py`, build ISO courante) : fenêtre ouverte ✓ (client
`waytest` mappé, screendump avec contenu client, focus clavier au clic) ;
entrées livrées ✓ (injection QMP PS/2 + touches) ;
déplacement/redimensionnement ✓ — anvil arme ses grabs serveur sur les
requêtes xdg interactives du client (alternance : 1re pression interactive
livrée = `move`, 2e = `resize` ; run vert virtio : 507 px de déplacement
mesuré au scanout + 8 buffers recréés ; repli simpledrm : 13/13).

Statut v0.4 (session de référence → compositor YAOR) : le périmètre commun
(REQ-SW-005 partie compositor) est désormais démontré **sur le compositor
livré** — fenêtre ouverte et rendue, déplacement/redimensionnement, entrées
souris/clavier : voir TEST-GFX-003 (statuts étapes 2, 3 et 5 ci-dessous ;
`t-yaor-comp` 16/16, `t-yaor-comp-wm` 23/23, `t-yaor-sess` 6/6). La session
de référence anvil reste dans le live comme repli de validation (ADR-005).

### TEST-GFX-002 — Pile graphique et session de référence (v0.3)
**Vérifie :** ADR-024, REQ-SW-005 (partie pile)

Sous QEMU : le KMS prend l'affichage au boot (fbcon) ; la session de référence
(compositor d'exemple Smithay) s'ouvre sur KMS, initialise une surface EGL/GLES2 via
mesa (softpipe), reçoit les événements libinput (déplacement d'un objet au
pointeur, frappe clavier) et redonne proprement la main à la console (bascule VT).
La validation couvre virtio-gpu et le repli `simpledrm`.

Statut v0.3 : **vert** — `t-gfx-live.py` 8/8, `t-anvil.py` 12/12 (virtio),
repli `t-anvil-simpledrm.py` 13/13 (le rendu est softpipe, cf.
`evidence-graphics.md`) ; les événements livrés au client de validation
`waytest` font foi pour le chemin libinput → compositor → client.

### TEST-GFX-003 — Compositor YAOR (v0.4)
**Vérifie :** ADR-005, REQ-SW-005 (partie compositor), ADR-022

Le compositor propre à YAOR (`yaor-compositor`) est livré dans le live et tient
une session KMS réelle : siège obtenu via libseat en **mode logind** (v0.4
étape 5 ; repli `seatd` documenté), maître DRM, socket
Wayland publiée, client `waytest` connecté et fenêtre mappée au scanout, sortie
propre sur SIGTERM avec restauration de l'état CRTC et remise du maître.

Statut v0.4 (étape 2, session) : **vert** — `t-yaor-comp.py` 16/16 (virtio-gpu)
et `t-yaor-comp-simpledrm.py` 18/18 (repli `-vga std`), RC=0 : session KMS,
socket Wayland, client mappé au scanout, console restituée après SIGTERM
(screendump fbcon) et maître DRM rendu sans erreur de permission.

Statut v0.4 (étape 5, sessions) : **vert** — harnais dédié `t-yaor-sess.py`
**6/6, RC=0** : siège via libseat en mode **logind** (défaut — systemd-logind
et `dbus.socket` actifs, session logind à siège résolue puis reprise,
journal « backend de siège : logind », socket Wayland publiée, aucune
erreur d'ouverture), SIGTERM propre (socket retirée) et repli explicite
`YAOR_LIBSEAT_BACKEND=seatd` (journal « backend de siège : seatd », aucune
session logind de plus — le chemin v0.3 reste opérationnel). Détails et
triage dans `evidence-graphics.md` (TEST-GFX-003, étape 2bis).

Statut v0.4 (étape 3, gestion des fenêtres) : **vert** — harnais dédié
`t-yaor-comp-wm.py` **23/23** (virtio) et repli simpledrm **23/23** :
deux fenêtres `waytest --two` (W1 vert / W2 orange) à la taille
initiale 640x480 posée par le compositor, focus clavier au clic
(touches livrées à la fenêtre cliquée, jamais aux autres), raise au
clic (pixels de la fenêtre du fond dans la zone de chevauchement),
`xdg_toplevel_move` + glisser (bbox déplacée de 644 px au screendump)
et `xdg_toplevel_resize` + glisser (buffer client recréé à la taille
mesurée 794x589). Détails et triage dans `evidence-graphics.md`.

### TEST-GFX-004 — Compatibilité X11 via XWayland (v0.4)
**Vérifie :** ADR-005, REQ-SW-005 (partie compositor), ADR-024

Chaîne X épinglée (14 archives, cf. `sources/manifest.tsv`) et phases chroot
`ch7.*` sans réseau ; le compositor démarre Xwayland, joue le gestionnaire
X11 (`XwmHandler`) et une fenêtre X11 de test (`xwtest`, libX11 seule) est
rendue au scanout, cliquable (ButtonPress livré au client) et livrée clavier
(focus par clic → `SetInputFocus`/`WM_TAKE_FOCUS`).

Statut v0.4 (étape 4) : **vert** — `t-yaor-comp-xwl.py` **11/11, RC=0**
(virtio-gpu) : `WM X11 attaché (display :0)`, socket `X0` + verrou publié,
`xwtest: MAP id=0x400001`, px bleus + carré blanc au screendump, `BTN n=1`,
`KEY keysym=0x61|0x62|0x63`, sortie propre sur la touche q. Détails et triage
dans `evidence-graphics.md`.

### TEST-AUD-001 — Audio (PipeWire + WirePlumber)
**Vérifie :** ADR-024, REQ-SW-033

`pipewire` assure le serveur, `wireplumber` la politique : un son synthétique joué
via `pw-cat` sort sur la carte HDA générique (QEMU `intel-hda`) et `wpctl` liste la
sortie active (routage ALSA par PipeWire).

### TEST-DESK-001 — Configuration
**Vérifie :** REQ-SW-006

Modifier `desktop.toml`, recharger le bureau et vérifier que le comportement change.

**V0.5 étape 1 — vert :** `t-yaor-tiling.py` 26/26 + 6/6 (RC=0) :
mode `master-stack` via `desktop.toml` — moitié/moitié (frontière
W/2 exacte), pile au tiers, Mod+Q (close livré + re-tile), Mod+Tab
(échange maître), Mod+g (ratio 0.55 mesuré 703/704 px),
Mod+Shift+E (arrêt propre). `t-yaor-config.py` 20/20 (RC=0) :
SIGHUP vivant, rebind à l'usage, ratio 0.7/gaps 10 puis 0.5
re-mesurés. Détail : [`evidence-graphics.md`](04-evidence-graphics.md).

**V0.5 étape 2 — vert :** multi-écrans (2 sorties virtio-gpu) —
2 `wl_output` énumérées (`Virtual-1`/`Virtual-2`), tiling indépendant
par sortie (mesuré au screendump QMP par tête), fenêtres neuves sur
la sortie sous le pointeur (pas de mirroring), swap trans-sortie au
Mod+Tab (tête 0 tout orange / tête 1 tout vert).
`t-yaor-out2.py` 16/16 + 6/6 (RC=0). Détail :
[`evidence-graphics.md`](04-evidence-graphics.md).

### TEST-DESK-002 — Profils
**Vérifie :** REQ-SW-007

Sélectionner Classique, macOS-like et Tiling ; vérifier la disposition, les surfaces
visibles et les raccourcis propres à chaque profil.

### TEST-WS-002 — Interopérabilité des espaces et changement de profil
**Vérifie :** REQ-SW-034

1. Dans une session Tiling, lier un client de test `ext_workspace_manager_v1`.
2. Vérifier un groupe partagé par les sorties, cinq espaces nommés `1` à `5`, un seul état
   `active`, et la capacité `activate` annoncée.
3. Activer un autre espace par le protocole puis envoyer `commit` ; vérifier que le compositor,
   `yaor-ctl`/panel et le client Wayland rapportent le même espace.
4. Sans fermer la session, passer à Classique puis à macOS-like : le compositor garde le même
   PID, l'espace courant reste identifiable, les espaces secondaires sont marqués `hidden`
   et la capacité `activate` est retirée.
5. Revenir à Tiling : les cinq espaces réapparaissent, l'espace courant est inchangé et
   l'activation redevient disponible.
6. Envoyer une activation quand le profil est flottant ; elle ne doit pas changer la politique
   ni faire planter le compositor.

Résultat attendu : les clients compatibles voient le même état YAOR sans prendre en charge
les profils eux-mêmes ; la bascule reste à chaud et sans perte d'état.

### TEST-PLUGIN-001 — Plugin
**Vérifie :** REQ-SW-011 (cible v1.0)

Cas futur, non exécutable en v0.7 : lorsque le chargeur existe, installer une extension
valide et vérifier son activation ; installer une extension de version incompatible et
vérifier son rejet sans arrêt du compositor. L'API et le format devront être définis avant
l'exécution de ce cas.

### TEST-A11Y-001 — Accessibility
**Vérifie :** REQ-SW-012

Activer l'accessibilité, cibler un élément accessible et vérifier que ses informations sont transmises au moteur.

### TEST-A11Y-002 — Mooré
**Vérifie :** REQ-SW-013

Fournir un texte compatible, activer la sortie Mooré et vérifier la génération vocale lorsque le moteur TTS est disponible.

### TEST-A11Y-003 — Contraste du thème
**Vérifie :** REQ-NF-003

Sur une capture représentative du bureau (thème par défaut « Braise », puis préset `flat`),
mesurer le contraste effectif texte/fond : au moins **4,5:1** pour le texte courant et
**3:1** pour les éléments graphiques nécessaires. Comparer aux ratios calculés de
`07-brand/03-color/02-contrast-matrix.md` et consigner les écarts. Le verre composite doit être
mesuré sur le rendu final, pas seulement sur les couleurs opaques.

Résultat attendu : aucun texte courant sous 4,5:1 ni élément graphique essentiel sous 3:1
dans les deux présets.

### TEST-NET-001 — Réseau filaire (DHCP)
**Vérifie :** REQ-SW-024

Démarrer le système avec une interface filaire (virtio-net ou carte réelle) reliée à un
réseau DHCP : `networkctl status` signale l'interface `routable`, l'adresse obtenue est
joignable et la passerelle répond.

### TEST-NET-002 — Résolution de noms
**Vérifie :** REQ-SW-024

Avec `systemd-resolved` actif, résoudre un nom d'hôte (`resolvectl query <nom>`) et
vérifier que l'adresse retournée est correcte.

### TEST-NET-003 — Wi-Fi (iwd)
**Vérifie :** REQ-SW-024

Sur du matériel Wi-Fi dont le microprogramme est présent, connecter une interface via
`iwctl` (`station <iface> connect <SSID>`) puis vérifier l'obtention d'une adresse et la
connectivité.

### TEST-SESS-001 — Bus système et logind
**Vérifie :** REQ-SW-021

Démarrer le système et vérifier que `dbus` et `systemd-logind` sont `active (running)` ;
après une connexion, `loginctl` liste la session correspondante.

### TEST-SESS-002 — Multi-utilisateur
**Vérifie :** REQ-SW-023

Créer un compte (`useradd -m`), ouvrir une session via `getty`/`login` sur une console,
puis vérifier le répertoire personnel, les permissions du compte et l'enregistrement de la
session par `loginctl`.

### TEST-SESS-003 — Élévation de privilèges
**Vérifie :** REQ-SW-023

Depuis un compte non privilégié, exécuter une commande via `sudo` (sudo-rs) et vérifier
que l'élévation est effective après authentification.

### TEST-STOR-001 — Montage automatique
**Vérifie :** REQ-SW-025

Attacher un volume amovible (clé USB ou périphérique virtuel) formaté : `udisks2` le monte
automatiquement sous `/run/media/<utilisateur>/<étiquette>` et son contenu est accessible
en lecture/écriture.

### TEST-STOR-002 — Systèmes de fichiers
**Vérifie :** REQ-SW-025

Formater puis monter en lecture/écriture des volumes **ext4, btrfs, vfat, exFAT et NTFS**,
et vérifier la création puis la relecture d'un fichier sur chacun.

### TEST-INST-001 — Démarrage installé (BIOS et UEFI)
**Vérifie :** REQ-SW-019

Installer le système sur un disque (virtuel) via `yaor-install`, retirer le média live et
démarrer le disque en **BIOS** puis en **UEFI** : le système installé atteint `multi-user.target`.

### TEST-INST-002 — Persistance des données
**Vérifie :** REQ-SW-026

Créer des données dans `/var` (et `/home`), appliquer une mise à jour par image, puis
vérifier que les données sont **intactes** et que la nouvelle version est active.

### TEST-UPD-001 — Mise à jour A/B et retour arrière
**Vérifie :** REQ-SW-020

Appliquer une mise à jour (slot inactif), démarrer le nouveau slot et vérifier la promotion ;
provoquer ensuite un échec de confirmation et vérifier le **retour arrière automatique** vers
le slot précédent. Vérifier aussi que le **noyau** de chaque slot (`yaor/vmlinuz-<v>` sur
l'ESP) a été mis à jour avec son image et que l'entrée Limine repointe à la fois `path:` et
`cmdline: root=` vers la version du slot démarré.

### TEST-SEC-001 — Intégrité des sources, signature ISO et images
**Vérifie :** REQ-SW-022

1. Altérer une source épinglée et vérifier que le téléchargement/build la rejette si
   l'empreinte SHA-256 ne correspond pas.
2. Construire une ISO destinée à la distribution avec la clé de publication autorisée ;
   vérifier sa signature détachée avec la clé publique publiée indépendamment. Vérifier
   également que le processus de publication refuse de qualifier une ISO non signée de
   distribuable.
3. Altérer une image de mise à jour et vérifier que `systemd-sysupdate` la rejette sur
   différence de somme SHA-256. Le slot ciblé reste « partial » et le système actif
   inchangé.

**Statut de vérification à distinguer :** les scripts actuels ne bloquent pas la
publication sans signature : ils signent seulement si `YAOR_GPG_KEY` est défini. Les
transferts sysupdate livrés portent `Verify=no` ; le digest SHA-256 de l'image est
vérifié, mais la signature GPG du manifeste ne l'est pas (point ouvert ADR-007). Tant que
la clé, la porte de publication et le parcours de vérification ne sont pas opérationnels,
les étapes 2 et la vérification cryptographique du manifeste restent non exécutées ; cela
ne satisfait pas l'exigence de signature d'une ISO distribuée.

### TEST-CONFIG-001 — Configuration déclarative
**Vérifie :** REQ-SW-015

Modifier un fichier de configuration déclarative, recharger et vérifier que le changement
prend effet sans recompilation.

**V0.5 étape 1 — vert :** crate `components/yaor-config` (TOML, 4
tests unitaires) ; modification de `/root/.config/yaor/desktop.toml`
+ SIGHUP au compositor : rechargement **sans quitter la session**
(`t-yaor-config.py` 20/20, RC=0 — ratio/gaps/rebind re-mesurés,
aucune recompilation). Valeur d'usine `/etc/yaor/desktop.toml`
chargée au démarrage sans fichier utilisateur.

### TEST-BUILD-001 — Reproductibilité fonctionnelle
**Vérifie :** REQ-SW-016

Vérifier que chaque source est épinglée (version et empreinte SHA-256) au manifeste et que,
pour une même révision, le build reproduit un système fonctionnellement identique.

### TEST-BOOT-001 — Démarrage de l'ISO (BIOS et UEFI)
**Vérifie :** REQ-SW-017

Démarrer l'ISO live dans QEMU en **BIOS** puis en **UEFI** et vérifier que le système atteint
`multi-user.target`.

### TEST-TRACE-001 — Traçabilité
**Vérifie :** REQ-SW-018

Vérifier que chaque exigence de la matrice pointe un cas de test défini et que chaque cas de
test référence une exigence (analyse croisée des deux documents).

### TEST-UI-001 — Profil classique
**Vérifie :** REQ-SW-008

Activer le profil classique et vérifier l'organisation de bureau attendue (barre des tâches,
menu de démarrage).

**v0.6 étape 1 (socle) — harnais `t-yaor-panel.py`, vert 22/22 + 4/4 :**
la barre (`yaor-panel`, client layer-shell couche Top, zone exclusive 24 px) rendue en
haut de la première sortie uniquement ; volet menu Overlay avec clavier exclusif (Escape
referme) ; lancement des apps YAOR de démo du menu (waytest tuilé sous la barre, xwtest
via Xwayland rendu bleu) ; zone exclusive prouvée par différence (tiling retiré de la
bande sur la tête avec panneau, intact sur la tête sans). Détail :
[`evidence-graphics.md`](04-evidence-graphics.md) (« v0.6 étape 1 »).

**v0.6 étape 1 (habillage) — harnais `t-yaor-panel.py`, vert 23/23 + 4/4 :** identité
visuelle « ambre sur noir » appliquée au panel (palette `docs/07-brand/`) et
logo 24×24 incorporé rendu dans la barre (100 px ambre mesurés). Détection QA du volet
par sa bordure ambre (l'intérieur noir du panneau est indiscernable du fond sombre de
waytest `0xFF100F0C`).

**v0.6 étape 1b.a (flottant) — harnais `t-yaor-float.py`, vert 36/36 :** fenêtres
flottantes (placement centré, empilement, raise au clic,
minimiser/restaurer `Mod+m`) avec décorations serveur (1b.b).

**v0.6 étape 1b.b (SSD) — décorations serveur :** barre de titre
dessinée par le compositor (liseré focus ambre `#E8862E` / repos gris
`#5A5A64`), boutons réduire/agrandir/fermer fonctionnels
(`t-yaor-float` 36/36, rendus `float-ssd-*`).

**v0.6 étape 1b.c (taskbar) — harnais `t-yaor-taskbar.py`, vert
17/17 + 3/3 :** taskbar basse (seconde surface layer-shell du panel,
zone exclusive 24 px) avec un bouton par fenêtre : état focusé
visible (liseré ambre sur le bouton), clic → activation (+ focus +
raise), `Mod+m` → minimisation, clic → restauration. Canal
protocole standard `wlr-foreign-toplevel-management` v1
(compositor : publication des toplevels sur changement d'état ;
panel : requêtes `activate`/`unset_minimized`). Rendus
`taskbar-{barre,focus-w1,w2-minimisee,w2-restauree}.png`.

**Remplacements de clients (06/12/2026, révisé le 08/12/2026 puis le 20/12/2026) —** les tuiles « Terminal »
et « Fichiers » du menu ne nomment plus de binaire en dur : elles résolvent les rôles
`terminal` et `files` de `[clients]`. Le défaut est `yaor-terminal` pour le terminal et `yaor-explorer`
pour les fichiers (depuis le 20/12/2026 — `rio`/`luciole` retirés, ADR-031 décision 12) ;
ce sont des clients graphiques Wayland lancés **directement**, sans terminal intermédiaire.
Une chaîne vide laisse la tuile inerte.
Vérification : ouvrir le menu, cliquer « Fichiers » → yaor-explorer s'ouvre dans sa propre
fenêtre ; « Terminal » → yaor-terminal seul. Surcharger `[clients]` avec un autre binaire dans
`~/.config/yaor/desktop.toml` doit changer le lancement sans recompiler le panel.

TEST-UI-001 est **refermé** (REQ-SW-008 « de type Windows-like » :
barre + menu + fenêtres flottantes + décorations serveur + taskbar
livrés et vérifiés). Restant au jalon v0.6 (hors TEST-UI-001) :
changement de profil à chaud (étape 3 : TEST-UI-004).
Maquettes SVG, rendus cibles des trois profils et identité visuelle
livrés dans `maquettes/ui-ux/screens/` et `docs/07-brand/`.

**Ressemblance fonctionnelle (10/12/2026) —** deux gestes Windows 11
s'ajoutent et sont vérifiés par la sonde `probe-fonctionnel.py`
(QEMU, ISO `143856b6…` puis image corrigée) :
- clic sur le bouton de l'application **déjà active** dans la taskbar :
  elle est minimisée (second clic : restaurée) — journal
  `taskbar : minimisation envoyee` / `activation envoyee` ;
- clic sur le champ de recherche du menu Démarrer : le lanceur
  d'applications s'ouvre (rôle de la recherche Windows 11), le volet se
  referme — journal `menu : recherche -> fuzzel`.

### TEST-UI-002 — Profil macOS-like
**Vérifie :** REQ-SW-009

Activer le profil « barre de menus supérieure + dock » et vérifier la disposition.

Rendu cible : [`../../maquettes/ui-ux/screens/cupertino/07-ecran.png`](../../maquettes/ui-ux/screens/cupertino/07-ecran.png)
(barre de menus, dock centré, feux tricolores rouge/jaune/vert groupés
à gauche, dialog « Profils de bureau »). Jalon v0.6 étape 2.

**v0.6 étape 2 — dock livré (`yaor-dock`)**. Les contrôles ci-dessous
ont été exécutés par le harnais historique `t-yaor-dock.py` (hors dépôt,
comme les autres `t-*.py`) : résultats consignés dans
`01-product/06-milestones.md` (**16/16 + 3**, ISO du 8 novembre 2026). Ils ne
sont **pas rejoués** dans la revue documentaire du 05/12/2026.

| Contrôle | Attendu | Mesure |
|---|---|---|
| surface | couche Top, namespace `yaor-dock`, ancrage bas seul | journal du compositor `layer-shell : panneau « yaor-dock » sur …` |
| centrage | barre centrée horizontalement | bord gauche ≈ bord droit (±2 px) sur le screendump |
| aucune zone réservée | une fenêtre maximisée occupe tout l'écran, le dock la recouvre | différence de tiling nulle vs sans dock |
| transparence | hors de la barre, le fond d'écran reste visible (pas de rectangle noir) | pixels du screendump égaux au fond (±2) |
| tuiles | emblème + une tuile par **application** — les trois épinglées (Fichiers, Terminal, Réglages) restent visibles fermées, une seule tuile par `app_id` | journal `dock : rendu N tuile(s)`, largeur surface = 274 px pour 4 tuiles |
| activation | clic sur une tuile restaure puis active la fenêtre | journal `dock : activation envoyée idx=…` et focus effectif |
| lancement | clic sur une application épinglée fermée la lance | journal `dock : lancement yaor-settings (pid …)` ; sonde fonctionnelle du 10/12/2026 |
| lanceur | clic sur l'emblème YAOR ouvre le lanceur d'applications (`fuzzel`) | journal `dock : lancement fuzzel` |

Régressions attendues vertes : TEST-UI-001 (profil classique inchangé),
TEST-DESK-001/002 (configuration et tiling).

### TEST-UI-003 — Profil tiling
**Vérifie :** REQ-SW-010

Activer le profil en mosaïque, ouvrir plusieurs fenêtres et vérifier leur disposition.

Rendu cible : [`../../maquettes/ui-ux/screens/tiling/07-ecran.png`](../../maquettes/ui-ux/screens/tiling/07-ecran.png)
(espaces de travail 1-5, maître+pile, barre supérieure avec titre
focusé et indicateur de layout). Layout maître+pile vérifié depuis
v0.5 (`t-yaor-tiling` 26/26 + 6/6) ; les espaces de travail restent à
livrer (étape suivante) et le changement de profil est couvert par
TEST-UI-004.

### TEST-UI-004 — Changement de profil à chaud
**Vérifie :** REQ-SW-009, REQ-SW-010

Élire successivement les trois profils dans `desktop.toml` et envoyer
SIGHUP au compositor (`kill -HUP $(pidof yaor-compositor)`) **sans
quitter la session** : chaque bascule doit être visible sur les
screendumps alors que la fenêtre reste ouverte.

**v0.6 étape 3 — livré (`[profile] name`, relu par le compositor, le
panel et le dock)**. Les contrôles ci-dessous ont été exécutés par le
harnais historique `t-yaor-profil.py` (hors dépôt) : résultats consignés
dans `01-product/06-milestones.md` (**24/24 + 3**) et `08-ui-ux/02-system/07-desktop-modes.md`.
Ils ne sont **pas rejoués** dans la revue documentaire du 05/12/2026.

| Contrôle | Attendu | Mesure |
|---|---|---|
| journal compositor | `profil : ancien -> nouveau (disposition …)` | stdout série du compositor |
| `classic` | taskbar visible, dock absent, fenêtres flottantes | screendump + journal `taskbar : affichée` / `dock : masqué` |
| `macos` | taskbar disparue, dock centré, fenêtres flottantes | screendump : bande basse identique au fond d'écran |
| `tiling` | maître+pile, taskbar visible, dock absent | géométrie des fenêtres mesurée sur le screendump |
| zone réservée | en `macos`, une fenêtre maximisée recouvre la bande de 24 px | différence de tiling nulle vs barre seule |
| retour arrière | `macos` → `classic` → `macos` revient à l'identique | deux screendumps identiques (octet à octet hors horloge) |

Régressions attendues vertes : TEST-UI-001/002/003 et TEST-DESK-001
(SIGHUP sans `[profile]` : comportement inchangé).

## Harnais d'exécution QA

Les cas exécutables en machine virtuelle sont automatisés par le harnais
`/home/gerard/yaor-qa` (hors dépôt) : `yaexpect.py` pilote la console série de
QEMU (`-serial stdio`, autologin `root` sur `ttyS0`, marqueurs `QAEND-N`) et
`t-*.py` enchaînent les scénarios (`t-boot` : TEST-BOOT-001 ; `t-net`/`t-sess`/
`t-stor` : réseau, sessions, stockage ; `t-install` : TEST-INST-001/002 ;
`t-update` : TEST-UPD-001 ; `t-sec-img` : TEST-SEC-001 partie image ;
`t-yaor-panel` : TEST-UI-001 v0.6 étape 1). Les
artefacts de mise à jour sont servis par un serveur HTTP de l'hôte
(`qa_http.py`, écarts QA documentés dans `../05-design/09-installer.md`,
« Points ouverts »).

Règles d'exécution établies :

- la console série est lente (~1 o/s) : les commandes invité produisent des
  **sorties compactes** (un chiffre, une ligne) et le parse des chiffres
  tolère les séquences ANSI/CR du tty ;
- après un reformattage GPT massif (écriture de 2 Gio par sysupdate), les
  outils invités s'appuyant sur udev (`lsblk`) peuvent suspendre : le slot
  écrit est déduit **côté hôte** du stdout de sysupdate
  (« as /proc/self/fd/3pN », N = index GPT : 3 = A, 4 = B) ;
- après un reboot invité suivi en session, l'attente porte sur le marqueur
  **unique par démarrage** (ligne d'autologin agetty), pas sur une invite
  déjà présente dans le tampon ;
- un update interrompu laisse un slot « partial » compté comme instance
  disponible (« already acquired ») : `yaor-slot update` ordonne
  `systemd-sysupdate vacuum` avant chaque mise à jour (les versions
  installées sont conservées, `transfer_vacuum` 262).


## Cas v0.7 — verre, Braise et outils superposés

### TEST-UI-005 — Matière verre et identité Braise
**Vérifie :** REQ-SW-027, REQ-SW-028

Préconditions : session desktop démarrée, `desktop.toml` par défaut.

1. Vérifier que le thème actif est `glass-braise` (`yaor-ctl theme get name`).
2. Observer barre, taskbar, menu, dock et barres de titre : fond flouté, teinte, liseré.
3. Exécuter `yaor-ctl theme set flat` puis observer : rendu opaque v0.6.
4. Revenir à `glass-braise`, puis `yaor-ctl theme tune glass_blur=30` : le flou change.

Résultat attendu : le verre s'applique aux cinq surfaces ; `flat` restaure l'opaque ;
une valeur hors bornes est refusée (code 2), sans repli silencieux.

### TEST-UI-006 — Notifications locales
**Vérifie :** REQ-SW-029

1. Vérifier que `yaor-notifyd` tourne et que `notify.sock` existe.
2. `yaor-notify -a yaor-files "Titre" "Corps"` : la carte s'affiche.
3. Vérifier la présence de la ligne dans `history.log`.
4. Activer `dnd`, envoyer une notification normale : carte absente, historique présent.
5. Envoyer une notification critique : carte affichée malgré `dnd`.
6. `busctl --user call org.freedesktop.Notifications /org/freedesktop/Notifications \
   org.freedesktop.Notifications GetServerInformation` : retour `ssss` avec le
   vendeur `YAOR`.
7. `busctl --user call … GetCapabilities` : `as` contenant `body` et `actions`
   (aucune capacité non tenue annoncée).
8. `busctl --user call … Notify susssasa{sv}i "busctl" 0 "" "Titre D-Bus" "Corps" 0 0 0`
   puis `… CloseNotification u <id>` : la carte apparaît puis disparaît, et
   `busctl --user monitor` montre `NotificationClosed` avec la raison 3.
   (Le délai `0` signifie « sans expiration » ; `-1` est pris pour une option de
   `busctl` et doit s'écrire après `--`.)
9. `yaor-notify "Repli"` avec `DBUS_SESSION_BUS_ADDRESS` invalide : code 0, carte
   affichée par le socket YN1 (aucun bus requis).

Résultat attendu : aller-retour complet par les deux canaux, historique persistant,
DND respecté sauf critique, identifiants cohérents entre D-Bus et YN1. Script :
`qa/qa-components.sh` ; test automatisé : `cargo test -p yaor-notify` (dont
`tests/dbus_live.rs`, qui démarre un bus privé).

### TEST-UI-007 — Centre, lanceur et sélecteur
**Vérifie :** REQ-SW-030

1. `Mod+n` : le centre de contrôle s'ouvre ; volume masqué si `amixer` absent.
2. `Mod+Space` : `fuzzel` s'ouvre ; le champ de recherche et les entrées sont
   rendus (texte et icônes), la frappe s'affiche et filtre la liste ; lancer
   une application.
3. `Mod+o` : la vue d'ensemble affiche les fenêtres ; Échap ferme.
4. `Alt+Tab` maintenu : le sélecteur parcourt les fenêtres ; relâcher Alt valide
   et referme le sélecteur.

Résultat attendu : chaque outil s'ouvre et se ferme ; une seule instance par outil ;
aucune surface plein écran résidente.

**Périmètre (REQ-SW-030 révisée le 10/12/2026, ADR-031).** Le calcul
(`2+3*4`) et la syntaxe `> commande` de l'ancien `yaor-launcher` sont **hors périmètre** ;
aucun contrôle ne les attend. Un lanceur à plugins (anyrun) reste sélectionnable par
`[clients]` si le besoin réapparaît.

### TEST-KEYS-001 — Raccourcis configurables
**Vérifie :** REQ-SW-031

1. Modifier `[keys] launcher = "Mod+Space"` en `"Mod+F1"` dans `desktop.toml`.
2. Envoyer SIGHUP (ou utiliser `yaor-ctl`).
3. Vérifier que `Mod+F1` ouvre le lanceur et que `Mod+Space` ne l'ouvre plus.

Résultat attendu : le raccourci est relu sans redémarrage de session.

### TEST-GFX-005 — Parité CPU ↔ GPU
**Vérifie :** REQ-NF-012

1. Exécuter `qa/gpu-parity.sh` (hôte, EGL disponible).
2. Vérifier le jeton `GPU-PARITY: PASS` (flou ≤ 5 niveaux, verre ≤ 1).
3. Sans EGL, vérifier le `SKIP` explicite (pas de faux PASS).

Résultat attendu : PASS avec GPU, SKIP documenté sans GPU.

### TEST-PERF-001 — Démarrage et mémoire
**Vérifie :** REQ-NF-001, REQ-NF-002

1. Démarrer l'ISO desktop dans QEMU (2 Go, 4 vCPU) et chronométrer jusqu'au bureau.
2. Mesurer `smaps_rollup` de `yaor-panel` et `yaor-notifyd` au repos.
3. Comparer aux cibles (60 s ; ≤ 6 Mo PSS par composant résident — cible révisée le 07/12/2026).

Résultat attendu : cibles atteintes, sinon écart consigné dans `06-testing/03-test-report.md`
avec un responsable.

### TEST-REL-001 — Console de secours
**Vérifie :** REQ-NF-007

1. Provoquer l'arrêt du compositor (Mod+Shift+E ou `systemctl stop yaor-session`).
2. Vérifier que la console tty1 reste utilisable et que la session peut être relancée.

Résultat attendu : aucune perte d'accès à la machine.

### TEST-COMPAT-001 — x86_64 et rendu logiciel
**Vérifie :** REQ-NF-008

1. Démarrer l'ISO en QEMU sans VirGL.
2. Vérifier que le bureau s'affiche (llvmpipe) et que le journal indique le renderer
   logiciel.

Résultat attendu : bureau fonctionnel sans GPU.

### TEST-COMPAT-002 — Repli GPU non silencieux
**Vérifie :** REQ-SW-032

1. Démarrer avec un GPU indisponible ou un pilote en échec.
2. Vérifier le journal : renderer logiciel annoncé.
3. Vérifier qu'aucune panique ni écran noir ne survient.

Résultat attendu : repli explicite et journalisé, jamais silencieux.

### TEST-SEC-002 — Absence de collecte
**Vérifie :** REQ-NF-005, REQ-NF-006

1. Inspecter les services actifs et les connexions sortantes au repos.
2. Vérifier l'absence de télémétrie, de compte en ligne et d'identifiant persistant.
3. Vérifier que `history.log` et `desktop.toml` sont supprimables par l'utilisateur.

Résultat attendu : aucune connexion sortante non sollicitée ; données locales
supprimables.

### TEST-CONFIG-002 — Application à chaud
**Vérifie :** REQ-NF-009, REQ-SW-007, REQ-SW-034

1. Noter le PID du compositor, le profil, l'espace courant, les fenêtres ouvertes et les
   clients de surfaces actifs.
2. Parcourir les transitions Classic → macOS-like → Tiling → Classic sans fermer la session.
3. Vérifier à chaque étape la disposition effective, la présence du dock/panel, et l'état
   `ext-workspace-v1` attendu ; aucun client ou protocole ne choisit lui-même le profil.
4. Vérifier que le PID du compositor, les fenêtres et l'espace courant restent cohérents.
5. Modifier le thème puis confirmer que la relecture à chaud ne perturbe pas le profil.
6. Fournir un fichier de configuration invalide et vérifier le comportement documenté de
   repli ; aucun état partiellement appliqué ni session perdue.

Résultat attendu : le changement de profil reste la signature YAOR — application à chaud,
compositor unique, état conservé et clients réconciliés.

### TEST-BUILD-002 — Build hors ligne
**Vérifie :** REQ-NF-011

1. Avec le vendor et les versions épinglées, exécuter
   `cargo build --release --workspace --offline`.
2. Vérifier l'absence d'accès réseau et le succès du build.
3. Vérifier que les binaires produits se résolvent entièrement dans le rootfs cible.

Résultat attendu : build hors ligne reproductible ; aucune dépendance à une
bibliothèque de l'hôte absente du rootfs.

### TEST-HW-002 — Compatibilité GPU matériel
**Vérifie :** HRS-HW-002

Cas conditionnel, non exécuté : sur chaque modèle de GPU retenu pour la matrice de
compatibilité, démarrer une session, vérifier le renderer utilisé, ouvrir les surfaces
principales et inspecter les journaux d'erreur. Consigner constructeur, modèle, pilote,
version Mesa, noyau, résolution et résultat. Une entrée non testée reste « non vérifiée » ;
QEMU/llvmpipe ne prouve pas la compatibilité d'un GPU physique.

Résultat attendu : session utilisable sans erreur critique sur chaque combinaison publiée.
