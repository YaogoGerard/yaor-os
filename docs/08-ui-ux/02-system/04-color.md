# Couleurs : YAOR OS

> **Version** 0.4 · **Statut** Brouillon · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

La palette du bureau est définie par l'ADR-033 (jetons des maquettes 2026,
`maquettes/ui-ux/screens/yaor-desktop-tokens.md`) et implémentée dans le bloc `[theme]` de
`components/yaor-config/default.toml`. Ce document explique les rôles ; les valeurs
exécutables sont dans `08-ui-ux/02-system/06-design-tokens.json`.

## 1. Palette de base

| Rôle | Valeur | Jeton | Emploi |
|---|---|---|---|
| Nuit | `#0B0B0F` | `panel_bg` | Fond des barres, panneaux, menu |
| Surface fenêtre | `#17171D` | `surface` | Corps de fenêtre |
| Surface contenu | `#0F0F13` | `surface_content` | Zone de contenu |
| Surface élevée | `#1B1B22` | `surface_elevated` | Dialogues, notifications |
| Surface carte | `#1A1A21` | `surface_card` | Tuiles, éléments de liste, boutons |
| Accent | `#E8862E` | `accent` | Focus, action primaire, jauges, dock actif |
| Accent clair | `#FFB259` | `accent_light` | Icône active, sélection |
| Accent profond | `#7A3E10` | `accent_deep` | Dégradé de l'emblème, profondeur |
| Accent sombre | `#B96A1F` | `accent_dark` | Bordure, survol, pression |
| Texte primaire | `#F2E8DC` | `text_fg` | Titres et corps |
| Texte secondaire | `#B8B2A8` | `text_gray` | Libellés, menus |
| Texte tertiaire | `#8C8C98` | `text_muted` | Métadonnées, sections |
| Séparateur | `#26262C` | `separator` | Traits et bordures neutres |
| Succès | `#8BD17C` | `ok` | État sain, confirmation, jauges saines |
| Alerte | `#FBBF24` | `warn` | Avertissement |
| Danger | `#E85C4A` | `danger` | Erreur, bouton fermer (feux) |

Les surfaces et le texte sont des **niveaux** (ADR-033) : un composant choisit le niveau
de sa position dans la hiérarchie d'élévation, jamais une couleur locale.

## 2. Matière verre

| Rôle | Valeur | Jeton |
|---|---|---|
| Teinte | `#0E0E12` | `glass_tint` |
| Liseré | `#FFFFFF1A` (blanc 10 %) | `glass_border` |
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
| `glass-braise` | `#E8862E` | Défaut de fabrication (jetons 2026) |
| `glass-glacier` | bleu froid | Variante |
| `glass-amethyste` | violet | Variante |
| `glass-emeraude` | vert | Variante |
| `flat` | palette v0.6 | Rendu opaque, retour arrière |

Les variantes ne remplacent que l'accent (et ses dériviés clair/profonde), pas les
surfaces, le texte ni les rôles sémantiques — « la palette reste celle de YAOR »
(jetons 2026, section « À ne pas faire » des maquettes). Un préset est un jeu complet de
champs `[theme]` ; `yaor-ctl theme tune` passe le nom à `custom`.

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
