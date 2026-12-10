# SRS : spécification des exigences logicielles

> **Version** 0.7 · **Statut** Brouillon · **Dernière mise à jour** 10/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —
> **Décisions liées** ADR-000 à ADR-032

Les mots-clés **DOIT**, **NE DOIT PAS**, **DEVRAIT**, **NE DEVRAIT PAS** et **PEUT** ont
le sens de la RFC 2119 / RFC 8174. Les exigences ont le statut **Proposée** jusqu'à leur
validation par une personne qui ne les a pas écrites.

Méthodes de vérification : **T** test, **D** démonstration, **I** inspection,
**A** analyse.

## 1. Exigences fonctionnelles

| ID | Exigence | Source | Version | Vérif. |
|---|---|---|---|---|
| REQ-SW-001 | Le système DOIT utiliser le noyau Linux comme noyau principal. | ADR-001 | v0.1 | T |
| REQ-SW-002 | Le système DEVRAIT réutiliser des composants open source existants lorsqu'ils répondent au besoin. | RG-001 | v0.1 | I |
| REQ-SW-003 | Lorsqu'une implémentation Rust suffisamment adaptée existe, YAOR DEVRAIT la privilégier. | RG-002 | v0.1 | I |
| REQ-SW-004 | Tout remplacement par un composant YAOR d'une solution existante DOIT être documenté et justifié. | RG-004 | v0.1 | I |
| REQ-SW-005 | YAOR DOIT fournir un compositor Wayland fonctionnel, assurant aussi la gestion des fenêtres. Le compositor DEVRAIT être développé en Rust lorsque la base disponible (Smithay) satisfait les critères de maturité (ADR-002). | ADR-005 | v0.4 | T, D |
| REQ-SW-006 | Le comportement du bureau DOIT pouvoir être modifié par des fichiers de configuration. | RG-006 | v0.5 | T |
| REQ-SW-007 | Le bureau DOIT supporter plusieurs profils d'interface. | ADR-005 | v0.6 | T |
| REQ-SW-008 | YAOR DOIT pouvoir fournir un profil classique, de type Windows-like. | PRD F5 | v0.6 | T, D |
| REQ-SW-009 | YAOR DOIT pouvoir fournir un profil macOS-like avec barre supérieure et dock. | PRD F5 | v0.6 | T, D |
| REQ-SW-010 | YAOR DOIT pouvoir fournir un profil de gestion des fenêtres en mosaïque (tiling). | PRD F5 | v0.6 | T, D |
| REQ-SW-011 | Le système DEVRAIT fournir une interface d'extension versionnée, avec rejet explicite d'une extension incompatible. | PRD § 1, objectif à long terme | v1.0 | I, T |
| REQ-SW-012 | YAOR DOIT fournir une architecture d'accessibilité indépendante des profils de bureau. | ADR-006 | v0.8 | T |
| REQ-SW-013 | Le système DEVRAIT permettre une sortie vocale en Mooré lorsque les composants nécessaires sont disponibles. | PRD F9 | v0.8 | D |
| REQ-SW-014 | Les composants externes DEVRAIENT pouvoir être remplacés sans modification majeure des autres couches. | RG-005 | v0.1 | I |
| REQ-SW-015 | Les paramètres de présentation et de comportement exposés par le Desktop Core DEVRAIENT être représentables de manière déclarative. | RG-006 | v0.5 | T |
| REQ-SW-016 | Le système de construction DEVRAIT être reproductible à partir de sources et de versions explicitement définies. | ADR-016 | v0.1 | T |
| REQ-SW-017 | L'image de démarrage DEVRAIT prendre en charge les environnements BIOS et UEFI lorsque techniquement possible. | ADR-011 | v0.1 | T |
| REQ-SW-018 | Chaque exigence obligatoire DOIT être associée à au moins un cas de test. | Guide RECIPE | v0.1 | I |
| REQ-SW-019 | Le système DOIT pouvoir fonctionner en mode live et en mode installé sur disque (ADR-003). | ADR-003 | v0.2 | T |
| REQ-SW-020 | Les mises à jour d'un système installé DOIVENT se faire par remplacement d'image (A/B ou réinstallation), et non par un gestionnaire de paquets classique. | RG-008, ADR-003 | v0.2 | T |
| REQ-SW-021 | Le système DOIT utiliser systemd comme init et gestionnaire de services ; une session DOIT s'appuyer sur `logind`. | ADR-004 | v0.2 | T |
| REQ-SW-022 | Chaque source DOIT être vérifiée par empreinte SHA-256 avant usage, et l'image ISO distribuée DOIT être signée. | RG-013, ADR-007 | v0.2 | T, I |
| REQ-SW-023 | Le système DOIT supporter plusieurs utilisateurs POSIX et des sessions gérées par `logind`. | ADR-014 | v0.2 | T |
| REQ-SW-024 | Le système DOIT fournir un réseau filaire opérationnel (DHCP et résolution de noms) et DOIT prendre en charge le Wi-Fi lorsque le matériel et le microprogramme sont disponibles, sans second démon réseau. | RG-010, ADR-013 | v0.2 | T |
| REQ-SW-025 | Le système DOIT assurer le montage automatique des volumes amovibles et prendre en charge ext4, btrfs, vfat, exFAT et NTFS en lecture/écriture. Le chiffrement LUKS est hors périmètre de v0.2. | ADR-015 | v0.2 | T |
| REQ-SW-026 | Le système DOIT s'installer sur disque suivant un schéma GPT (ESP, deux slots racine A/B, partition de données) et préserver les données de `/var` à travers les mises à jour et retours arrière. | RG-009, ADR-003, ADR-015 | v0.2 | T |
| REQ-SW-027 | Le bureau DOIT proposer une matière « verre » configurable (flou, opacité, teinte, rayon) appliquée au panel, au dock, au menu, aux barres de titre et aux outils superposés. | ADR-027 | v0.7 | T, D |
| REQ-SW-028 | Le bureau DOIT proposer l'identité « Braise » (palette, typographie Inter, icônes vectorielles) comme thème par défaut, et le préset `flat` DOIT rester disponible. | ADR-028 | v0.7 | T, D |
| REQ-SW-029 | Le système DOIT fournir des notifications locales (démon + CLI) même sans D-Bus : canal standard `org.freedesktop.Notifications` quand un bus est présent, repli YN1 sinon, avec historique persistant et mode « ne pas déranger ». | ADR-028, ADR-032 | v0.7 | T |
| REQ-SW-030 | Le bureau DOIT fournir un centre de contrôle, un lanceur de recherche d'applications et un sélecteur Alt+Tab / vue d'ensemble. (Révisée le 10/12/2026 : le calcul et la syntaxe `> commande` de l'ancien `yaor-launcher` sortent du périmètre — besoin non démontré et coût d'un lanceur à plugins incompatible avec la règle mémoire d'ADR-031 ; un tel lanceur reste sélectionnable par `[clients]`.) | ADR-028, ADR-031 | v0.7 | T, D |
| REQ-SW-031 | Les raccourcis du bureau (lanceur, centre, vue d'ensemble, Alt+Tab) DOIVENT être définis dans la configuration `[keys]` et exécutés par le compositor. | ADR-028 | v0.7 | T |
| REQ-SW-032 | Le rendu du bureau DOIT rester fonctionnel sans accélération GPU (rendu logiciel) et NE DOIT PAS échouer silencieusement lorsque le GPU est indisponible. | RG-012, ADR-024 | v0.4 | T |
| REQ-SW-033 | L'image système DOIT fournir PipeWire et WirePlumber comme pile audio, sans remplacer cette fonction par un service audio YAOR concurrent. | ADR-024, RG-001 | v0.3 | T, I |
| REQ-SW-034 | Le compositor DOIT exposer `ext-workspace-v1` comme vue interopérable de ses espaces YAOR. La visibilité et la capacité d'activation DOIVENT suivre le profil effectif ; une bascule de profil NE DOIT PAS redémarrer la session ni perdre l'espace courant. | ADR-030 | v0.8 | T, D |

## 2. Exigences de qualité

Les neuf caractéristiques d'ISO/IEC 25010:2023 sont passées en revue ; une
caractéristique sans exigence est exclue avec justification (§ 3).

| ID | Exigence | Caractéristique | Version | Vérif. |
|---|---|---|---|---|
| REQ-NF-001 | Le démarrage de l'ISO live jusqu'au bureau DOIT aboutir en moins de 60 s dans QEMU avec 2 Go de RAM et 4 vCPU. | Performances | v0.7 | T |
| REQ-NF-002 | Chaque composant résident de la session de bureau Classique (panel, notifications) DEVRAIT tenir dans 6 Mo de PSS au repos, conformément aux mesures de référence (révisée le 07/12/2026 : cible par composant, le cumul cesse d'être un critère). | Performances | v0.7 | T |
| REQ-NF-003 | Le thème par défaut DOIT produire un contraste texte/fond d'au moins 4,5:1 pour le texte courant et 3:1 pour les éléments graphiques nécessaires. | Interaction | v0.7 | T, I |
| REQ-NF-004 | Le bureau DOIT exposer ses informations accessibles via AT-SPI pour les lecteurs d'écran. | Interaction | v0.8 | T |
| REQ-NF-005 | Le système NE DOIT PAS collecter de données personnelles par défaut (télémétrie, compte en ligne, identifiant persistant). | Sécurité | v0.1 | I, T |
| REQ-NF-006 | Les données personnelles éventuellement présentes sur la machine DOIVENT rester locales et être supprimables par l'utilisateur. | Sécurité | v0.1 | I |
| REQ-NF-007 | Une panne d'un composant graphique NE DOIT PAS empêcher le démarrage de la console de secours (tty). | Fiabilité | v0.4 | T |
| REQ-NF-008 | Le système DOIT fonctionner sur x86_64 avec un GPU supporté par Mesa, et DOIT rester utilisable en rendu logiciel (llvmpipe) dans QEMU. | Compatibilité | v0.3 | T |
| REQ-NF-009 | Un changement de thème, de profil ou de raccourci DOIT être appliqué sans reconstruction ni redémarrage complet (SIGHUP ou relecture). | Flexibilité | v0.7 | T |
| REQ-NF-010 | Des tests automatisés DOIVENT couvrir les exigences obligatoires ; tout échec bloque la livraison. | Maintenabilité | v0.1 | I, D |
| REQ-NF-011 | Le build DOIT être reproductible hors ligne à partir du vendor et des versions épinglées. | Maintenabilité | v0.1 | T |
| REQ-NF-012 | Le rendu GPU, lorsqu'il est activé, DOIT rester à parité avec le rendu CPU de référence (écart de flou ≤ 5 niveaux sur 255). | Aptitude fonctionnelle | v0.8 | T |
| REQ-NF-013 | Le système DOIT pouvoir être testé dans QEMU (BIOS et UEFI) sans matériel dédié. | Compatibilité | v0.1 | T |

## 3. Caractéristique exclue : sûreté (absence de danger)

YAOR ne commande aucun équipement physique et aucune de ses défaillances connues ne met
en danger des personnes, des biens ou l'environnement. Cette exclusion est réexaminée si
le périmètre s'étend à des fonctions critiques (par exemple la gestion d'énergie d'un
équipement médical).

## 4. Traçabilité

La matrice détaillée (exigence → architecture → test) est tenue dans
`02-requirements/03-traceability.md`. Chaque exigence applicable possède au moins une
vérification.

## 5. Historique

- v0.6 (01/12/2026) : ajout de REQ-SW-034 pour le contrat interopérable des espaces et le profil à chaud.
- v0.5 (01/12/2026) : ajout de REQ-SW-033 pour la pile PipeWire/WirePlumber.
- v0.4 (01/12/2026) : REQ-SW-011 replanifiée à v1.0 ; correction des sources ADR des
  exigences v0.7 après contrôle du registre.
- v0.3 (29/11/2026) : ajout de REQ-SW-027 à REQ-SW-032 (v0.7) et des exigences de
  qualité REQ-NF-001 à REQ-NF-013 ; passage au format du guide de documentation.
- v0.2 (13/10/2026) : REQ-SW-019 à REQ-SW-026 (système, réseau, stockage, installation).
- v0.1 : REQ-SW-001 à REQ-SW-018.
