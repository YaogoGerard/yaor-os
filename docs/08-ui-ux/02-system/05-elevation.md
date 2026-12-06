# Élévation et surfaces : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 30/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Niveaux

| Niveau | Surface | Rendu | Exemple |
|---|---|---|---|
| 0 | Fond | Fond d'écran (`wallpaper.path`) ou dégradé procédural | Bureau |
| 1 | Surface | Opaque `button_bg`, ombre `shadow` | Carte, champ, bouton |
| 2 | Barre | Verre : flou, teinte, liseré, reflet | Panel, dock, taskbar |
| 3 | Superposition | Carte au-dessus d'un voile | Notification, centre, lanceur |

## 2. Ombre

`shadow` (0,0 à 1,0, défaut 0,7) règle l'intensité de l'ombre portée des fenêtres et des
cartes. Une ombre ne remplace pas une bordure : au focus, la bordure accent reste le
signal principal.

## 3. Voile et bouchon

Un outil superposé n'alloue pas une surface plein écran. Il crée :

1. un **bouchon** de 1×1 pixel, étiré par `wp_viewporter`, qui porte le voile ;
2. une **carte** de la taille réelle de l'outil, qui porte le contenu.

Cette règle protège la mémoire (ADR-029) : un tampon 1920×1080 n'est jamais alloué pour
une carte de 600 px.

## 4. Règles

- Une surface masquée reste mappée mais est peinte entièrement transparente et son entrée
  est retirée : elle ne vole ni clic ni pixel.
- Le verre d'une barre ne dépend pas de son contenu : le fond est calculé une fois, la
  teinte et le liseré sont appliqués par surface.
- Aucune élévation ne doit modifier la zone utile du tiling, sauf zone exclusive déclarée
  (barre et taskbar ; jamais le dock).

## 5. Vérification

`TEST-UI-005` (verre), `TEST-UI-007` (outils superposés), captures et
`08-ui-ux/04-qa/01-audit-checklist.md`.
