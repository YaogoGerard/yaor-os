# ADR-034 — Apps natives YAOR d'après les maquettes 2026 (amendement de l'ADR-031)

**Statut :** Accepté
**Date :** 16/12/2026
**Décisionnaire(s) :** Porteur du projet (arbitrage du lot « apps », 16/12/2026)
**Décisions liées :** ADR-030 (bureau complet par réutilisation), ADR-031 (remplacement
maximal des clients, contrainte RAM), ADR-033 (jetons du bureau 2026)
**Amende :** l'ADR-031 pour les rôles d'APPLICATIONS (gestionnaire de fichiers,
lanceur, terminal, éditeur) — le reste de l'ADR-031 (composants du shell, clients
du bureau) reste en vigueur

## Contexte

Les maquettes 2026 (`maquettes/ui-ux/screens/`, exports PNG font foi — ADR-033)
dérivent des applications YAOR natives :

- « **L'explorateur YAOR** applique le même principe sur tous les modes de vue : la
  barre de commandes et le volet… » (planche `classique/06` — barre d'onglets 40,
  barre de commandes 44, fil d'Ariane 34, volets 240 / 280, barre d'état 28, ligne
  de liste 30, vue liste détaillée NOM / MODIFIÉ LE / TAILLE, menu contextuel,
  vues icônes 96 et compacte 24) ;
- « **Spotlight** » 640 × 400 (planche `cupertino/05`) ;
- « **Palette de commandes** » 560 (planche `tiling/03`) ;
- « **Arborescence & onglets** » — arbre 240, rangée 28, retrait 14, fil d'Ariane 32,
  panneau de détail (planche `tiling/06`) ;
- « **Finder & listes** » (planche `cupertino/06`).

L'ADR-031 (02/12/2026, amendé quatre fois) avait décidé l'inverse pour ces rôles :
les confier à des clients tiers — `fuzzel` (lanceur), `rio` (terminal), `luciole`
(gestionnaire de fichiers) — sous la règle « pas de double fournisseur » et la
contrainte de mémoire (PSS par composant résident).

Les deux sources se contredisent : les maquettes décrivent des apps YAOR, l'ADR-031
interdit le double fournisseur. Le porteur a arbitré le 16/12/2026 : **les apps
sont natives YAOR, d'après les planches** — l'ADR-031 est amendé pour les rôles
d'applications.

## Options envisagées

- **Option A** — statu quo ADR-031 (clients tiers) : le lot « apps » des maquettes
  2026 resterait sans couverture ; l'identité visuelle des applications échapperait
  au bureau YAOR.
- **Option B (retenue)** — apps natives YAOR, incrémentales, l'explorateur d'abord :
  même pile légère que `yaor-panel` / `yaor-center` (sctk + `wl_shm` + `yaor-ui`,
  aucun kit GTK/Qt), les planches 2026 comme source de rendu ; les clients tiers
  restent disponibles en surcharge `[clients]` — la règle « pas de double
  fournisseur » est préservée À L'EXÉCUTION (un client par rôle).
- **Option C** — hybridation ciblée (une seule app native pour tester) : écartée —
  le porteur a retenu la direction complète.

## Décisions

1. **YAOR construit des applications natives** d'après les maquettes 2026, en
   commençant par l'**Explorateur** (`classique/06`) : géométrie de la planche au
   pixel (onglets 40, commandes 44, fil d'Ariane 34, volets 240 / 280, état 28,
   ligne 30), primitives du socle (`yaor-ui::widgets`) plutôt que rendu propre.
2. **L'ADR-031 est amendé pour les rôles d'applications** : l'app native tient le
   rôle par défaut (`[clients] files` → `yaor-explorer` à parité) ; `luciole`,
   `rio`, `fuzzel` restent des options surchargeables par profil. Un seul client
   tient un rôle à l'exécution (pas de double fournisseur).
3. **Pile héritée** : sctk + `wl_shm` + `yaor-ui`, fenêtre xdg régulière décorée par
   le SSD du compositor (modèle `yaor-settings`) ; PSS mesuré à chaque incrément et
   tenu dans le budget du profil (contrainte ADR-031 préservée).
4. **Livrée par paliers** : l'explorateur en étapes (liste détaillée + navigation
   réels d'abord ; vues icônes/compacte, onglets, menu contextuel, infobar ensuite),
   puis Spotlight, palette de commandes et éditeur selon les planches.
5. **Les maquettes 2026 restent la source de vérité** du rendu (jetons transcription
   + planches détaillées, arbitrage note bis de l'ADR-033) ; tout écart entre une
   planche et le code livré est consigné dans le rapport de test.

## Conséquences

- **Positives :** les planches « apps » sont couvertes ; l'identité visuelle des
  applications est maîtrisée de bout en bout ; la surface de maintenance YAOR
  grandit mais reste en Rust, sans kit graphique externe.
- **Négatives / risques :** la mémoire des apps natives doit rester mesurée (la
  contrainte RAM de l'ADR-031 visait justement des clients plus lourds) ; le
  remplacement des rôles par défaut (`files`) n'a lieu qu'à parité — jusqu'alors
  `luciole` tient le rôle ; le lot complet (explorateur, Spotlight, palette,
  éditeur) représente plusieurs incréments.
- **Suivi :** inscrit dans l'index (`00-index.md`) et le registre (décision 56) ;
  la roadmap et le rapport de test suivent les paliers ; mesure PSS consignée à
  chaque incrément ; bascule `[clients] files` à la parité de l'explorateur.

## Note du 16/12/2026 — bascule du rôle `files`

L'explorateur couvre la planche `classique/06` (navigation, trois modes de vue,
tri, recherche, aperçu, menu contextuel + opérations avec confirmation
destructive, presse-papiers, barre d'onglets 40). Le porteur a acté le
16/12/2026 (« on laisse tomber les app externes ») : **`[clients] files`
bascule de `luciole` à `yaor-explorer`** (la parité de la planche est atteinte).
`yaor-explorer` accepte un dossier en argument (le panel lance
`yaor-explorer <chemin>` pour « ouvrir un chemin » / les récents).

`luciole` reste disponible en surcharge par profil (`[clients.macos] files = …`).
Les rôles `launcher` (fuzzel) et `terminal` (rio) restent tenus par des clients
tiers **en attendant leurs versions natives** (Spotlight — planche `cupertino/05`
— et terminal) : les supprimer dejarait ces rôles vides. La bascule suivra à
parité, comme pour `files`. La revalidation QEMU de l'explorateur (reconstruction
d'ISO) reste requise avant production.

## Note du 16/12/2026 — bascule du rôle `launcher`

Le Spotlight natif (`yaor-spotlight`, planche `cupertino/05`) tient le palier 1
du rôle `launcher` : carte verre 640 × 400 (rayon 16, ombre `0 24 60`), recherche
d'applications dans le catalogue `.desktop` (yaor-assets), navigation clavier
(↑/↓, Entrée lance, Échap ferme), clic dehors = fermeture, instance unique.
Comme fuzzel, il est lancé par le compositor via le rôle `[clients] launcher`
(`keys.launcher`, Mod+Space) — le compositor n'a pas changé de mécanique.

**`[clients] launcher` bascule de `fuzzel` à `yaor-spotlight`** (défaut compilé
et `default.toml` ; surcharge `fuzzel`/`anyrun` toujours possible, chaîne vide =
raccourci désactivé). Le dock ouvre désormais le rôle (plus de « fuzzel » en dur
sur l'emblème). Le style d'icône du socle couvre `yaor-spotlight` (même famille
que fuzzel).

Hors périmètre (paliers suivants, comme convenu) : recherche de fichiers et
actions (« ouvrir un terminal ici ») dans Spotlight. Le rôle `terminal` (rio)
reste à basculer. La revalidation QEMU du lot (ISO) reste requise.

## Note du 16/12/2026 — Spotlight palier 2 (fichiers + actions)

Le même jour, le palier 2 du Spotlight est livré :

- **Résultats fichiers** (planche : rangées nom + chemin) sous les
  applications, recherche bornée sous `$HOME` (profondeur 6, 20 000 visites,
  12 résultats, dossiers cachés sautés — la saisie reste fluide, pas d'index
  persistant à ce palier). Requête vide : applications seules.
- **Ouvrir** (Entrée ou clic) : une application est lancée ; un dossier est
  ouvert dans l'explorateur YAOR (rôle `files`) ; un fichier ouvre son dossier
  parent — l'équivalent YAOR de « ⌘↩ Afficher dans le Finder » de la planche.
- **« Ouvrir un terminal ici »** (planche) : Mod+T sur un dossier sélectionné
  lance le rôle `terminal` dans ce dossier. L'indice n'apparaît QUE sur un
  dossier (règle YAOR : pas de fonction simulée) ; « ⌘T » devient Mod+T
  (Super, comme le reste du bureau).
- **Invite** de la planche « Essayez « maquettes » ou ⌘K » retenue sans la
  mention « ⌘K » : le raccourci YAOR du lanceur est Mod+Espace (déjà connu du
  bureau) — pas de raccourci simulé à l'écran.
- Rôles `[clients]` vides (files/terminal désactivés) : action journalisée,
  jamais simulée.

Le rôle `terminal` (rio) reste tenu par un client tiers en attendant la version
native. La revalidation QEMU du lot (ISO) reste requise.

## Note du 16/12/2026 — palette de commandes (`yaor-palette`, planche `tiling/03`)

Nouveau composant : ruban verre de 560 (rayon 12, ombre `0 24 60 #000000B3`)
posé en haut, ouvert par le raccourci global `keys.palette` (défaut **Mod+K**,
l'équivalent YAOR du « ⌘K » de la planche ; le compositor la lance comme les
autres outils — `Tool::Palette`). « La palette se pilote sans souris » :
saisie live, ↑↓ navigation, ←→ catégories (Tout / Espace / Application),
↩ exécuter, Échap ou clic dehors fermer ; « se ferme dès qu'une commande
s'exécute » (planche).

**Palier 1 — uniquement les commandes exécutables aujourd'hui** (règle YAOR :
une fonction indisponible est masquée, jamais simulée) :

- **Espaces de travail** : « Aller à l'espace N » / « Envoyer la fenêtre à
  l'espace N », via `yaor-ctl` (protocole privé yaor_workspace_v1 — mêmes
  gardes que les raccourcis clavier). Le raccourci affiché à droite de chaque
  ligne EST le vrai raccourci (`[keys] workspace` / `workspace_send`).
- **Applications** : lancement du catalogue `.desktop` (yaor-assets).

Masqués faute de mécanique YAOR (à rétablir quand elle existe) : dispositions
(« Empiler trois panneaux », grille 2 × 2…), sous-commandes (⇥), historique
des commandes, indexation, commandes « Fenêtre » (le protocole
yaor_workspace_v1 ne porte que les espaces). Écart de géométrie consigné :
la carte garde une hauteur fixe (8 commandes visibles) — la planche dit
« hug », le redimensionnement à chaud n'existe pas encore dans yaor-overlay.
L'invite de la planche « Essayez « espace », « div » ou « onglet ». » ne cite
que l'exécutable (« div » et « onglet » désignent des commandes masquées).

## Note du 16/12/2026 — vue arborescence de l'explorateur (planche `tiling/06`)

La planche tiling/06 (« Arborescence & détail ») est couverte par
`yaor-explorer` — quatrième mode de vue, « le même principe sur tous les
modes de vue » (planche classique/06) :

- **Géométrie planche** : « rangée 28 · retrait 14 », guides verticaux 1 px
  par niveau, chevron déplié/replié sur les dossiers, correspondance du
  filtre en ambre (nom en accent, graisse Bold).
- **Navigation** : → déplie le dossier puis descend à sa première enfant,
  ← replie puis remonte à l'ancêtre direct ; Entrée ouvre (un dossier
  navigue, l'arbre repart de la nouvelle racine) ; la sélection, le
  défilement et le clic suivent les rangées de l'arbre.
- **Filtre** : les correspondances sont gardées AVEC leurs ancêtres (le fil
  situe le résultat) ; toute descendance d'une correspondance est visible ;
  les branches sans correspondance sont masquées. Parcours borné
  (5 000 entrées) — pas d'index persistant.
- **Opérations masquées dans cette vue** (règle YAOR) : renommer,
  supprimer, propriétés, couper/copier (les rangées de l'arbre ne sont pas
  les entrées à plat sur lesquelles portent ces opérations) ; le menu
  contextuel et les boutons correspondants sont grisés/absents. Coller
  reste (cible = dossier courant). L'aperçu suit la sélection (chemin réel).

Le « détail 320 » de la planche (panneau latéral droit dédié) et les
onglets VERTICAUX restent hors périmètre : l'explorateur porte déjà fil
d'Ariane, aperçu et onglets horizontaux (planche classique/06) — l'agencement
en panneaux tuilés est placement du compositor, pas de l'application.

## Note du 16/12/2026 — terminal natif `yaor-terminal` (palier 1)

Nouveau composant : terminal YAOR (fenêtre xdg-shell régulière, SSD du
compositor comme l'explorateur ; pas de planche dédiée — le terminal des
planches tiling est un panneau tuilé).

- **Pile** : PTY (`forkpty` glibc, shell interactif `$SHELL`), machine VT
  pure et testée (texte, UTF-8, CR/LF/BS/TAB, CSI curseur/ED/EL/IL/DL/ICH/
  DCH, SGR 16 + 256 + couleur vraie quantifiée, OSC avalée), redimensionnement
  TIOCSWINSZ + SIGWINCH, clavier encodé (UTF-8, Ctrl+lettre, navigation,
  F1-F12).
- **Police** : JetBrains Mono (TTF variable de l'image live — police
  prescrite par les planches tiling), rasterisée hors-ligne par `ab_glyph`
  (arbitrage porteur 16/12/2026 : la police bitmap embarquée yaor-ui ne
  couvre que 37 glyphes — inutilisable pour un shell). **Vendoring** :
  `ab_glyph` (+ `ab_glyph_rasterizer`, `owned_ttf_parser`, `ttf-parser`)
  déposé dans l'arbre vendu Smithay (`build/work/smithay-0.7.0/vendor/`) —
  absent du « cargo vendor » amont (le lock Smithay ne le porte pas) ;
  garde explicite dans `04_chroot_build.sh`.
- **MASQUÉS au palier 1** (règle YAOR) : défilement (scrollback),
  sélection/copie, écrans alternés (`less`/`man` dégradés), régions de
  défilement, graisse synthétique.

## Note du 16/12/2026 — terminal palier 2 + bascule du rôle `terminal`

Le palier 2 comble les deux manques de la parité :

- **Défilement (scrollback)** : l'historique des 2 000 lignes évacuées du
  haut (capacité bornée), molette pour remonter (indicateur « ↑ n » en
  haut-droite), la sortie du shell pendant le défilement garde le MÊME
  contenu à l'écran.
- **Sélection + copie** : sélection à la souris (ancre/focus, coordonnées
  « document »), **Ctrl+Maj+C** copie dans la sélection Wayland
  (`wl_data_device`, texte `text/plain`) — le serial est ignoré par
  Smithay pour `set_selection` (il ne pilote que les grabs DnD). Paste
  hors périmètre (masqué).
- **Écran alternatif** (`?1049` — bonus de parité) : `less`, `man`, `vim`
  écrivent sur une grille neuve ; l'état principal (historique compris)
  est écarté puis restauré au retour.

**`[clients] terminal` bascule de `rio` à `yaor-terminal`** (défaut compilé
et `default.toml` ; `rio`/`kgx` restent en surcharge — `rio` sera retiré le
20/12/2026, voir la note ci-dessous —, chaîne vide = tuile inerte). Les rôles
`launcher`, `files` et `terminal` sont désormais tenus par des clients YAOR
natifs — la dernière app tierce par défaut est partie (arbitrage porteur
16/12/2026).

Écarts assumés vs rio (consignés, pas simulés) : OSC 52 (copie depuis
distant), sixel/graphics, splits, vraie couleur quantifiée 6×6×6 (palette
256), régions de défilement, graisse synthétique, paste. La revalidation
QEMU du lot (ISO) reste requise.

## Note du 16/12/2026 — entrées `.desktop` des apps natives (catalogue freedesktop)

La revue de fin de journée a montré que le catalogue `yaor-assets`
(menu Classique du panel, Spotlight, palette) ne lit que des entrées
freedesktop : sans `.desktop` dans le rootfs, les apps natives YAOR
étaient invisibles — « fichiers » ou « terminal » cherchés ne
renvoyaient rien.

Trois entrées sont donc livrées dans `config/rootfs/usr/share/applications`
(copiées par la phase configure-system) :

- `yaor-files.desktop` — `Name=Fichiers`, `Exec=yaor-explorer` ;
- `yaor-terminal.desktop` — `Name=Terminal`, `Exec=yaor-terminal` ;
- `yaor-settings.desktop` — `Name=Réglages`, `Exec=yaor-settings`,
  `Icon=yaor-settings` (SVG déjà posé par la phase icon-cache).

Les ids reprennent les `app_id` que le panel mappe déjà (libellés et
tuiles) ; pour Fichiers et Terminal, `Icon=` est omis : la tuile
procedurale de `app_style` (yaor-ui) prend le relais.

Spotlight et palette restent HORS catalogue : ce sont des outils
superposés liés à `[keys]` (Mod+Espace, Mod+k) ; les proposer comme
applications à lancer n'aurait pas de sens (règle YAOR : pas de
fonction simulée).

Gardes : `yaor-components` vérifie les trois fichiers après la copie
rootfs ; l'invalidation de `configure-system` dépose son marqueur quand
config/rootfs change (build incrémental — sinon la copie saute et les
fichiers livrés n'arrivent jamais dans l'image) ; test
`desktops_natifs_rootfs` dans yaor-assets (`parse_app` sur les fichiers
livrés : id, name, exec).

## Note du 16/12/2026 — collage (Ctrl+Maj+V) du terminal

Le paste, jusqu'ici « hors périmètre (masqué) », est traité sur
arbitrage du porteur. Mécanique réelle, sans simulation :

- **Accord** : Ctrl+Maj+V (jumeau de Ctrl+Maj+C) ; l'accord est
  consommé, jamais envoyé au shell.
- **Protocole** : l'offre de la sélection est retenue depuis
  `wl_data_device.data_offer` (+ ses types mime depuis
  `wl_data_offer.offer`) ; le collage crée le pipe (`wl_data_offer
  .receive(mime, fd)`), lit jusqu'à la fermeture sous deadline (poll à
  200 ms par intervalle, plafond 1 Mio — une source figée ne gèle pas
  la boucle), puis écrit au PTY.
- **Nettoyage** (`sanitize_paste`, testé) : contrôles autres que
  tabulation/saut de ligne retirés (aucun échappement injecté au
  shell ; l'ESC ne peut pas partir) ; CRLF/CR ramenés à LF puis LF
  envoyés en CR — le Retour du terminal, ligne à ligne.
- **Sans offre ou sans donnée** : rien ne part, journalisé
  (« collage : aucune offre » / « aucune donnée »).

Les écarts consignés du palier 2 restent inchangés (OSC 52, sixel /
graphics, splits, couleur quantifiée, régions de défilement, graisse
synthétique). Tests : `nettoyage_paste`, Ctrl+Maj+V consommé ; la
validation en session reste la revalidation QEMU.

## Note du 16/12/2026 — renommage `yaor-explorateur` → `yaor-explorer`

Convention du dépôt : le code (noms de fichiers, symboles, options)
s'écrit en anglais (docs/12-contributing/02-commits.md) — or le nom du
comportait en français. Renommage du crate, du binaire, du rôle compilé
(`[clients] files` par défaut), de l'`Exec` du `.desktop`, des sondes
QA, des gardes du build et de la documentation. Inchangés : l'app_id
« yaor-files » et l'id `.desktop` « yaor-files » (mappés par le panel),
et le nom affiché « Fichiers » (maquette `classique/06`).

## Note du 16/12/2026 — scan-out logiciel : damage complète (patch smithay)

Revalidation pratique en QEMU (session série ttyS0 + captures) : la session
tourne (compositor, panel, thème d'usine, fond d'écran chargés) mais l'écran
restait figé sur un bruit de canaux — sur virtio-gpu et simpledrm. Trace
smithay `RUST_LOG=smithay=trace` : « rendering 6 elements on the primary
plane » puis « skipping primary plane, no damage » à chaque frame. Cause :
le renderer logiciel (llvmpipe derrière `YAOR_SOFTWARE_OK`) ne remonte
aucune damage bien qu'il ait rendu des éléments ; smithay en conclut « rien
rendu » et saute le commit atomique — aucun scan-out.

Correctif : `patches/smithay-0.7.0-damage-complete-scanout.patch` — quand des
éléments ont été rendus sur le plan primaire, scanner la carte entière au
lieu de sauter le frame (repli minimal, style anvil ; application idempotente
dans `04_chroot_build.sh`, marqueurs aval levés pour recompiler). Le
performance du chemin logiciel n'est pas le sujet : c'est la correction
« rendu ≠ rien rendu ». Revalidation visuelle attendue après reconstruction.

## Note du 17/12/2026 — correction de diagnostic et pré-revalidation par hot-swap

Le « bruit de canaux » du 16/12 était une erreur de lecture de la capture :
la comparaison pixel à pixel montre que le compositor de l'ISO rend
correctement (93,8 % des pixels strictement identiques au fond
`fond_ecran_sombre.png`, taskbar 48 px dessinée avec horloge). Sans le
correctif smithay, seule la première frame est commitée, d'où l'impression
d'écran figé — le correctif reste donc nécessaire.

Mécanisme de vérification avant reconstruction (demandé par le porteur) :
`qa/mk-hotfix-iso.sh` fabrique un média `YAOR-HOTFIX` avec les binaires
release de l'hôte (glibc 2.44 identique à l'invité) ; `qa/qa-hotswap.sh` +
`qa/hotswap-swap.py` bootent l'ISO desktop avec ce second média, arrêtent
`yaor-session`, remplacent `/usr/bin/yaor-*`, relancent et capturent. Avec
le compositor patché : les trois profils s'affichent et basculent à chaud
(5,8 à 9,8 % de pixels changés par bascule) ; géométries mesurées conformes
aux planches (taskbar 48 px, barre Tiling 36 px, dock 242×85, widget 340).
`qa/qa-desktop-visual.sh` § 2 ré-aligné sur les chaînes réellement émises
(24/24 dans l'invité) : les jetons « rechargement : profil … - dock … »
n'existent plus (le dock est arrêté/désactivé par le launcher), et Tiling
n'a pas de taskbar basse (design `07-desktop-modes.md`). Détail : rapport
de test § 4f.

Reconstruction ISO du 17/12 : `04` (`configure-system` + `yaor-components`
avec smithay patché) → `05` → `06` ; SHA-256 desktop
`940b0f26…cdfc2e59`. Session QEMU sans hot-swap : les trois profils
s'affichent et basculent à chaud (5,6 à 9,8 % de pixels changés), 24/24
sur `qa-desktop-visual.sh` (rapport § 4g). Reste la revue visuelle du
porteur (check-liste `09`).

## Note du 20/12/2026 — retrait de Rio et Luciole (amendements ADR-030/031)

Décision du porteur (lot J0 de la roadmap de complétion) : `rio` (terminal)
et `luciole` (fichiers) sont **retirés du dépôt, du build, de la configuration
et des tests** — plus livrés ni par défaut, ni en surcharge documentée. Les
rôles `terminal` et `files` sont tenus exclusivement par `yaor-terminal` et
`yaor-explorer`, clients natifs de la présente ADR.

Démantelés avec eux : les entrées `sources/manifest.tsv` et les phases de
build (`phase_rio`, `phase_luciole`, `phase_glslang`, `phase_libattr`,
`phase_libacl`, `phase_libarchive`, `phase_tomlplusplus`, `phase_nlohmann_json`,
`phase_stb`, `phase_librsvg2`), la terminfo et les configurations propres à
Rio, le loader SVG de gdk-pixbuf (librsvg 2.56.4 système n'existe plus ; GTK4
conserve son sous-projet 2.40.23) et les dépendances qui n'existaient que
pour Luciole. `fuzzel` (surcharge du lanceur) et `mako` (notifications en
option) restent les seuls clients tiers.

Le rootfs incrémental est purgé de ces résidus et un garde-fou de
non-régression dans `phase_yaor_components` interdit leur retour. Les rôles
restants (`launcher` fuzzel, `notifications` yaor-notifyd/mako) ne changent
pas. La revalidation E2E QEMU (7 tests) a accompagné la reconstruction
d'image du 20/12/2026 : **7/7 PASS** (rapport § 4h de
`docs/06-testing/03-test-report.md`).
