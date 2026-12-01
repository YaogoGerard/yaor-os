# Implémentation de l'interface : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Date** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner

Ce document relie la conception d'interface au code. Il ne remplace ni
`ui-ux/system/design-system.md` ni `design/components.md`.

## 1. Chaîne de rendu

```text
desktop.toml ([theme])
  -> yaor-config (lecture, bornes, défauts)
  -> yaor-ui (Painter, icônes, verre, typographie)
  -> composants (panel, dock, notifications, centre, lanceur, sélecteur, réglages)
  -> Wayland (wl_shm, layer-shell, wp_viewporter)
```

`CpuPainter` est l'étalon et le repli permanent. Un `GlPainter` pourra s'y brancher sans
réécrire les widgets ([`préparation GL`](../testing/gl-preparation-v07.md)). Aucun composant ne dessine en dehors du `Painter`.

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

1. Décrire le comportement dans `ui-ux/components/ui-library.md` et les états dans
   `ui-ux/components/states-microcopy.md`.
2. Vérifier que les primitives existantes suffisent ; sinon, modifier le design system
   d'abord (pas de couleur ou d'espacement local).
3. Implémenter le modèle et le rendu séparément du binaire Wayland.
4. Ajouter un cas de test dans `testing/test-cases.md` et l'exigence associée.
5. Capturer le résultat dans `maquettes/ui-ux/screens/` et passer
   `ui-ux/qa/audit-checklist.md`.

## 4. Règles d'intégration

- Un client lit la configuration à son démarrage et à chaque SIGHUP.
- Un outil superposé crée un bouchon 1×1 + une carte ; jamais un tampon plein écran.
- Une fonction indisponible est masquée ou signalée ; aucun repli silencieux.
- Une seule instance par outil (`yaor_sys::single_instance`).
- Le compositor lance les surfaces du profil (panel, dock) ; les clients ne se lancent pas
  entre eux.

## 5. Vérification

`cargo test --workspace --offline`, puis en invité : `qa/qa-glass.sh`,
`qa/qa-components.sh`, captures par profil. Les résultats vont dans
`testing/test-report.md`.
