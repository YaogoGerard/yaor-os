# ADR-030 — Bureau complet par réutilisation, compositor YAOR conservé

**Statut :** Accepté
**Date :** 01/12/2026
**Décisionnaire(s) :** Porteur du projet
**Décisions liées :** ADR-002, ADR-005, ADR-017, ADR-024, ADR-026, ADR-028, ADR-029

> **Mise à jour (05/12/2026).** La clause de suivi « sans retirer l'existant avant
> parité fonctionnelle » a été dépassée par ADR-031 : `yaor-launcher` a été retiré au
> profit de `fuzzel` et `yaor-term` au profit de `foot`. La parité n'est pas complète
> pour le lanceur (ni calcul ni `> commande`, écart n° 9 de `99-review.md`) ; ce
> point reste un écart assumé, pas une parité démontrée.
>
> **Mise à jour (10/12/2026).** L'écart n° 9 est clos par révision de REQ-SW-030
> (ADR-031, amendement n° 11) : le lanceur couvre la recherche d'applications ; le
> calcul et `> commande` sont hors périmètre. La parité fonctionnelle visée est celle
> de l'exigence révisée, pas celle de l'ancien `yaor-launcher`.
>
> **Mise à jour (08/12/2026).** Les rôles `terminal` et `files` changent encore de
> fournisseur : `foot` cède la place à **Rio 0.5.20** et `yazi` à **Luciole 1.0.0**,
> client graphique Wayland lancé directement (ADR-031, amendement du 08/12/2026). La
> clause de parité reste le critère : les deux composants doivent être mesurés en QEMU
> avant d'être déclarés adoptés au sens de la règle des +5 %.
>
> **Mise à jour (20/12/2026).** `rio` et `luciole` sont **retirés** du dépôt, du build
> et de l'image (ADR-031, décision 12) : les rôles `terminal` et `files` sont tenus par
> les clients natifs YAOR `yaor-terminal` et `yaor-explorer` (ADR-034), sans surcharge
> tierce. La règle de réutilisation reste valable pour les clients survivants
> (`fuzzel`, `mako` en option, `ashell` sélectionnable par `[clients]`).

## Contexte

Le compositor YAOR et quelques clients maison existent, mais le bureau reste incomplet et
ne réalise pas encore la cohérence ou l'étendue attendues des maquettes. Le porteur du projet
veut un bureau complet, de qualité comparable aux environnements intégrés établis, tout en
conservant le compositor YAOR. La réutilisation de logiciels libres modernes est prioritaire ;
Rust est privilégié seulement lorsqu'une solution est suffisamment mature et activement
maintenue. La consommation mémoire doit rester faible et être mesurée, sans cible inventée.

## Options envisagées

- **Remplacer le compositor et adopter un environnement complet** (par exemple KDE Plasma
  ou COSMIC). Cela réduit la quantité de shell à maintenir, mais abandonne le compositor
  YAOR et change l'identité du produit.
- **Continuer à développer les applications YAOR** (panel, dock, lanceur, centre,
  notifications, sélecteur). Cela préserve le contrôle visuel, mais contredit la priorité de
  réutilisation et prolonge l'écart de fonctionnalités.
- **Garder le compositor YAOR et assembler des clients existants compatibles.** Cela conserve
  les fonctions propres à YAOR tout en réutilisant des applications maintenues pour les
  besoins génériques ; certaines intégrations ou petites adaptations resteront nécessaires.

## Décision

YAOR conserve `yaor-compositor` comme cœur du bureau. Les fonctions génériques doivent être
fournies par des composants open source existants lorsque leur licence, leur maintenance,
leur compatibilité avec les protocoles Wayland effectivement exposés et leur empreinte sont
acceptables. Une implémentation spécifique YAOR n'est retenue que lorsqu'aucune solution
existante adéquate n'est disponible et que l'écart est justifié par un ADR.

« Comparable à GNOME » décrit un objectif de complétude, d'intégration et de qualité perçue ;
ce n'est pas une décision d'utiliser GNOME Shell ou de reproduire son interface.

La préférence Rust ne prime pas sur la maturité, la maintenance active, la sécurité,
l'accessibilité ou l'adéquation fonctionnelle ; appliquer les critères d'ADR-002. REQ-NF-002
visait initialement 6 Mo PSS pour le cumul panel+notifications ; la baseline du 07/12/2026
(panel 3,7–3,9 Mo, notifications 2,4–3,2 Mo) a conduit à réviser l'exigence via le SRS en une
cible par composant résident. Cet ADR n'introduit aucun nouveau seuil mémoire.

## Conséquences

- **Positives :** moins de fonctions génériques à maintenir en code YAOR ; meilleure chance
  d'obtenir les comportements complets attendus ; conservation des politiques de fenêtrage,
  profils et protocoles propres au compositor YAOR.
- **Négatives / risques :** les clients externes peuvent apporter une pile de dépendances
  importante, des thèmes différents ou des besoins D-Bus ; le compositor n'implémente pas
  nécessairement toutes les extensions attendues par un client.
- **Suivi :** établir la matrice fonctions/maquettes/existant, sélectionner des candidats
  maintenus, vérifier licences et dépendances, réaliser une preuve de compatibilité Wayland,
  mesurer le RSS et le coût mémoire total, puis migrer un composant à la fois sans retirer
  l'existant avant parité fonctionnelle. Les candidats et les critères de choix seront
  consignés dans `03-architecture/04-component-selection.md` avant toute migration.
