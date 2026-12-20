# Feuille de route : YAOR OS

> **Version** 0.6 · **Statut** Brouillon · **Dernière mise à jour** 10/12/2026
> **Responsable** porteur du projet · **Relecteurs** référent technique et référent UX à désigner
> **Vérifié le** — · **Périmètre** —
> **Décision d'architecture** ADR-030

## 1. Direction

YAOR conserve son compositor. Le desktop doit devenir complet et cohérent en réutilisant
prioritairement des composants open source maintenus, plutôt qu'en multipliant les
applications maison. « Wow » désigne ici une expérience visuellement cohérente, fluide,
complète et fiable — pas une quantité d'effets graphiques. La conception finale doit être
validée dans une session réelle par le porteur du projet.

Rust est privilégié quand une solution Rust satisfait les critères de maturité et de
maintenance d'ADR-002 ; ce n'est pas une condition absolue. La mémoire reste une exigence :
mesurer d'abord, fixer un budget ensuite, sans inventer de cible.

## 2. État de départ constaté

- **v0.1–v0.5** : fondation, système, base graphique, compositor et Desktop Core documentés
  comme atteints dans `milestones.md`.
- **v0.6** : profils et bascule à chaud vérifiés sur l'image du 10/12/2026 (trois profils,
  retour au profil d'usine, § 4d du rapport).
- **v0.7** : identité Braise/verre et clients YAOR ; gate franchie en QEMU le 10/12/2026
  (rapport § 4d), mais le bureau reste un shell expérimental, pas une preuve de release :
  les limites et écarts acceptés sont consignés, la complétude fonctionnelle vise v0.8.
- **Direction acceptée** : conserver `yaor-compositor`, inventorier les lacunes du desktop,
  évaluer des applications existantes compatibles, migrer une fonction à la fois.

La version d'image `0.2.0` n'est pas le jalon de produit ; suivre les jalons v0.x ci-dessous.

## 3. Phases et jalons

| Phase | Jalons | Résultat attendu |
|---|---|---|
| 0 — Fondation | v0.1 | Build depuis les sources, noyau et boot minimal |
| 1 — Système | v0.2 | Userland, réseau, stockage, installation et mises à jour |
| 2 — Graphique | v0.3–v0.4 | Pile graphique, sessions et compositor YAOR |
| 3 — Desktop Core | v0.5 | Fenêtrage, configuration déclarative, multi-écrans |
| 4 — Caméléon | v0.6 | Profils classiques, macOS-like et tiling ; bascule à chaud |
| 5 — Desktop intégré | v0.7–v0.8 | Identité/prototype v0.7, puis fonctions complètes avec OSS-first en v0.8 |
| 6 — Accessibilité | v0.8–v0.9 | AT-SPI, navigation clavier, Mooré lorsque les composants sont disponibles |
| 7 — Qualité et release | v0.9–v1.0 | Performance mesurée, compatibilité, restauration, documentation et release |

Les critères détaillés et l'état des preuves sont dans `01-product/06-milestones.md`.

## 4. Prochaines étapes de développement

### Étape A — Fermer les critères de départ

1. Revalider sous QEMU l'ISO construite depuis le commit courant et confirmer les trois
   profils ; fermer ou consigner chaque écart dans `06-testing/03-test-report.md`.
2. Établir la matrice **maquettes → fonctions attendues → fonctions actuelles → preuves**.
   Les maquettes sont des références à valider, pas une preuve de comportement.
3. Faire un relevé de référence (RSS/PSS par processus, total au repos, démarrage) dans une
   configuration QEMU identifiée. REQ-NF-002 a été mesurée le 07/12/2026 (rapport de test,
   § 4b) et révisée par le SRS : cible ≤ 6 Mo PSS par composant résident (panel, notifications).

### Étape B — Choisir les briques open source

1. Pour chaque besoin générique, évaluer un projet existant selon adéquation, protocole
   Wayland, maintenance active, licence, dépendances, footprint, configuration et tests.
2. Vérifier les points spécifiques à YAOR : `wlr-layer-shell`, gestion des toplevels,
   espaces (`ext-workspace-v1` public, alias privé `yaor_workspace_v1` pour `yaor-ctl`),
   lancement des applications, D-Bus utilisateur,
   audio et thème.
3. Construire chaque candidat depuis ses sources épinglées ; aucune dépendance réseau au
   build final. La shortlist et les preuves vont dans `03-architecture/04-component-selection.md`.
4. Ne retirer aucun client YAOR avant un pilote concluant et une parité des fonctions
   nécessaires. *(Note du 06/12/2026 : ADR-031 a depuis acté le remplacement de
   `yaor-launcher` par `fuzzel`, de `yaor-term` par `foot` et de `yaor-files` par
   `yazi`. **Amendement du 08/12/2026 :** `foot` et `yazi` ont eux-mêmes cédé leurs
   rôles par défaut à `rio` (terminal) et `luciole` (gestionnaire de fichiers
   graphique), cf. ADR-031. REQ-SW-030 a été révisée le 10/12/2026 : le calcul et
   `> commande` sortent du périmètre du lanceur, l'écart n° 9 est clos.
   **Amendement du 20/12/2026 :** `rio` et `luciole` sont retirés du dépôt, du
   build et de l'image ; les rôles `terminal` et `files` sont tenus par les
   clients natifs `yaor-terminal` et `yaor-explorer` (ADR-031 décision 12,
   ADR-034).)*

### Étape C — Construire l'expérience complète

Après décision des composants : intégrer panneau/taskbar, lanceur, notifications, contrôles,
réglages et applications de base sans double fournisseur. Harmoniser le thème Braise où les
API le permettent ; garder les fonctions YAOR spécifiques derrière les protocoles/configs
existant plutôt que forker un projet sans nécessité.

### Étape D — Polir et valider

- Tester parcours de démarrage, lancement/recherche d'apps, fenêtres, espaces, profils,
  notifications, réseau/audio/power et récupération d'erreurs.
- Vérifier les états clavier, focus, contraste, mouvement réduit, accessibilité et
  périphériques absents.
- Capturer chaque profil et comparer aux références ; faire une revue visuelle humaine.
- Mesurer mémoire et temps de démarrage avant/après, sur le même environnement ; aucun gain
  n'est annoncé sans protocole.
- Le porteur du projet accepte le rendu final avant déclaration « wow » ou release.

## 5. Hors périmètre de la prochaine étape

- Remplacer le compositor YAOR (décision ADR-030 : conservé).
- Réimplémenter immédiatement des composants génériques faute d'étude comparative.
- Fixer un budget mémoire arbitraire avant d'avoir une baseline reproductible.
- Déclarer une conformité juridique, d'accessibilité ou de compatibilité matérielle sans
  revue ou essais correspondants.

## 6. Dépendances et risques

| Risque | Mesure |
|---|---|
| Client générique incompatible avec les extensions exposées par Smithay/YAOR | Vérifier les protocoles au niveau source et réaliser un pilote avant adoption |
| Stack graphique externe augmente RAM/temps de démarrage | Mesurer PSS/RSS et cold-start ; comparer au budget établi après baseline |
| Thèmes/animations ne s'accordent pas à Braise | Évaluer les API de thème et faire une revue visuelle, ne pas maintenir un fork caché |
| Dépendance Rust « moderne » mais immature/inactive | Appliquer les critères ADR-002 ; sélectionner une solution mature même si non Rust |
| Migration rompt les raccourcis/configs existants | Garder adaptateur de compatibilité ou marquer explicitement une rupture |
