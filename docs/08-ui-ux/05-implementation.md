# Implémentation de l'interface : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Ce document relie la conception d'interface au code. Il ne remplace ni
`08-ui-ux/02-system/01-design-system.md` ni `05-design/02-components.md`.

## 1. Chaîne de rendu

```text
desktop.toml ([theme])
  -> yaor-config (lecture, bornes, défauts)
  -> yaor-ui (Painter, icônes, verre, typographie)
  -> composants (panel, dock, notifications, centre, sélecteur, réglages,
     lanceur) ; lanceur = `yaor-spotlight` (natif, ADR-034 — `fuzzel` en
     surcharge, ADR-030)
  -> Wayland (wl_shm, layer-shell, wp_viewporter)
```

`CpuPainter` est l'étalon et le repli permanent. Un `GlPainter` pourra s'y brancher sans
réécrire les widgets ([`préparation GL`](../06-testing/05-gl-preparation-v07.md)). Aucun composant ne dessine en dehors du `Painter`.

## 2. Sources de vérité

| Élément | Source |
|---|---|
| Couleurs, rayon, ombre, verre, animation | `[theme]` de `desktop.toml` |
| Géométrie du dock | `[dock]` |
| Raccourcis | `[keys]` |
| Profil et layout | `[profile]`, `[layout]` |
| Icônes | `yaor-ui::icons` (31 icônes vectorielles) |
| Typographie | Inter incorporée (`yaor-ui/assets/`) |

Aucune de ces valeurs n'est dupliquée dans un composant.

## 3. Ajouter ou modifier un composant

1. Décrire le comportement dans `08-ui-ux/03-components/01-ui-library.md` et les états dans
   `08-ui-ux/03-components/03-states-microcopy.md`.
2. Vérifier que les primitives existantes suffisent ; sinon, modifier le design system
   d'abord (pas de couleur ou d'espacement local).
3. Implémenter le modèle et le rendu séparément du binaire Wayland.
4. Ajouter un cas de test dans `06-testing/02-test-cases.md` et l'exigence associée.
5. Capturer le résultat dans `maquettes/ui-ux/screens/` et passer
   `08-ui-ux/04-qa/01-audit-checklist.md`.

## 4. Règles d'intégration

- Un client lit la configuration à son démarrage et à chaque SIGHUP.
- Un outil superposé crée un bouchon 1×1 + une carte ; jamais un tampon plein écran.
- Une fonction indisponible est masquée ou signalée ; aucun repli silencieux.
- Le centre, le sélecteur et le lanceur (`yaor-spotlight`) refusent une seconde
  instance (`yaor_sys::single_instance`) ; les autres outils n'ont pas de garde locale.
- Le compositor lance les surfaces du profil (panel, dock) ; les clients ne se lancent pas
  entre eux.

## 5. Vérification

`cargo test --workspace --offline`, puis en invité : `qa/qa-glass.sh`,
`qa/qa-components.sh`, captures par profil. Les résultats vont dans
`06-testing/03-test-report.md`.
