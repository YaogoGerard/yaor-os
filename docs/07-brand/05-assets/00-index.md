# Fichiers de marque : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Les livrables binaires ne sont pas de la documentation : ils vivent dans
`maquettes/brand/exports/`, à la racine du projet.

## 1. Fichiers disponibles

| Fichier | Format | Taille | Usage |
|---|---|---|---|
| `maquettes/brand/exports/logo-mark.svg` | SVG | 512×512 | Emblème seul, référence vectorielle |
| `maquettes/brand/exports/logo-primary.svg` | SVG | 1024×1024 | Verrouillage vertical (emblème + YAOR OS) |
| `maquettes/brand/exports/logo-mono.svg` | SVG | 1024×1024 | Une couleur (ivoire) |
| `maquettes/brand/exports/logo-inverse.svg` | SVG | 1024×1024 | Fond clair (graphite) |
| `maquettes/brand/exports/logo-mark-{24,32,56,128,256,512}.png` | PNG RGBA | dérivés | Barre, dock, applications |
| `maquettes/brand/exports/logo-primary-{512,1024}.png` | PNG RGBA | dérivés | Communication |
| ~~`maquettes/brand/exports/yaor-os-amber-emblem.png`~~ | PNG RGB | — | Retiré du dépôt le 02/12/2026 ; les SVG maîtres sont la référence |

## 2. Fichiers attendus

Les maîtres vectoriels ont été redessinés le 01/12/2026 (forme simplifiée du canyon,
lisible à 24 px) et remplacent le PNG comme référence. Les dérivés raster sont générés
depuis le SVG (`rsvg-convert`), jamais retouchés à la main.

| Fichier attendu | Statut | Responsable | Échéance |
|---|---|---|---|
| Favicon web 16/32 px | `À DÉFINIR` — aucun site livré | Mainteneur | Avant v1.0 |
| Déclinaison imprimée CMJN | `À DÉFINIR` | Porteur du projet | Avant v1.0 |

## 3. Nommage

- kebab-case, sans préfixe numérique ;
- un fichier = un usage (`logo-primary`, `logo-mark`, `logo-mono`, `logo-inverse`) ;
- les exports raster indiquent la taille (`logo-mark-24.png`, `logo-mark-56.png`).

## 4. Règles

1. Ne pas placer de binaire dans `docs/`.
2. Ne pas modifier le SVG maître pour produire une déclinaison ponctuelle ; toute variante
   approuvée devient un nouveau fichier source documenté.
3. Toute nouvelle déclinaison est vérifiée contre
   `07-brand/04-guidelines/01-brand-guidelines.md` et `07-brand/04-guidelines/03-misuse.md`.
