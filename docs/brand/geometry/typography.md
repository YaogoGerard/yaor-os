# Typographie de marque : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Date** 30/11/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner

## 1. Police

**Inter** (SIL Open Font License 1.1), Regular 400 et SemiBold 600, avec chiffres
tabulaires. Elle remplace Noto Sans (ADR-028) : plus nette en petit corps, meilleure
lisibilité des chiffres.

Fichiers incorporés dans `components/yaor-ui/assets/` ; licence dans le même dossier.
Aucune police système n'est requise.

## 2. Usages

| Usage | Graisse | Remarque |
|---|---|---|
| Wordmark « YAOR OS » | SemiBold | Lettrage de l'emblème, pas une composition typographique libre |
| Titres d'interface | SemiBold | Casse normale |
| Corps et libellés | Regular | Interligne confortable |
| Chiffres (horloge, jauges) | Regular/SemiBold | Chiffres tabulaires |
| Terminal | monospace | Hors identité de marque |

## 3. Construction du wordmark

Le wordmark fait partie de l'emblème fourni. Il n'est pas recomposé avec une autre police,
ni étiré, ni espacé manuellement. Toute déclinaison vectorielle doit être validée par le
porteur du projet.

Le wordmark vectoriel est intégré à `logo-primary.svg` (tracés, sans dépendance de
police). Toute nouvelle déclinaison part de ce fichier.

## 4. Lisibilité

- Taille minimale à l'écran : celle du corps de l'interface ; l'emblème n'est pas un texte.
- Contraste : 4,5:1 pour le texte courant (REQ-NF-003).
- Pas de texte en outline, ombre portée ou dégradé dans l'interface.
- Une information critique n'est jamais rendue en gris sur gris.

## 5. Licences

Inter est distribuée sous OFL 1.1 ; le texte de licence accompagne l'image et le dépôt.
L'emblème et le nom YAOR OS sont la propriété du porteur du projet (voir
`brand/strategy/legal-clearance.md`).
