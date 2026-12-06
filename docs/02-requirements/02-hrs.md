# HRS : spécification des exigences matérielles

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Ces exigences bornent la première cible logicielle de YAOR ; elles ne certifient pas un
modèle d'ordinateur donné. « Vérif. » désigne la méthode ; les résultats actuels sont dans
`06-testing/03-test-report.md`.

| ID | Exigence | Source | Version | Vérif. | Statut |
|---|---|---|---|---|---|
| HRS-HW-001 | La cible principale du projet DOIT être x86_64 pour les jalons v0.x. | REQ-NF-008 | v0.1 | I : cible de build ; TEST-BUILD-001 | Proposée |
| HRS-HW-002 | Le système DEVRAIT fonctionner avec un GPU pris en charge par la pile Linux/Mesa retenue. | ADR-024 | v0.3 | T : matrice GPU réelle ; TEST-HW-002 | Proposée ; couverture matérielle à établir |
| HRS-HW-003 | Clavier et souris DEVRAIENT être utilisables via la pile d'entrée Linux (`libinput`). | ADR-024 | v0.3 | T : TEST-GFX-003 puis campagne réelle | Proposée |
| HRS-HW-004 | L'image DOIT pouvoir être démarrée et testée dans QEMU. | Stratégie de test | v0.1 | T : TEST-BOOT-001 | Proposée |
| HRS-HW-005 | Le démarrage x86_64 DOIT être testable en BIOS et en UEFI. | ADR-011, ADR-023 | v0.1 | T : TEST-BOOT-001 | Proposée |
| HRS-HW-006 | Une session graphique DOIT rester utilisable en rendu logiciel, sans GPU accéléré. | ADR-024, REQ-SW-032 | v0.4 | T : TEST-COMPAT-002 | Proposée |
| HRS-HW-007 | La configuration QEMU de référence pour une session graphique DOIT disposer de 2 Go de RAM et 4 vCPU. | REQ-NF-001 | v0.7 | T : TEST-PERF-001 | Proposée |

## Plateformes hors cible

D'autres architectures (notamment ARM64), écrans tactiles, tablettes, GPU non pris en charge
par Mesa et machines à ressources inférieures à la configuration de référence ne sont pas
certifiés. Une extension de cible exige une matrice de compatibilité et des essais dédiés ;
elle n'est pas couverte par HRS-HW-001 à 007.

## Non couvert

YAOR ne conçoit pas de châssis, de carte électronique ni de firmware propriétaire. Les
exigences de consommation électrique, thermique, acoustique et durée de vie du matériel
sont hors périmètre du produit logiciel. La configuration de référence de 2 Go/4 vCPU est
une condition de test, pas une recommandation de configuration pour utilisateur final.
