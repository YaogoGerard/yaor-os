# Typographie : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 30/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Familles

| Rôle | Famille | Graisse | Fichier |
|---|---|---|---|
| Interface | Inter | Regular 400 | `components/yaor-ui/assets/` |
| Interface forte | Inter | SemiBold 600 | idem |
| Terminal | monospace | 400 | police du terminal |

Inter remplace Noto Sans (ADR-028) : plus nette en petit corps, chiffres tabulaires pour
l'horloge et les jauges. Les deux fichiers sont incorporés ; aucune dépendance réseau ni
police système n'est requise.

Licence : SIL Open Font License 1.1 — `components/yaor-ui/assets/Inter-LICENSE.txt`.
Le texte de licence accompagne la distribution.

## 2. Usage

- **Titres** : SemiBold, casse normale, pas de majuscules forcées.
- **Corps** : Regular ; éviter les lignes de plus de ~80 caractères.
- **Chiffres** : tabulaires pour toute valeur qui change (horloge, CPU, mémoire).
- **Terminal** : monospace, fond sombre, contraste vérifié.

## 3. Échelle

L'échelle typographique (tailles en points, interlignes) n'est pas encore figée : les
composants actuels dessinent avec une échelle propre. `À DÉFINIR` — responsable :
mainteneur ; échéance : avant v0.9. Tant qu'elle n'est pas définie, aucune taille n'est
inventée dans ce document ; les valeurs de référence restent celles du code et des
captures (`maquettes/ui-ux/screens/`).

## 4. Règles de lisibilité

1. Le texte ne descend jamais sous la taille lisible en petit corps ; une information
   critique n'est pas rendue en gris sur gris.
2. Le verre ne réduit pas le contraste : le texte porte sur une surface suffisamment
   opaque ou teintée (REQ-NF-003).
3. Une troncature est signalée (ellipse) et le texte complet reste accessible (infobulle
   ou vue d'ensemble).
4. L'interface est en français ; les identifiants techniques restent en anglais.

## 5. Vérification

Contraste : `TEST-A11Y-003`. Rendu : captures de `maquettes/ui-ux/screens/` et revue
`08-ui-ux/04-qa/01-audit-checklist.md`.
