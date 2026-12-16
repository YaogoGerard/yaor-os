# Thèmes : YAOR OS

> **Version** 0.3 · **Statut** En relecture · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Un thème est un **jeu de valeurs de configuration visuelle**, pas du code. Il ne modifie
jamais la logique du Desktop Core (REQ-SW-015) : le compositor et les clients relisent le
même `desktop.toml` au SIGHUP et appliquent leur part.

## 1. Présets livrés

| Préset | Matière | Accent | Usage |
|---|---|---|---|
| `glass-braise` | verre | `#E8862E` | Défaut de fabrication (jetons 2026, ADR-033) |
| `glass-glacier` | verre | bleu froid | Variante |
| `glass-amethyste` | verre | violet | Variante |
| `glass-emeraude` | verre | vert | Variante |
| `flat` | opaque | palette v0.6 | Retour arrière, QA |

Un préset est un bloc `[theme]` complet. `yaor-ctl theme set <préset>` ou l'application
Réglages réécrivent ce bloc ; `theme tune clé=valeur` règle un champ et passe le nom à
`custom`.

## 2. Champs

Les champs et leurs bornes sont définis dans `05-design/01-data-model.md` § 1.2 et
`05-design/04-config-schema.md`. Un champ absent prend sa valeur compilée ; une valeur invalide
est refusée par la CLI (code 2) et, côté rendu, retombe sur la couleur canonique.

## 3. Règles

1. Un thème ne touche ni au layout, ni aux raccourcis, ni aux profils.
2. Un thème partiel reste valable : les champs manquants gardent leur défaut.
3. `style = "flat"` doit restituer le rendu opaque v0.6, sans exception.
4. Les couleurs sémantiques (succès, alerte, danger) gardent leur sens.
5. Un thème ne doit pas dégrader le contraste exigé (REQ-NF-003).

## 4. Vérification

`TEST-UI-005` et `qa/qa-glass.sh` : présets, nom et style relus, bornes, refus, retour
`flat`. Preuves : `06-testing/06-handover-v07-verre.md`.
