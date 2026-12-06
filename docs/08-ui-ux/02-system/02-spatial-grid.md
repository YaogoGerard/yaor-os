# Grille et espacements : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 30/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Grille de base

Unité de base : **4 px**. Les espacements et tailles d'éléments sont des multiples de 4
lorsque la mesure est libre ; les valeurs imposées par le système (zone exclusive, dock)
sont documentées ci-dessous et priment.

## 2. Repères mesurés

| Élément | Valeur | Source |
|---|---|---|
| Barre supérieure | 24 px de zone exclusive | `desktop.toml`, QA |
| Taskbar v0.7 | 36 px de haut | `handover-v07-glowup.md` |
| Dock (macOS-like) | hauteur 72 px, tuile 56 px | `[dock]` |
| Marge intérieure du dock | 10 px, pas de 10 px | `[dock]`, QA |
| Distance du dock au bas | 10 px | QA |
| Cascade / nouvelle fenêtre flottante | 24 px | `desktop-core` |
| Boutons de fenêtre | ~28 px | `compositor` |
| Rayon des coins | 14 px (2..24) | `[theme] corner_radius` |

Le dock n'a **aucune zone exclusive** : les fenêtres gardent tout l'écran. Seules la barre
et la taskbar réservent une bande.

## 3. Mise en page des profils

| Profil | Barre haute | Taskbar | Dock | Fenêtres |
|---|---|---|---|---|
| `classic` | oui | oui (36 px) | masqué | flottantes |
| `macos` | oui (menus) | masquée | oui (centré) | flottantes |
| `tiling` | oui | oui | masqué | maître + pile |
| section absente | oui | oui | si lancé | selon `[layout] mode` |

## 4. Règles

- Une surface masquée ne réserve aucun espace et ne capte aucun clic.
- Le redimensionnement respecte les tailles minimales des composants ; une fenêtre ne
  descend pas sous la taille de ses contrôles.
- Les marges d'un outil superposé sont symétriques ; la carte est centrée ou ancrée selon
  le cas, jamais collée au bord sans marge.

## 5. Vérification

Géométries mesurables sur les maquettes (`maquettes/ui-ux/screens/`) et par différence de
tiling (`TEST-UI-001` à `003`).
