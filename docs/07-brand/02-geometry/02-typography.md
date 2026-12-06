# Typographie de marque : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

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

Le wordmark du verrouillage actuel est dessiné en tracés dans `logo-primary.svg` ; il ne
provient pas d'une police incorporée. Ne pas le recomposer avec une autre police, l'étirer
ou modifier son espacement. Toute nouvelle déclinaison part de ce maître et doit être
validée par le porteur du projet.

## 4. Lisibilité

- Taille minimale à l'écran : celle du corps de l'interface ; l'emblème n'est pas un texte.
- Contraste : 4,5:1 pour le texte courant (REQ-NF-003).
- Pas de texte en outline, ombre portée ou dégradé dans l'interface.
- Une information critique n'est jamais rendue en gris sur gris.

## 5. Licences

Inter est distribuée sous OFL 1.1 ; le texte de licence accompagne les fichiers de police.
La titularité et les conditions de redistribution du nom, de l'emblème original et du
wordmark vectoriel restent à confirmer (voir `07-brand/01-strategy/04-legal-clearance.md`).
