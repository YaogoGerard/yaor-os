# Matrice de contraste : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Méthode

Ratios calculés à partir des valeurs HEX opaques selon la formule de luminance relative
WCAG 2.x (sRGB linéarisé). Les ratios ne remplacent pas une mesure sur les surfaces
réelles : le verre est composite et ses couleurs finales dépendent du fond flouté. Un
contraste conforme doit être vérifié dans le rendu final, thème par thème.

Seuils de référence : texte courant 4,5:1 (WCAG AA) ; grand texte et composants
non textuels essentiels 3:1. Source : W3C, WCAG 2.2, critères 1.4.3 et 1.4.11,
<https://www.w3.org/TR/WCAG22/>.

## 2. Couleurs foreground sur fonds opaques

| Premier plan | Fond graphite `#0B0D12` | Fond surface `#181C25` | Fond ivoire `#F4F1EC` |
|---|---:|---:|---:|
| Ivoire `#F4F1EC` | 17,25:1 — AA/AAA | 15,13:1 — AA/AAA | 1,00:1 — échec |
| Gris `#98A0B3` | 7,42:1 — AA/AAA | 6,51:1 — AA | 2,33:1 — échec |
| Braise `#FF7A1A` | 7,45:1 — AA/AAA | 6,54:1 — AA | 2,32:1 — échec |
| Braise profonde `#C85A0B` | 4,56:1 — AA | 4,00:1 — grand texte/graphique seulement | 3,79:1 — grand texte/graphique |
| Succès `#34D399` | 10,11:1 — AA/AAA | 8,87:1 — AA/AAA | 1,71:1 — échec |
| Alerte `#FBBF24` | 11,64:1 — AA/AAA | 10,21:1 — AA/AAA | 1,48:1 — échec |
| Danger `#F87171` | 7,03:1 — AA/AAA | 6,16:1 — AA | 2,46:1 — échec |

## 3. Décisions d'usage

- Texte ivoire/gris sur graphite ou surface opaque : conforme aux seuils AA selon le calcul.
- Braise sur fond sombre : conforme pour le texte courant selon le calcul ; ne pas poser le
  texte ivoire sur un bouton Braise (`2,32:1`).
- Braise profonde sur surface : réserver aux éléments graphiques ou au grand texte ; ne
  pas l'utiliser comme texte courant.
- Couleurs sémantiques : sur fond sombre, conserver aussi icône ou libellé ; ne pas poser
  du texte ivoire sur leur aplat.
- Aucune conclusion AA n'est donnée pour le verre, les dégradés, transparences ou états
  d'animation avant mesure sur capture représentative.

## 4. Reproduction

Les ratios ont été calculés le 01/12/2026 avec la formule WCAG pour les codes couleurs
ci-dessus. Vérification indépendante recommandée avant statut **Validé**.
