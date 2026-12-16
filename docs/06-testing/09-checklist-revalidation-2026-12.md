# Check-liste de revalidation ISO — incréments du 16/12/2026

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 16/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** reconstruction ISO + session QEMU des incréments du 16/12/2026

Document de travail : la revalidation QEMU est la seule validation en session.
Cette check-liste énumère les jetons et les revues attendus pour les
incréments commités après l'ISO du 11/12/2026 : revues runtime des clients
natifs (terminal, spotlight, explorateur), collage Ctrl+Maj+V, entrées
`.desktop` natives au catalogue freedesktop, renommage `yaor-explorateur` →
`yaor-explorer`. Les résultats mesurés viendront ensuite dans
`docs/06-testing/03-test-report.md`.

## 1. Procédure (porteur ; `sudo` interactif)

1. `sudo ./scripts/04_chroot_build.sh` — la copie rootfs se refera
   d'elle-même (invalidation automatique quand `config/rootfs` change).
2. `sudo ./scripts/05_initramfs.sh` — obligatoire après l'invalidation
   en cascade : elle lève le marqueur `ch8.initramfs`, sans quoi
   `06_make_iso.sh` refuse (« étape 05 incomplète », constaté le
   16/12/2026).
3. `sudo ./scripts/06_make_iso.sh`.
4. `qa/qemu-virgl.sh` puis, dans l'invité : `qa/qa-components.sh` et
   `qa/qa-desktop-visual.sh`.

## 2. Jetons attendus (sondes automatiques)

| Sonde | Jeton |
|---|---|
| yaor-terminal | « configure » + « shell : pid » (pty attaché) |
| yaor-terminal collage (manuel) | « collage : N octets » — en session : Ctrl+Maj+C puis Ctrl+Maj+V |
| yaor-explorer | « app_id=yaor-files » |
| yaor-spotlight | « configuré » ; instance unique « déjà lanc » |
| yaor-palette | « configuré » (l'instance unique n'est sondée que centre + spotlight) |
| catalogue freedesktop | `yaor-files.desktop`, `yaor-terminal.desktop`, `yaor-settings.desktop` présents ; binaires `yaor-explorer`, `yaor-terminal`, `yaor-settings` installés |
| profils à chaud | jetons de bascule `yaor-ctl profile set` (couverts par `qa-desktop-visual.sh` § 2) |

## 3. Revues en session (manuelles)

- **Spotlight** (Mod+Space) : « fichiers », « terminal », « réglages »
  trouvent les apps natives (catalogue freedesktop).
- **Palette** (Mod+k) : espaces et applications exécutables ; aucune
  commande simulée.
- **Terminal** : Ctrl+Maj+V colle un texte multi-lignes (chaque ligne
  exécutée comme Retour) ; Ctrl+Maj+C copie la sélection ; aucun ESC
  injecté.
- **Profil à chaud** : bascule classic/tiling/macos sans redémarrage
  (panel, dock, widget suivent).
- **Explorateur** : trois vues + arborescence ; opérations avec
  confirmation destructive ; jeton `app_id=yaor-files`.

## 4. Captures (revue visuelle humaine)

`screendump` côté hôte : spotlight (requête vide + filtrée), palette,
terminal, explorateur (liste), et une par profil pour la barre/dock.
Comparer aux maquettes 2026 (`maquettes/ui-ux/screens/` fait foi) ;
consigner les écarts et les résultats mesurés (jetons, captures,
SHA-256 de l'ISO) dans `docs/06-testing/03-test-report.md`.