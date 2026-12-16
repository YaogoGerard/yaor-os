# Mouvement : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Principe

Le mouvement sert la compréhension de l'état (d'où vient une surface, ce qui a changé),
jamais la décoration. Une animation ne doit ni retarder une action, ni bloquer une entrée,
ni masquer un échec.

## 2. Paramètre

`anim_ms` dans `[theme]` : 0 à 600 ms, défaut 250 ms (ouverture des fenêtres, spec
d'enrichissement § 2). `0` désactive toute animation, y compris le volet du menu, la
magnification du dock et la pastille d'app active, qui gardent sinon leur durée propre
de 150 ms (§ 4 et § 3).

| Valeur | Effet |
|---|---|
| `0` | Aucune animation (accessibilité, QA) |
| `250` | Défaut : ouverture et fermeture des fenêtres (fade-scale) |
| `> 300` | Déconseillé : perçu comme lent |

## 3. Animations définies

| Animation | Durée | Courbe | État |
|---|---|---|---|
| Ouverture d'une fenêtre | `anim_ms` (250) | sortie douce | Livrée : fondu + échelle 0.95 → 1.0 |
| Fermeture d'une fenêtre | `anim_ms` (250) | entrée douce | Livrée : instantané hors écran (pixman) + fondu 1 → 0 + échelle 1.0 → 0.95 ; fermetures initiées par le compositor uniquement (bouton fermer, taskbar) |
| Ouverture du volet menu | 150 ms | sortie douce | Livrée : glissement 10 px + fondu |
| Magnification du dock | 150 ms | sortie douce | Livrée : tuile 1.0 → 1.2, ancrée en bas |
| Pastille d'app active (dock) | 150 ms | sortie douce | Livrée : hauteur 0 → 4 px, ancrée bas ; relancée à chaque changement de focus |
| Ouverture d'un outil | — | — | Non animée (carte immédiate) |
| Bascule de profil | — | — | Immédiate (rechargement) |

La fermeture rejoue le miroir de l'ouverture sur un **instantané hors écran** : la surface
cliente étant détruite à la fermeture, le compositor peint la fenêtre décorée (barre SSD,
bordures, ombre, surface) dans une image CPU via le renderer pixman (aucune lecture
GPU → CPU n'expose Smithay 0.7), la retire de l'espace puis fond le fantôme avec une
échelle 1.0 → 0.95 (ease-in). Limite documentée : une fermeture **initiée par le client**
(l'application quitte) ne laisse aucun signal fiable avant la destruction de la surface —
la fenêtre sort alors immédiatement, sans animation. `anim_ms = 0` : aucun instantané,
sortie immédiate.

## 4. Accessibilité

- `anim_ms = 0` est le mécanisme d'arrêt des animations ; il est documenté et testable.
- La détection système « réduire les animations » n'existe pas encore : `À DÉFINIR` —
  responsable : mainteneur ; échéance : v0.8.
- Une animation ne doit jamais être le seul signal d'un changement d'état.

## 5. Vérification

Sondes stables avec `anim_ms = 0` ; revue visuelle avec la valeur par défaut.
