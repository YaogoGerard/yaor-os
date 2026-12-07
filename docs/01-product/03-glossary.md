# Glossaire : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

| Terme | Définition dans ce projet |
|---|---|
| YAOR | Nom du système d'exploitation du projet. |
| Userland | Ensemble des composants exécutés hors du noyau. |
| Compositor | Composant chargé de composer les surfaces graphiques ; dans YAOR, il est aussi gestionnaire de fenêtres (pas de WM distinct, ADR-005). |
| Desktop Core | Moteur central du bureau YAOR : politique de fenêtrage, profils, configuration. |
| Profil (profile) | Ensemble de paramètres définissant une expérience de bureau (classique, macOS-like, tiling). |
| Plugin | Extension logicielle proposée, non implémentée en v0.7 ; voir `05-design/10-plugin-system.md`. |
| Existing Component | Projet externe réutilisé par YAOR. |
| YAOR Component | Composant développé spécifiquement pour YAOR. |
| Caméléon | Architecture permettant de modifier l'expérience du bureau par configuration. |
| Accessibility Engine | Couche d'accessibilité de YAOR. |
| Mooré TTS | Synthèse vocale destinée au Mooré. |
| HLD | High-Level Design. |
| LLD | Low-Level Design. |
| C4 | Modèle de description d'architecture par niveaux de zoom. |
| Verre (glass) | Matière du bureau v0.7 : fond d'écran flouté une fois, teinté, découpé à la position de chaque surface (ADR-027). |
| Braise | Identité visuelle v0.7 : palette graphite/accent orange, typographie Inter, icônes vectorielles (ADR-028). |
| Préset (preset) | Jeu de valeurs `[theme]` nommé (`glass-braise`, `glass-glacier`, `glass-amethyste`, `glass-emeraude`, `flat`). |
| Bouchon (stopper) | Surface plein écran transparente dont le tampon fait 1×1 pixel, étirée par `wp_viewporter` (ADR-029). |
| Carte (card) | Surface de la taille réelle d'un outil superposé (lanceur, centre, sélecteur), plus son ombre. |
| Outil superposé | Composant affiché au-dessus du bureau : notifications, centre de contrôle, lanceur, sélecteur Alt+Tab. |
| YN1 | Protocole maison de notifications sur socket Unix (`$XDG_RUNTIME_DIR/yaor/notify.sock`), sans D-Bus. Alias de compatibilité depuis que `yaor-notifyd` sert `org.freedesktop.Notifications`. |
| Slot (A/B) | Partition racine active ou inactive ; la mise à jour écrit le slot inactif, le retour arrière rebascule (ADR-015). |
| Image immuable | Système installé dont la racine est remplacée en bloc à chaque mise à jour, `/var` étant préservé. |
| Rendu logiciel | Chemin de rendu CPU (Pixman / llvmpipe), référence et repli permanent (ADR-024). |
| VirGL | Accélération graphique virtuelle de QEMU utilisée pour tester le chemin GPU sans matériel dédié. |
| Parité CPU↔GPU | Banc vérifiant que le rendu GPU reste proche du rendu CPU de référence (`yaor-gpu`). |
| QR (exigence) | Voir `02-requirements/01-srs.md` : exigence vérifiable avec identifiant, source et méthode de vérification. |
| `À DÉFINIR` | Information manquante : elle porte un responsable et une échéance ; aucune valeur n'est inventée. |
