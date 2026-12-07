# Passation v0.7 « Braise » : YAOR OS

> **Version** 0.1 · **Statut** En relecture · **Dernière mise à jour** 06/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

> **Note de lecture (05/12/2026).** Ce document est un **instantané du 30/11/2026**. Depuis,
> `yaor-launcher` et `yaor-term` ont été retirés au profit de `fuzzel` et `foot`
> (ADR-030/031) : les instructions d'installation de « `yaor-launcher` » ne sont plus
> applicables. Le décompte « 221 tests » et « 20 crates » est celui de cette date ; le
> workspace courant compte 19 membres.

## 1. Ce qui est livré
**Identité** — palette Braise, typographie Inter, 31 icônes vectorielles, tuiles
d'application, vrai logo partout (ADR-028). **Matière** — verre configurable
(ADR-027), 5 thèmes. **Bureau refait** — menu, taskbar, dock, barres haute
macOS-like/tiling, barres de titre en verre, animation d'ouverture.
**Nouveaux composants** — notifications, centre de contrôle, lanceur de
recherche, Alt+Tab / vue d'ensemble, app Réglages. **Préparation GL** —
`yaor-gpu` + banc de parité ([`gl-preparation-v07.md`](05-gl-preparation-v07.md)). Aperçus : `previews/`.

## 2. Statut de vérification (mesuré, pas supposé)
| Contrôle | Résultat |
|---|---|
| `cargo check --workspace --all-targets` | **0 erreur, 0 avertissement** |
| `cargo test --workspace` | **221 tests, 0 échec** |
| Banc de parité GPU↔CPU (llvmpipe) | **PASS** (flou ≤ 5 niveaux, verre ≤ 1) |
| Scan U+FFFD / CRLF / cyrillique | propre |
| `Cargo.lock` édité à la main vs manifestes (20 crates) | **0 écart** |

**Conditions de cette vérification** : Smithay **0.7.0 de crates.io** (pas votre
arbre vendu `/build/work/smithay-0.7.0`), rustc **1.97** (pas la 1.99 du
workspace), dépendances résolues à neuf. Le code ne touche qu'à des API
stables, mais **refaites `cargo check --workspace --offline` sur votre
toolchain** : c'est le vrai contrôle. Le `rust-version = "1.99"` est conservé.

**NON vérifié — aucune session, aucune ISO, aucun QEMU** : le comportement
d'exécution des six binaires Wayland (`yaor-notifyd`, `yaor-center`,
`yaor-launcher`, `yaor-switcher`, `yaor-settings`, panel/dock modifiés) et des
raccourcis du compositor. Points à surveiller en premier :
1. **Position du menu** : le glass du volet est aligné en supposant que le
   calque se place AU-DESSUS de la taskbar (marge `MENU_GAP` depuis son bord
   haut). Si le compositor l'ancre au bord d'écran, le flou sera décalé de
   36 px (subtil) — constante `paint_menu`.
2. **Alt+Tab** : la validation au relâchement d'Alt suppose que le sélecteur
   reçoit un premier état de modificateurs à l'obtention du clavier exclusif.
3. **Volume** : `amixer` absent de l'ISO ⇒ le contrôle de volume est masqué
   (comportement voulu, mais à confirmer) ; **luminosité** : écriture dans
   `/sys/class/backlight` (root dans la session live) ; **alimentation** :
   `systemctl suspend|reboot|poweroff`.
4. **Relais SIGHUP** vers `yaor-notifyd` (ajouté à `launcher.rs`) ; le démon se
   restyle comme panel et dock.
5. **Instance unique** (`yaor-sys::single_instance`) : fichier `NOM.pid` dans
   `$XDG_RUNTIME_DIR/yaor`.

## 3. Intégration (à faire chez vous)
1. Copier `components/` sur le dépôt ; `cargo check --workspace --offline`.
2. **Installer dans `/usr/bin`** (phase `ch7.yaor-components`, à côté de
   `yazi`/`foot` depuis les remplacements ADR-030/031) : `yaor-settings
   yaor-notifyd yaor-notify yaor-center yaor-switcher`. (`yaor-gpu` est une bibliothèque
   non branchée : rien à installer.) Puis `stamp-reset.sh ch7.yaor-components
   ch8.initramfs ch9.iso`.
3. Paquet son : `alsa-utils` (`amixer`) si vous voulez le volume dans le centre.
4. Licence : Inter (OFL) — `yaor-ui/assets/Inter-LICENSE.txt` ; les fichiers
   Noto Sans ont été retirés : mettre à jour vos NOTICE si besoin.
5. QA dans l'invité : `qa/qa-glass.sh`, `qa/qa-components.sh` ; hôte :
   `qa/gpu-parity.sh`. Captures par profil avec `probe-visuals.py`.

## 4. Changements de comportement (impact sur votre QA existante)
- **Les sondes pixel historiques ne sont plus valides** : palette, police
  (Inter + **correctif du rastériseur**), tuiles, taskbar (30→36 px), menu
  (grille décalée de 10 px), dock (plus de lettres), tray. À ré-étalonner.
  Pour des mesures stables : `anim_ms = 0` dans le desktop.toml de QA.
- **Plus de « 82 % » inventé** : sans batterie (VM), le tray omet la batterie.
  Toute sonde attendant « FR · 82 % » échouera.
- Date : le double point « nov.. » est corrigé.
- Défaut = **verre Braise** : un `[theme]` v0.6 partiel prend le verre.
- `yaor-ctl theme` et Réglages écrivent le même fichier que `profile set`
  (premier candidat existant) — jamais un fichier utilisateur partiel qui
  masquerait `/etc/yaor/desktop.toml`.

## 5. Nouveautés de configuration
`[theme]` étendu (voir `default.toml`) ; `[keys]` : `launcher` (Mod+Space),
`center` (Mod+n), `overview` (Mod+o), `alt_tab` (Alt+Tab), `alt_tab_prev`
(Alt+Shift+Tab). CLI : `yaor-ctl theme list|get|set|tune`,
`yaor-notify [-a app] [-u basse|normale|critique] [-t ms] titre [corps]`.

## 6. Non fait
Applications de base (éditeur, moniteur, calculatrice, visionneuse : repoussées
à la demande du porteur), inclinaison au drag, animation de fermeture, loupe /
rebond / badge du dock, émulateur VT, transitions d'espaces, intégration GL
dans le compositor (préparée, non branchée), miniatures de fenêtres,
répétition de touche dans le lanceur, actions dans les notifications.

## 7. Correctifs hors périmètre découverts en route
Rastériseur TrueType (contre-formes O/o/0/B/8/@ rayées, bas des lettres
coupé) ; date « nov.. » ; `CLAMP_TO_EDGE` et `damage` relatif côté GL (banc de
parité). Tous couverts par des tests de non-régression.

## 8. Commits suggérés (un par étape, push à chaque étape)
`fix(ui): rastériseur TrueType` · `feat(ui): police Inter` · `feat(config):
theme verre, presets Braise, edition toml` · `feat(ui): matiere verre,
icones, Painter` · `feat(panel): logo, tuiles, tray, menu` · `feat(dock):
tuiles et logo` · `feat(compositor): verre, animation, raccourcis outils` ·
`feat(ctl): theme` · `feat(settings): app Reglages` · `feat(notify): demon et
CLI` · `feat(center): centre de controle` · `feat(launcher): recherche` ·
`feat(switcher): alt-tab et vue d'ensemble` · `feat(gpu): banc de parite`.
Trailers `Jalon: v0.7`, `Feature: braise`, `Refs: ADR-027, ADR-028`.