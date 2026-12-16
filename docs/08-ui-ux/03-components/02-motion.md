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
| `250` | Défaut : ouverture des fenêtres (fade-scale) |
| `> 300` | Déconseillé : perçu comme lent |

## 3. Animations définies

| Animation | Durée | Courbe | État |
|---|---|---|---|
| Ouverture d'une fenêtre | `anim_ms` (250) | sortie douce | Livrée : fondu + échelle 0.95 → 1.0 |
| Fermeture d'une fenêtre | — | — | Non livrée : exige un instantané hors écran de la surface (le client détruit son contenu à la fermeture) |
| Ouverture du volet menu | 150 ms | sortie douce | Livrée : glissement 10 px + fondu |
| Magnification du dock | 150 ms | sortie douce | Livrée : tuile 1.0 → 1.2, ancrée en bas |
| Pastille d'app active (dock) | 150 ms | sortie douce | Livrée : hauteur 0 → 4 px, ancrée bas ; relancée à chaque changement de focus |
| Ouverture d'un outil | — | — | Non animée (carte immédiate) |
| Bascule de profil | — | — | Immédiate (rechargement) |

Aucune animation de fermeture n'est promise tant qu'elle n'est pas implémentée. La
mécanique d'échelle de l'ouverture est réutilisable pour la fermeture dès qu'un instantané
sera disponible.

## 4. Accessibilité

- `anim_ms = 0` est le mécanisme d'arrêt des animations ; il est documenté et testable.
- La détection système « réduire les animations » n'existe pas encore : `À DÉFINIR` —
  responsable : mainteneur ; échéance : v0.8.
- Une animation ne doit jamais être le seul signal d'un changement d'état.

## 5. Vérification

Sondes stables avec `anim_ms = 0` ; revue visuelle avec la valeur par défaut.
