# ADR-028 — Identité « Braise » et composants de bureau v0.7

**Statut :** Proposé
**Date :** 25/11/2026
**Décisionnaire(s) :** Porteur du projet, équipe YAOR
**Décisions liées :** ADR-025, ADR-027
**Remplace :** la contrainte « conformité aux PNG du design » du brief v0.7

> **Mise à jour (05/12/2026).** Le lanceur `yaor-launcher` cité au point 5 a depuis été
> retiré au profit de `fuzzel` (ADR-030, ADR-031) ; le calcul et `> commande` ne sont donc
> plus fournis par le lanceur courant. Les autres composants et les points 1 à 4 restent
> la référence.

> **Remplacé (16/12/2026).** La décision 1 (palette « Braise » `#FF7A1A`) est remplacée
> par l'ADR-033 : le bureau d'usine suit les maquettes 2026 (ambre `#E8862E`, jetons
> structurels de surfaces et de texte, géométrie des profils). Les décisions 2 à 6
> (typographie Inter, icônes code, couture `Painter`, composants, raccourcis) restent
> la référence.

## Contexte

Les trois profils de base du brief v0.7 étaient jugés trop pauvres par le porteur du
projet. Les PNG ne sont plus la référence visuelle ; le préset `flat` garde la
**palette** v0.6, pas ses dispositions.

## Décisions
1. **Palette « Braise »** tirée du logo : graphite nuit `#0B0D12`, accent
   `#FF7A1A`, texte `#F4F1EC`, trois couleurs sémantiques (succès `#34D399`,
   alerte `#FBBF24`, danger `#F87171`). Verre par défaut. Variantes glacier,
   améthyste, émeraude. Le `default.toml` livré EST le préset (test de garde).
2. **Typographie Inter** (OFL) — Regular + SemiBold — à la place de Noto Sans :
   plus nette en petit, chiffres tabulaires. Les deux fichiers sont incorporés
   (comme avant : zéro dépendance externe).
3. **Icônes vectorielles dessinées en code** (`yaor-ui::icons`) : 31 icônes,
   couverture anti-aliasée par distance, nettes de 14 à 64 px, aux couleurs du
   thème ; tuiles d'application « squircle » à dégradé + reflet. Plus de
   lettres ni de triangles : le **vrai logo** sert d'emblème partout.
4. **Une couture de rendu** (`yaor-ui::paint::Painter`) : tous les nouveaux
   composants dessinent via ce trait. Le CPU (`CpuPainter`) est l'étalon et le
   repli ; un `GlPainter` pourra s'y brancher sans réécrire les widgets
   (voir [`préparation GL`](../06-testing/05-gl-preparation-v07.md)).
5. **Quatre composants, un modèle commun** : chacun = modèle + rendu purs
   (testés, rendus en image) + un binaire qui ne fait que relier Wayland.
   - `yaor-notify` : protocole maison YN1 sur socket Unix (pas de D-Bus : un
     seul fournisseur, zéro dépendance), démon + CLI, historique persistant.
   - `yaor-center` : réseau, volume, luminosité, batterie, silence, bascule
     verre, historique, alimentation ; clic sur le tray du panel.
   - `yaor-launcher` : applications (intégrées + .desktop), calculatrice,
     `> commande` ; Super+Espace.
   - `yaor-switcher` : Alt+Tab (validé au relâchement d'Alt) et vue d'ensemble.
6. **Raccourcis dans la configuration** (`[keys]`), exécutés par le compositor
   qui lance l'outil (`policy::Tool`) ; chaque outil se protège contre le
   double lancement (`yaor_sys::single_instance`).

## Limites assumées
- Pas de miniatures réelles de fenêtres (aucun protocole de capture) : tuile
  d'application + titre.
- Notifications : pas d'actions ni d'images ; les programmes qui parlent
  D-Bus (`notify-send` du système) ne sont pas servis — utiliser `yaor-notify`.
- Lanceur : pas de répétition de touche (pas de calloop côté client).
- Centre : le réseau est affiché, pas piloté ; volume absent sans `amixer`.
