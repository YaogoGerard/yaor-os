# Modes de bureau : YAOR OS

> **Version** 0.5 · **Statut** En relecture · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —


Le bureau YAOR offre trois profils d'organisation des fenêtres
(REQ-SW-008/009/010). Les trois modes utilisent le même **Desktop
Core** : mêmes primitives du design system, même gestion des
surfaces Wayland/X11, même format de configuration déclarative
(REQ-SW-015) — seul le choix de layout et les éléments de shell
changent.

Rendus cibles : `maquettes/ui-ux/screens/` (hors `docs/`).
Le profil d'usine est **Classique** (`components/yaor-config/default.toml`) :
un bureau vierge démarre sur le rendu de référence, jamais dans un état
hybride, et le dialog « Profils » présélectionne la carte Classique.

## Classic / Windows-like — REQ-SW-008, TEST-UI-001

Rendu : `maquettes/ui-ux/screens/classique/07-ecran.png`.

- **Taskbar en bas, façon Windows 11** : groupe **centré** — bouton
  Démarrer (emblème), bouton Recherche puis cibles 40×40 (icône réelle
  de chaque application ; indicateur d'état 12 × 2 sous l'icône — barre
  courte grise pour une fenêtre ouverte, barre pleine ambre pour la
  fenêtre active ; un clic sur l'application déjà active la
  **minimise**, comme Windows 11) — et zone d'état à droite (réseau,
  son, batterie, heure et date empilées ; le tray ouvre le centre de
  contrôle) ;
- **Menu d'applications** centré au-dessus de la taskbar (champ de
  recherche qui ouvre le lanceur, épinglées) ;
- **Fenêtres flottantes** : placement libre centré, empilement,
  raise au clic, move/resize interactifs, minimiser/restaurer ;
- **Décorations serveur** : barre de titre + réduire/agrandir/fermer
  (le compositor dessine, conforme au modèle Windows-like).

Implémentation 1b.c : la taskbar basse est une seconde surface
layer-shell (`Top`, ancrée bas, zone exclusive 48 px) du panel. La
liste des fenêtres et les actions (activation, restauration) passent
par le protocole standard **`wlr-foreign-toplevel-management` v1** :
le compositor publie les toplevels mappées (titre, app_id, état
activated/minimized — uniquement sur changement), le panel rend une
cible 40×40 par fenêtre (icône résolue depuis le `.desktop`/thème
d'icônes, repli glyphe YAOR) et envoie `activate` / `unset_minimized`
au clic. Le menu Démarrer complet (recherche + épinglées) reste hors
périmètre du jalon v0.6.

État d'implémentation (jalon v0.6) :

| Étape | Contenu | État |
|---|---|---|
| 1 | Socle layer-shell (barre haute, volet menu, habillage ambre) | Livrée (TEST-UI-001 vert) |
| 1b.a | Fenêtres flottantes + minimiser/restaurer (`Mod+m`) | **Livrée** (`t-yaor-float` 25/25 ×2) |
| 1b.b | Décorations serveur (barre de titre, boutons) | **Livrée** (`t-yaor-float` 36/36 — SSD focus ambre / repos gris) |
| 1b.c | Taskbar basse (liste de fenêtres, restauration au clic) | **Livrée** (`t-yaor-taskbar` 17/17 — protocole standard `wlr-foreign-toplevel-management` v1) |
| — | **Lancement des surfaces par le profil** (`launcher.rs` : panel à l'ouverture, dock en macOS-like, SIGHUP transmis aux enfants puis réconciliation) | **Livrée** (`t-yaor-launcher` 24/24 + 6/6) |

## macOS-like — REQ-SW-009, TEST-UI-002

Rendu : `maquettes/ui-ux/screens/cupertino/07-ecran.png`.

- **Barre de menus supérieure** : nom de l'application active en gras
  (résolu depuis son `.desktop`, « Finder » sans fenêtre active), menus
  Fichier…Aide, « Profils », puis zone d'état à droite ;
- **Dock** centré en bas : applications **épinglées toujours visibles**
  (Fichiers, Terminal, Réglages) puis applications ouvertes non épinglées
  — une tuile par application, comme macOS —, icône réelle (repli
  tuile-glyphe), lanceur YAOR (ouvre le lanceur d'applications),
  point d'état, survol qui soulève la tuile (1.0 → 1.2 en 150 ms) et
  pastille d'app active qui grandit depuis la ligne basse (150 ms) ;
  cliquer une application fermée la lance, une application ouverte la
  restaure/active ;
- **Fenêtres flottantes** aux « feux tricolores » macOS (rouge fermer,
  jaune minimiser, vert agrandir, à gauche, grisés sans focus) ;
- **Dialog « Profils de bureau »** : cartes Classique / macOS-like /
  Tiling avec badge **Actif**, `Annuler` / `Appliquer` ;
- **Widget « Système »** (`yaor-widget`) : carte du bureau en haut à
  droite (jeton « Widget » : 340 de large, `rounded 16`, padding 16 ;
  verre du thème, ombre `0 22 50`), jauges **CPU / mémoire / disque** en
  temps réel (relecture toutes les 2 s ; lecteur indisponible : « — »,
  jamais simulé). Couche Bottom, sans zone exclusive, clics traversants —
  les fenêtres gardent tout l'écran. Lancé par le profil macOS-like seul
  (`[clients] widget`, `[widget] visible`).

État : **livré** — barre de menus, dock centré, widget système et dialog
« Profils de bureau » (étape 2 et 3), rendu v0.8 « maquettes 2026 »
(ambre `#E8862E`, ADR-033). Preuve historique : `t-yaor-profil` **24/24 + 3** et `t-yaor-launcher` **24/24 + 6/6**, consignés dans `01-product/06-milestones.md` (harnais hors dépôt) ; `06-testing/04-evidence-graphics.md` ne couvre pas le dock ni le changement de profil. Le widget attend sa revalidation QEMU (reconstruction d'ISO).

## Tiling — REQ-SW-010, TEST-UI-003

Rendu : `maquettes/ui-ux/screens/tiling/07-ecran.png`.

- **Fenêtres organisées automatiquement** : maître + pile (layout
  `master-stack`, ratio 58 % et gaps 8 — maquette Tiling 2026) ;
- **Barre supérieure** : espaces de travail (1-5), titre de la
  fenêtre focusée — repli sur le nom de l'application quand le client
  ne publie pas de titre (cas de Rio), comme la barre de Hyprland —,
  indicateur de layout, état système ; pas de taskbar basse
  (contrairement à Classique) ;
- **Navigation clavier** : focus, ratio, close/quit (raccourcis
  `keys.*` de la configuration) ;
- **Espaces de travail** (`yaor-ctl workspace N`).

État : layout maître+pile **livré** (v0.5, `t-yaor-tiling` 26/26 +
6/6) ; **espaces de travail livrés** (v0.6 : 1-5 en barre, cliquables,
`yaor-ctl workspace N`, `t-yaor-espaces` 36/36 + 5/5) ; changement de
profil à chaud **livré et prouvé** (v0.6 : `t-yaor-profil` 24/24 + 3,
fusion des espaces prouvée par `t-yaor-espaces`).

## Changement de profil

Les trois modes partagent le Desktop Core : changer de profil
applique une autre configuration de layout et de shell **sans
changer la logique** (voir [`../research/user-flows.md`](../01-research/04-user-flows.md)).
Un profil ne modifie jamais la présentation d'un autre ni le cœur.

**Qui lance les surfaces ?** Le compositor (`launcher.rs`, v0.6) :
le panel est lancé à l'ouverture de session (voulu des trois
profils), le dock au passage en macOS-like et terminé en sortant —
enfants du compositor. Au SIGHUP le signal est transmis aux enfants
existants d'abord (chaque client relit `desktop.toml` et se
masque/se remasque), puis le launcher réconcilie (dock lancé ou
terminé). Porte QA : `YAOR_SHELL_AUTOSTART=0` coupe le lancement
automatique (défaut ON à l'image). Preuve : `t-yaor-launcher`
24/24 + 6/6 — les trois profils dans une même session (rendus
`~/yaor-qa/renders/demo-{classique,macos,tiling}.png`).
