# Moteur d'accessibilité : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## Statut

Aucun moteur, captation AT-SPI, traduction ni synthèse vocale Mooré n'est implémenté dans
les crates v0.7. Ce fichier décrit une cible de conception, pas une capacité livrée.
REQ-SW-012/013 et REQ-NF-004 sont reportées à v0.8 ; TEST-A11Y-001/002 restent non
exécutés faute d'interface testable (`06-testing/03-test-report.md`).

```text
Accessible element -> Information extraction -> Normalization -> Language processing -> Translation -> Mooré TTS -> Audio
```

Le moteur doit pouvoir recevoir les événements de pointeur et demander les informations accessibles correspondant à l'élément ciblé.

Si aucun contenu accessible n'est disponible, une stratégie alternative telle que l'OCR pourra être utilisée lorsqu'elle est implémentée.