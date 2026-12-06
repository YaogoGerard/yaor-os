# PRD : YAOR OS

> **Version** 0.5 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner (référent technique, référent protection des données)
> **Vérifié le** — · **Périmètre** —

## 1. Vision

YAOR est un système d'exploitation fondé sur le noyau Linux qui assemble des composants
open source existants et privilégie les implémentations Rust lorsqu'elles sont
suffisamment adaptées et matures.

YAOR ne réimplémente pas inutilement les composants existants. Le projet développe
principalement les composants qui définissent son identité : environnement de bureau
configurable (Caméléon), compositor, système de plugins et accessibilité multilingue.
Les plugins et l'accessibilité multilingue restent des **cibles** : non livrés en v0.7
(`01-product/03-glossary.md`, `08-ui-ux/02-system/08-accessibility.md`).

## 2. Problème

Un utilisateur Linux qui veut un bureau réellement personnalisable doit aujourd'hui
assembler lui-même des composants hétérogènes, avec des configurations dispersées et des
incohérences visuelles. YAOR fournit une base Linux cohérente dans laquelle le bureau
change de comportement et d'apparence par configuration, tout en réutilisant
l'écosystème Linux existant.

## 3. Utilisateurs types

- **Utilisateur Linux** recherchant une expérience de bureau personnalisable.
- **Utilisateur avancé** souhaitant un environnement entièrement configurable par
  fichiers.
- **Développeur** intéressé par Rust et les systèmes Linux.
- **Utilisateur ayant des besoins d'accessibilité multilingue**, notamment pour le Mooré.

## 4. Parties prenantes

| Partie prenante | Intérêt |
|---|---|
| Porteur du projet | Vision, priorités, validation des livraisons |
| Mainteneur du dépôt | Architecture, build, qualité |
| Contributeurs | Composants, tests, documentation |
| Utilisateurs finaux | Bureau stable, personnalisable, accessible |
| Référent protection des données | Absence de traitement de données personnelles, conformité |

## 5. Périmètre

| ID | Fonction |
|---|---|
| F1 | Noyau Linux et chaîne de démarrage (BIOS et UEFI) |
| F2 | Userland et services système (init, réseau, stockage, sessions) |
| F3 | Pile graphique (Wayland, Mesa, entrée, audio) |
| F4 | Compositor YAOR (Smithay) |
| F5 | Bureau configurable : profils, thèmes, raccourcis, panneaux, dock |
| F6 | Matière « verre » et identité « Braise » |
| F7 | Outils superposés : notifications, centre de contrôle, lanceur, sélecteur |
| F8 | Installation sur disque, mises à jour A/B et retour arrière |
| F9 | Accessibilité et support du Mooré (objectif de projet) |

## 6. Hors périmètre

- Réécrire le noyau Linux.
- Réécrire systématiquement tous les composants Linux.
- Remplacer un composant mature uniquement parce qu'il n'est pas écrit en Rust.
- Développer un composant interne lorsqu'une solution existante répond déjà correctement
  au besoin, sans justification technique.
- Gestionnaire de paquets classique dans l'image (le build part des sources, ADR-001 et
  ADR-003).

## 7. Indicateurs de succès

À DÉFINIR — aucun indicateur chiffré n'est mesuré à ce jour. Responsable : porteur du
projet ; échéance : avant v0.8. Les cibles devront être mesurables (temps de démarrage,
mémoire de la session au repos, couverture des exigences par des tests) et ne seront pas
inventées.

## 8. Contraintes et hypothèses

- **Contrainte** : build reproductible depuis les sources, sans réseau au moment du build
  (ADR-001, ADR-016, ADR-018).
- **Contrainte** : image immuable, mises à jour par remplacement (ADR-003, ADR-015).
- **Contrainte** : rendu logiciel obligatoire en environnement sans GPU (QEMU), jamais de
  repli silencieux.
- **Hypothèse** : la cible initiale est x86_64 avec un GPU supporté par la pile Linux.
- **Hypothèse** : les utilisateurs disposent d'un accès réseau pour les mises à jour et
  les paquets applicatifs tiers, pas pour le build.

## 9. Risques

| Risque | Effet | Réponse |
|---|---|---|
| Composant externe abandonné | Build cassé, sécurité | Critères de maturité (ADR-002), vendoring (ADR-018) |
| Divergence entre profils | Maintenance multipliée | Un seul Desktop Core, profils = configurations |
| Absence de GPU sur la cible | Bureau inutilisable | Rendu CPU de référence et repli (ADR-024, [`préparation GL`](../06-testing/05-gl-preparation-v07.md)) |
| Dépendance à une version d'outil | Build non reproductible | Versions épinglées, vendor, ADR-019 |
| Fuite de données personnelles | Risque juridique | Aucune donnée collectée par défaut ; voir `04-security/01-security-privacy.md` |

## 10. Feuille de route

La feuille de route détaillée et les critères de sortie de chaque jalon sont dans
`01-product/05-roadmap.md` et `01-product/06-milestones.md`.

- v0.1–v0.5 : fondation, système, base graphique, compositor et Desktop Core.
- v0.6 : profils Caméléon et bascule à chaud ; implémentés, clôture formelle à revalider.
- v0.7 : prototype Braise/verre et shell ; fonctionnalités présentes mais validation
  d'intégration et expérience incomplètes.
- v0.8 : desktop complet et cohérent via composants open source compatibles, avec critères
  d'accessibilité vérifiables.
- v0.9 : polissage UX, budget mémoire mesuré, compatibilité et tests matériels ciblés.
- v1.0 : système intégré, revu, stabilisé et documenté.
