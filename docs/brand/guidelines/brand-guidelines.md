# Guide de marque : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Date** 30/11/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner

## 1. L'emblème

L'emblème est une cathédrale de canyon lumineuse ambre sur fond sombre, avec le wordmark
« YAOR OS ». Les maîtres vectoriels sont `logo-primary.svg` (verrouillage complet) et
`logo-mark.svg` (emblème seul) dans `maquettes/brand/exports/`. Le PNG
`yaor-os-amber-emblem.png` est conservé comme œuvre d'origine.

| Emploi | Taille | Fichier |
|---|---|---|
| Barre supérieure | 24×24 | `logo-mark-24.png` |
| Tuile de dock | 56×56 | `logo-mark-56.png` |
| Menu / volet | 24 à 32 px | `logo-mark-32.png` |
| Support de communication | selon support | `logo-primary.svg` (ou PNG 512/1024) |

L'asset installé (`/usr/share/yaor/logo.png`) est le maître 128 px du nouveau mark ;
le bitmap 24×24 incorporé dans `yaor-panel` ne sert plus que de **repli** lorsque
`logo.path` est vide.

## 2. Zone de respiration

L'emblème ne touche jamais un bord ni un autre élément. La marge minimale exacte
(proportion de la hauteur) n'est pas encore fixée : `À DÉFINIR` — responsable : porteur du
projet ; échéance : avant v1.0. En attendant, appliquer une marge au moins égale à la
largeur du wordmark et ne jamais rogner l'emblème.

## 3. Couleurs

La palette canonique est `brand/color/palette.md`. L'accent `#FF7A1A` est réservé au
focus, à l'action et aux jauges ; il ne devient pas un fond de texte courant.

## 4. Typographie

Inter Regular et SemiBold (`brand/geometry/typography.md`). Le wordmark fait partie de
l'emblème : il n'est pas recomposé.

## 5. Matière

Le verre est la matière de l'interface, pas un logo. Il se compose d'un fond flouté, d'une
teinte graphite, d'un liseré spéculaire et d'un grain discret. Il ne doit jamais réduire
le contraste du texte.

## 6. Voix

- Français direct, à la deuxième personne.
- Un message dit ce qui s'est passé et ce que l'utilisateur peut faire.
- Pas de jargon interne (YN1, SIGHUP, A/B) sans explication.
- Pas d'enthousiasme forcé, pas de point d'exclamation.

## 7. Applications

| Support | Règle |
|---|---|
| Interface | Palette et typographie du thème actif ; aucun logo redessiné |
| Image ISO / site | Emblème sur graphite, accent en petite surface |
| Impression | Graphite et accent ; pas de verre, pas de dégradé de transparence |
| Favicon / petite taille | Emblème seul, sans wordmark, si la lisibilité l'exige |

## 8. Vérification

Une déclinaison est conforme si elle utilise les fichiers de référence, la palette
canonique et ne tombe pas dans les cas de `brand/guidelines/misuse.md`.
