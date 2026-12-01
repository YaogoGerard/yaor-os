# HRS : spécification des exigences matérielles

> **Version** 0.2 · **Statut** Brouillon · **Date** 29/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner

YAOR est un système généraliste : les exigences matérielles sont volontairement larges à
ce stade et seront précisées par plateforme. Chaque cible indique son unité et sa méthode
de vérification.

| ID | Exigence | Unité / cible | Vérif. |
|---|---|---|---|
| HRS-HW-001 | La première architecture cible DEVRAIT être x86_64. | — | I |
| HRS-HW-002 | Le système DEVRAIT fonctionner avec les GPU supportés par la pile graphique Linux sélectionnée (Mesa, ADR-024). | — | T |
| HRS-HW-003 | Le clavier et la souris DEVRAIENT être supportés via la pile d'entrée Linux sélectionnée (`libinput`). | — | T |
| HRS-HW-004 | La plateforme de développement DOIT pouvoir être testée dans une machine virtuelle telle que QEMU. | — | T |
| HRS-HW-005 | Le démarrage DOIT être possible en BIOS et en UEFI sur la cible x86_64. | — | T |
| HRS-HW-006 | Le rendu logiciel DOIT rester utilisable sans GPU dédié (llvmpipe). | — | T |
| HRS-HW-007 | La mémoire minimale de la cible de test DOIT être de 2 Go pour une session graphique. | 2 Go | T |
| HRS-HW-008 | D'autres architectures et plateformes pourront être ajoutées après stabilisation de la cible initiale. | — | — |

## Non couvert

Les exigences de consommation, de thermique, d'acoustique et de durée de vie relèvent du
matériel tiers et ne sont pas spécifiées par YAOR à ce stade.
