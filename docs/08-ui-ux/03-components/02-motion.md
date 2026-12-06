# Mouvement : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 30/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Principe

Le mouvement sert la compréhension de l'état (d'où vient une surface, ce qui a changé),
jamais la décoration. Une animation ne doit ni retarder une action, ni bloquer une entrée,
ni masquer un échec.

## 2. Paramètre

`anim_ms` dans `[theme]` : 0 à 600 ms, défaut 150 ms. `0` désactive toute animation.

| Valeur | Effet |
|---|---|
| `0` | Aucune animation (accessibilité, QA) |
| `150` | Défaut : ouverture des fenêtres |
| `> 300` | Déconseillé : perçu comme lent |

## 3. Animations définies

| Animation | Durée | Courbe | État |
|---|---|---|---|
| Ouverture d'une fenêtre | `anim_ms` | sortie douce | Livrée |
| Fermeture d'une fenêtre | — | — | Non livrée (limitation v0.7) |
| Ouverture d'un outil | — | — | Non animée (carte immédiate) |
| Bascule de profil | — | — | Immédiate (rechargement) |

Aucune animation de fermeture n'est promise tant qu'elle n'est pas implémentée.

## 4. Accessibilité

- `anim_ms = 0` est le mécanisme d'arrêt des animations ; il est documenté et testable.
- La détection système « réduire les animations » n'existe pas encore : `À DÉFINIR` —
  responsable : mainteneur ; échéance : v0.8.
- Une animation ne doit jamais être le seul signal d'un changement d'état.

## 5. Vérification

Sondes stables avec `anim_ms = 0` ; revue visuelle avec la valeur par défaut.
