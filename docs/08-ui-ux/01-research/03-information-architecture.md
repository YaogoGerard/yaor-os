# Architecture de l'information : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Carte des surfaces

```text
Bureau
├── Barre supérieure
│   ├── Menu YAOR
│   │   ├── Recherche / applications épinglées
│   │   ├── Profils de bureau
│   │   └── Alimentation
│   ├── Indicateurs et tray
│   │   └── Centre de contrôle
│   │       ├── Réseau / volume / luminosité / batterie (si disponibles)
│   │       ├── Silence / thème
│   │       └── Historique des notifications
│   └── Horloge
├── Fenêtres et espaces de travail
│   ├── Décorations de fenêtre
│   ├── Taskbar (profil classique)
│   ├── Dock (profil macOS-like)
│   └── Tiling maître + pile (profil tiling)
└── Outils superposés
    ├── Notifications
    ├── Lanceur fuzzel (applications, mode dmenu)
    └── Sélecteur / vue d'ensemble
```

## 2. Principes de navigation

- Les outils s'ouvrent depuis un raccourci ou une entrée visible ; Échap ferme l'outil.
- Les profils modifient la composition, pas les capacités du Desktop Core.
- Les éléments matériels absents (batterie, mixer) sont masqués plutôt que simulés.
- Une action de configuration explicite est confirmée avant écriture ; `Annuler` ne
  modifie pas le fichier.

## 3. États et limites

Cette carte décrit la version v0.7 d'après `research/user-flows.md`; elle n'est pas une
maquette exhaustive de toutes les pages. Le panneau Réglages reste centré sur thème et
bureau. Les préférences sonores, de langue et d'accessibilité ne sont pas disponibles en
v0.7.

## 4. Vérification

Comparer cette carte aux parcours dans `user-flows.md` et au code lors de chaque ajout de
surface. L'organisation n'a pas été validée par une étude auprès d'utilisateurs.
