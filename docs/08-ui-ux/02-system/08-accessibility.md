# Accessibilité de l'interface : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner (spécialiste accessibilité)
> **Vérifié le** — · **Périmètre** —

## 1. État de livraison

L'accessibilité complète n'est pas livrée en v0.7. AT-SPI et la sortie vocale en Mooré sont
ciblés pour v0.8 (REQ-SW-012/013, REQ-NF-004). Aucun test avec lecteur d'écran, locuteur
Mooré ou utilisateur ayant un besoin d'accessibilité n'est consigné.

Les fonctions immédiatement disponibles sont le réglage de mouvement `anim_ms = 0`, le
contraste des couleurs opaques documenté dans `07-brand/03-color/02-contrast-matrix.md`, et des
messages visuels pour les erreurs. Le contraste réel du verre n'a pas encore été mesuré
sur captures représentatives.

## 2. Principes

- **Indépendance des profils** : la couche d'accessibilité doit fonctionner sur Classique,
  macOS-like et Tiling ; la conformité n'est pas encore démontrée.
- **Clavier** : focus visible et commandes configurables ; un test clavier seul reste à
  conduire dans `08-ui-ux/01-research/05-usability-tests.md`.
- **Mouvement** : `anim_ms = 0` coupe les animations actuellement réglées par ce paramètre.
  Aucune détection automatique de la préférence système n'est livrée.
- **Contraste** : consulter la matrice pour les couples opaques. Texte ivoire sur accent
  Braise et contraste sur verre sont à éviter sans mesure du rendu effectif.
- **Information redondante** : une couleur ou un son ne porte jamais seul une information.
  Les cinq sons livrés restent non intégrés ; voir `08-ui-ux/06-sensory-signature.md`.
- **Langues** : interface actuelle principalement en français ; Mooré est une cible,
  aucune traduction complète n'est livrée.

## 3. Exigences et vérification

- REQ-SW-012 : architecture d'accessibilité indépendante des profils — cible v0.8.
- REQ-SW-013 : sortie vocale Mooré si les composants nécessaires sont disponibles — cible
  v0.8.
- REQ-NF-003 : contraste minimum — vérification mathématique des couleurs opaque faite,
  vérification du composite verre encore à faire.
- REQ-NF-004 : informations AT-SPI — non exécuté.

Cas : TEST-A11Y-001 à TEST-A11Y-003. Voir `06-testing/03-test-report.md`; un test non exécuté
n'est pas un PASS.
