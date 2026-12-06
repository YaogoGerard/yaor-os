# Conventions de plateforme ciblées : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Cible

YAOR est un bureau Linux/Wayland pour clavier et souris. Le chemin de référence est le
compositor Smithay et les protocoles Wayland retenus par ADR-005 ; XWayland est le chemin
de compatibilité pour les applications X11. Il ne s'agit pas d'une interface tactile ni
d'un produit embarqué.

## 2. Conventions appliquées

| Sujet | Convention du projet | Référence interne |
|---|---|---|
| Fenêtres et couches | Protocoles Wayland ; layer-shell pour panneaux/outils | ADR-005, `05-design/03-api.md` |
| Entrées | Clavier/souris via libinput ; raccourcis gérés par le compositor | ADR-005, `05-design/06-desktop-core.md` |
| Configuration utilisateur | TOML dans l'arborescence YAOR/XDG ; une source effective par paramètre | `05-design/04-config-schema.md` |
| Lancement d'applications | Entrées `.desktop` pour le lanceur ; aucune promesse d'API de plugin stable en v0.7 | `05-design/02-components.md`, `05-design/10-plugin-system.md` |
| Audio | PipeWire/WirePlumber existants ; les sons YAOR ne sont pas encore intégrés | ADR-024, `10-sound-design/07-production/04-native-integration.md` |
| Langue | Chaînes actuelles en français ; Mooré est un objectif futur, pas une traduction livrée | PRD F9, REQ-SW-013 |

## 3. Compatibilité

Une convention de bureau n'est pas une garantie de conformité à toutes les spécifications
Wayland, XDG ou freedesktop.org. Les protocoles effectivement implémentés, les versions et
les limitations sont documentés dans `05-design/03-api.md` et `06-testing/03-test-report.md`.

## 4. Vérifications requises

Avant d'annoncer une compatibilité : tester les applications Wayland et X11 retenues,
plusieurs tailles d'écran, navigation clavier et changements de langue. Matrice réelle
`À DÉFINIR` — responsable : mainteneur ; échéance : avant v1.0.
