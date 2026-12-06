# Grille de construction de l'emblème : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Fichiers maîtres

- `maquettes/brand/exports/logo-mark.svg` : `viewBox="0 0 512 512"`.
- `maquettes/brand/exports/logo-primary.svg` : verrouillage vertical sur `viewBox="0 0 1024 1024"`.
- Les formes sont vectorielles, sans image matricielle incorporée. Le logo complet n'est
  pas un symbole de police ; le wordmark est dessiné en tracés.

## 2. Grille actuelle

Le dessin existant a été simplifié pour rester reconnaissable à 24 px. Il n'a pas été
construit initialement sur une grille modulaire documentée : les coordonnées des chemins
sont une géométrie de dessin, pas la preuve d'une grille optique.

Repères mesurables pour les prochaines révisions :

| Repère | Mesure source |
|---|---:|
| Canevas emblème | 512 × 512 unités |
| Ligne de sol | y ≈ 430–446 unités |
| Tour centrale | x ≈ 198–314 unités |
| Tours latérales | x ≈ 126–386 unités |
| Largeur de ligne de sol | x ≈ 12–500 unités |

Ces bornes décrivent les coordonnées actuelles et ne sont pas des tolérances de fabrication.

## 3. Règle de modification

Toute retouche conserve les symétries bilatérales, les ouvertures en contreforme, une
silhouette lisible à 24 px et une marge transparente. Une grille optique (unité, corrections
et marges) reste `À DÉFINIR` — responsable : porteur du projet ; échéance : avant
validation finale de la marque.

## 4. Contrôle

Rendre le SVG à 24, 32, 56, 128 et 512 px ; vérifier les bords, les contreformes et la
lisibilité sur fonds graphite et ivoire. Le rendu n'est pas un test auprès d'utilisateurs.
