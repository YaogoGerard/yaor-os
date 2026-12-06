# Couleurs : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

La palette « Braise » est définie par ADR-028 et implémentée dans le bloc `[theme]` de
`components/yaor-config/default.toml`. Ce document explique les rôles ; les valeurs
exécutables sont dans `08-ui-ux/02-system/06-design-tokens.json`.

## 1. Palette de base

| Rôle | Valeur | Jeton | Emploi |
|---|---|---|---|
| Graphite nuit | `#0B0D12` | `panel_bg` | Fond des barres, panneaux, menu |
| Surface | `#181C25` | `button_bg` | Boutons, champs, cartes |
| Accent | `#FF7A1A` | `accent` | Focus, action primaire, jauges |
| Accent sombre | `#C85A0B` | `accent_dark` | Bordure, survol, pression |
| Texte | `#F4F1EC` | `text_fg` | Titres et corps |
| Texte secondaire | `#98A0B3` | `text_gray` | Métadonnées, aides |
| Séparateur | `#232834` | `separator` | Traits et bordures neutres |
| Succès | `#34D399` | `ok` | État sain, confirmation |
| Alerte | `#FBBF24` | `warn` | Avertissement |
| Danger | `#F87171` | `danger` | Erreur, action destructive |

## 2. Matière verre

| Rôle | Valeur | Jeton |
|---|---|---|
| Teinte | `#0C1017` | `glass_tint` |
| Liseré | `#FFEBD638` (alpha 56/255) | `glass_border` |
| Opacité de teinte | 0,52 | `glass_opacity` |
| Saturation du fond | 1,4 | `glass_saturation` |
| Reflet haut | 0,55 | `glass_highlight` |
| Grain | 0,03 | `glass_grain` |
| Rayon de flou | 24 px | `glass_blur` |

Le verre est calculé sur le fond d'écran flouté une fois, puis teinté et découpé à la
position de chaque surface (ADR-027). Les ratios des couleurs opaques figurent dans
`07-brand/03-color/02-contrast-matrix.md` ; ils ne prouvent pas le contraste du rendu composite. Il ne floute pas les fenêtres situées derrière une
barre : cette capacité est prévue pour v0.8 ([`préparation GL`](../../06-testing/05-gl-preparation-v07.md)).

## 3. Présets

| Préset | Accent | Usage |
|---|---|---|
| `glass-braise` | `#FF7A1A` | Défaut de fabrication |
| `glass-glacier` | bleu froid | Variante |
| `glass-amethyste` | violet | Variante |
| `glass-emeraude` | vert | Variante |
| `flat` | palette v0.6 | Rendu opaque, retour arrière |

Les variantes remplacent l'accent et la teinte, pas les rôles sémantiques. Un préset est
un jeu complet de champs `[theme]` ; `yaor-ctl theme tune` passe le nom à `custom`.

## 4. Règles

1. **Contraste** : 4,5:1 minimum pour le texte courant, 3:1 pour les éléments graphiques
   nécessaires (REQ-NF-003). Une couleur de texte ne se pose jamais sur une teinte de
   verre sans vérification.
2. **Sémantique stable** : succès, alerte et danger ne changent pas de sens d'un préset à
   l'autre.
3. **Pas de couleur en dur** : un composant lit le thème ; une valeur invalide retombe
   sur la couleur canonique, jamais sur du noir.
4. **Pas de couleur seule** : un état est aussi porté par une forme, un libellé ou une
   icône (accessibilité daltonisme).

## 5. Vérification

`TEST-A11Y-003` (contraste), `TEST-UI-005` (présets et retour `flat`),
`qa/qa-glass.sh` (bornes et relecture).
