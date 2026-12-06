# Système de plugins : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## Statut

Aucun chargeur, protocole ni API de plugin n'est implémenté dans les crates v0.7. Ce
fichier décrit un besoin futur, pas une capacité livrée. REQ-SW-011 est reportée à v1.0 ;
TEST-PLUGIN-001 reste non exécuté jusqu'à l'existence d'une interface testable.

## Objectif proposé

Étendre le Desktop Core sans modifier son cœur. Les extensions candidates sont les
panneaux, le dock, les widgets, les thèmes et les outils d'accessibilité ; cette liste
n'est pas une décision de périmètre.

## Contraintes proposées

- L'API doit être versionnée ; une extension incompatible doit être refusée sans faire
  tomber le compositor.
- Les permissions et le modèle d'isolation sont à définir avant toute exécution de code
  tiers.
- La sélection entre ABI native, processus séparé ou format déclaratif reste ouverte.

`À DÉFINIR` — responsable : mainteneur ; échéance : avant le jalon de conception plugins
v1.0. Une décision structurante devra être consignée dans un nouvel ADR.