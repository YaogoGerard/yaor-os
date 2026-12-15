# Design — les 3 bureaux et le socle (rendus cibles)

Rendus haute-fidélité de l'expérience cible de chaque profil, identité
« ambre sur noir » ([`docs/07-brand/`](../../../docs/07-brand/)). Ce sont
des **cibles design** : ils montrent le produit visé, pas l'état
livré — l'état réel de chaque profil est suivi dans
[`07-desktop-modes.md`](../../../docs/08-ui-ux/02-system/07-desktop-modes.md)
et les jalons associés.

| Dossier | Planches | Profil | Exigence | Jalon |
|---|---|---|---|---|
| [`classique/`](classique/) | 8 (00→07) | Classique (Windows-like) | REQ-SW-008 | v0.6 étape 1b |
| [`cupertino/`](cupertino/) | 6 (02→07) | Cupertino (macOS-like) | REQ-SW-009 | v0.6 étape 2 |
| [`tiling/`](tiling/) | 6 (02→07) | Tiling | REQ-SW-010 | v0.6 étape 3 |
| [`socle/`](socle/) | 17 (00→16) | Kit de composants commun | — | — |

Les **assets réels embarqués dans le système** (emblème du panel,
fond d'écran du compositor — jalon v0.6 étape 1e) vivent dans
[`components/yaor-assets/assets/`](../../../components/yaor-assets/assets/) :
c'est la crate qui les décode, et le chroot de build n'y accède que
par le montage `/build/components`.

## Refonte 2026 — lecture des kits UI de référence

Nouvelle passe de design pour les trois profils, construite à partir de
la **lecture des kits de référence** (non copiés) :

- *Apple macOS 27 UI Kit* (Sketch) — relevé les tailles de barres, rayons,
  ombres, matériaux translucides et échelles typographiques ;
- *Windows UI kit (Community)* sur Figma — anatomie de la barre de titre,
  du menu Démarrer et des boîtes de dialogue.

Ce qui a été retenu : hiérarchie des surfaces, matériaux flous, ombres
portées à deux couches, densité des barres latérales.
Ce qui a été écarté : les assets Apple (icônes, glyphes) — remplacés par
des jeux **open-source** — et les couleurs système, remplacées par la
palette ambre de YAOR.

| Livrable | Fichier | État |
|---|---|---|
| Socle commun — 17 pages de composants | [`socle/`](socle/) | prêt |
| Profil Classique | [`classique/`](classique/) | prêt |
| Profil Cupertino | [`cupertino/`](cupertino/) | prêt |
| Profil Tiling | [`tiling/`](tiling/) | prêt |
| Jetons (couleurs, type, géométrie, ombres) | [`yaor-desktop-tokens.md`](yaor-desktop-tokens.md) | prêt |

Crédits des ressources open-source utilisées : **Lucide** (icônes, ISC),
**Inter** (SIL OFL 1.1), **JetBrains Mono** (SIL OFL 1.1).

### Socle — 17 pages

Même périmètre qu'un kit système complet (≈ 3 400 composants dans le kit
macOS de référence), mais construit entièrement dans la palette YAOR :
aucune couleur, icône ou métrique système n'est reprise. La spécification
partagée de mise en page est dans [`_gabarit.md`](_gabarit.md).

| Page | Contenu |
|---|---|
| [`00-couverture`](socle/00-couverture.png) | sommaire, identité |
| [`01-couleurs`](socle/01-couleurs.png) | palette, échelles neutres, états, transparences |
| [`02-typographie`](socle/02-typographie.png) | échelle Inter, mono JetBrains, rôles |
| [`03-materiaux`](socle/03-materiaux.png) | matériaux, élévation, rayons |
| [`04-grille`](socle/04-grille.png) | grille, espacements, alignements |
| [`05-boutons`](socle/05-boutons.png) | primaire, secondaire, fantôme, danger, tailles |
| [`06-controles`](socle/06-controles.png) | interrupteurs, cases, radio, curseurs, jauges |
| [`07-champs`](socle/07-champs.png) | saisie, recherche, sélecteurs, zones de texte |
| [`08-menus`](socle/08-menus.png) | menus, sous-menus, items cochés, raccourcis |
| [`09-dialogues`](socle/09-dialogues.png) | dialogues, alertes, confirmations |
| [`10-popovers`](socle/10-popovers.png) | popovers, infobulles, notifications |
| [`11-barres-laterales`](socle/11-barres-laterales.png) | barres latérales, listes, tableaux |
| [`12-iconographie`](socle/12-iconographie.png) | jeux d'icônes, tailles, usages |
| [`13-etats`](socle/13-etats.png) | états interactifs (survol, focus, actif, désactivé) |
| [`14-accessibilite`](socle/14-accessibilite.png) | contrastes, focus visible, cibles tactiles |
| [`15-regles`](socle/15-regles.png) | règles d'usage des composants (à faire / à éviter) |
| [`16-theme-clair`](socle/16-theme-clair.png) | jetons du thème clair |

La [planche de contact](_planches/00-socle.png) montre les 17 pages d'un
coup d'œil. Fichier source : document OpenPencil
[`../interface.op`](../interface.op) (17 pages) ; les exports PNG font foi.
Le kit Classique a également sa source native : [`../kit-classique.op`](../kit-classique.op)
(8 pages). Les profils Cupertino et Tiling n'ont pour l'instant que leurs exports
Figma du 14/12/2026 (`kit-cupertino.fig`, `kit-tiling.fig`) comme source.

## Relations

- Spécification d'enrichissement du bureau (états, animations,
  micro-feedback) :
  [`10-desktop-enhancement-spec.md`](../../../docs/08-ui-ux/02-system/10-desktop-enhancement-spec.md) ;
- Cas de test : `TEST-UI-001/002/003` dans
  [`02-test-cases.md`](../../../docs/06-testing/02-test-cases.md).