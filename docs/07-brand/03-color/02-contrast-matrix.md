# Matrice de contraste : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

> **Mise à jour (16/12/2026).** Matrice recalculée pour la palette des maquettes 2026
> (ADR-033) : nuit `#0B0B0F`, fenêtres `#17171D`, élevée `#1B1B22`. Les ratios de
> l'ancienne palette v0.7 (`#0B0D12` / `#181C25`) ne s'appliquent plus.

## 1. Méthode

Ratios calculés à partir des valeurs HEX opaques selon la formule de luminance relative
WCAG 2.x (sRGB linéarisé). Les ratios ne remplacent pas une mesure sur les surfaces
réelles : le verre est composite et ses couleurs finales dépendent du fond flouté. Un
contraste conforme doit être vérifié dans le rendu final, thème par thème.

Seuils de référence : texte courant 4,5:1 (WCAG AA) ; grand texte et composants
non textuels essentiels 3:1. Source : W3C, WCAG 2.2, critères 1.4.3 et 1.4.11,
<https://www.w3.org/TR/WCAG22/>.

## 2. Couleurs foreground sur fonds opaques

| Premier plan | Fond nuit `#0B0B0F` | Fond fenêtre `#17171D` | Fond élevée `#1B1B22` |
|---|---:|---:|---:|
| Texte `#F2E8DC` | 16,23:1 — AA/AAA | 14,75:1 — AA/AAA | 14,15:1 — AA/AAA |
| Secondaire `#B8B2A8` | 9,33:1 — AA/AAA | 8,47:1 — AA/AAA | 8,13:1 — AA/AAA |
| Tertiaire `#8C8C98` | 5,91:1 — AA | 5,37:1 — AA | 5,15:1 — AA |
| Accent `#E8862E` | 7,37:1 — AA/AAA | 6,70:1 — AA | 6,43:1 — AA |
| Accent clair `#FFB259` | 11,01:1 — AA/AAA | 10,00:1 — AA/AAA | 9,59:1 — AA/AAA |
| Accent sombre `#B96A1F` | 4,81:1 — AA | 4,37:1 — grand texte/graphique | 4,19:1 — grand texte/graphique |
| Accent profond `#7A3E10` | 2,36:1 — échec | 2,14:1 — échec | 2,06:1 — échec |
| Succès `#8BD17C` | 10,77:1 — AA/AAA | 9,78:1 — AA/AAA | 9,38:1 — AA/AAA |
| Alerte `#FBBF24` | 11,77:1 — AA/AAA | 10,69:1 — AA/AAA | 10,26:1 — AA/AAA |
| Danger `#E85C4A` | 5,67:1 — AA | 5,15:1 — AA | 4,94:1 — AA |

Renversement (bouton primaire ambre plein) : texte nuit `#0B0B0F` sur accent
`#E8862E` = **7,37:1 — AA/AAA** ; texte ivoire sur accent = 1,00:1 → **échec**.

## 3. Décisions d'usage

- Texte, texte secondaire et sémantiques sur les trois fonds : conformes AA (le
  secondaire et le texte atteignent AAA).
- Texte tertiaire (`#8C8C98`) : AA seulement — réservé aux métadonnées, jamais au
  corps de texte courant.
- Accent sur fond sombre : conforme AA pour le texte courant et les composants ;
  ne pas poser du texte ivoire sur un aplat ambre (utiliser du texte nuit : 7,37:1).
- Accent sombre (`#B96A1F`) : bordures et pression ; sous 4,5:1 sur les surfaces
  fenêtres/élevées — pas de texte courant.
- Accent profond (`#7A3E10`) : décoratif uniquement (dégradés de l'emblème,
  profondeur) — jamais texte ni icône porteuse d'information.
- Couleurs sémantiques : sur fond sombre, conserver aussi icône ou libellé ; ne pas
  poser du texte ivoire sur leur aplat.
- Aucune conclusion AA n'est donnée pour le verre, les dégradés, transparences ou
  états d'animation avant mesure sur capture représentative.

## 4. Reproduction

Les ratios ont été calculés le 16/12/2026 avec la formule WCAG pour les codes couleurs
ci-dessus (valeurs des jetons `08-ui-ux/02-system/06-design-tokens.json` v0.8.0).
Vérification indépendante recommandée avant statut **Validé**.