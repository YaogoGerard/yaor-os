# Rapport de test : YAOR OS v0.7

> **Version** 0.8 · **Statut** En relecture · **Dernière mise à jour** 06/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Ce rapport consigne les résultats **mesurés** de la version 0.7 (« Verre » + identité
« Braise »). Il ne remplace pas les cas de test (`06-testing/02-test-cases.md`) ni les preuves
détaillées (`06-testing/04-evidence-graphics.md`, `06-testing/06-handover-v07-verre.md`,
`06-testing/07-handover-v07-glowup.md`).

**Verdict** : vérifications Rust (`cargo check`, `cargo test`) **PASS** le 05/12/2026 sur le
code de `bca618d`. Le commit `1e6b2c4` et les changements non commités de la présente revue
ne modifient que la documentation par rapport à ce code testé. Le build de livraison et la
validation graphique de l'image courante ne sont pas rejoués dans cette révision. Le rapport
reste en relecture jusqu'à la confirmation visuelle de la session QEMU.

## 1. Objet et périmètre

| Élément | Valeur |
|---|---|
| Jalon produit | 0.7 |
| Image | `yaor-desktop-x86_64-0.2.0.iso` (version d'image 0.2.0, ADR-022) |
| Commit du code testé | `bca618d` (ancêtre de `HEAD` `1e6b2c4` ; les commits et changements ultérieurs de cette revue sont documentaires) |
| Environnement hôte | Linux x86_64, Rust épinglé, build hors ligne |
| Environnement invité | QEMU, 2 Go, 4 vCPU, `virtio-vga-gl` |
| Auteur du rapport | mainteneur du dépôt |

## 2. Résultats de build et de tests unitaires

| Contrôle | Commande | Résultat |
|---|---|---|
| Analyse statique | `PKG_CONFIG_PATH=../build/rootfs/usr/lib/pkgconfig PKG_CONFIG_SYSROOT_DIR=../build/rootfs cargo check --workspace --all-targets --offline` | **PASS** le 05/12/2026 — 0 erreur ; 7 avertissements dans Smithay vendored, aucun avertissement dans les crates YAOR |
| Tests unitaires et composants | `PKG_CONFIG_PATH=../build/rootfs/usr/lib/pkgconfig PKG_CONFIG_SYSROOT_DIR=../build/rootfs cargo test --workspace --offline` | **PASS** le 05/12/2026 — 206 tests répartis sur 32 suites, 0 échec (dont 3 pour le contrat `ext-workspace-v1`) ; 7 avertissements dans Smithay vendored |
| Build de livraison | `cargo build --release --workspace --offline` | **PASS historique** le 01/12/2026 — 1 min 56 s, 0 erreur ; non relancé pour cette revue |
| Fermeture des dépendances | `readelf -d` contre le rootfs cible | **PASS historique** sur l'ensemble testé ; non relancé pour cette revue |
| Résolution hors ligne | `cargo check` et `cargo test` avec `--offline` ; métadonnées workspace | **PASS** — 19 packages du workspace résolus avec le lockfile |
| Encodage | scan U+FFFD / CRLF / cyrillique | **PASS historique** — non relancé pendant cette revue |

**Condition de build** : les bibliothèques de référence sont celles du rootfs cible, pas
celles de l'hôte :

```sh
cd components
PKG_CONFIG_PATH=../build/rootfs/usr/lib/pkgconfig \
PKG_CONFIG_SYSROOT_DIR=../build/rootfs \
cargo build --release --workspace --offline
```

La revue du 05/12/2026 a utilisé le rootfs construit localement dans `build/rootfs`, qui
tient lieu de rootfs cible de référence pour cette vérification.

Sans `PKG_CONFIG_SYSROOT_DIR`, le linker prend les bibliothèques de l'hôte et produit un
binaire non exécutable dans l'image (voir § 6, écart E-01).

## 3. Résultats par domaine

| Domaine | Cas | Résultat | Preuve |
|---|---|---|---|
| Boot BIOS/UEFI | TEST-BOOT-001 | PASS (versions antérieures) | `01-product/06-milestones.md` (critères v0.1) ; journaux QEMU hors dépôt |
| Pile graphique | TEST-GFX-002 | PASS | `evidence-graphics.md` |
| Audio PipeWire/WirePlumber | TEST-AUD-001 | PASS historique (QEMU HDA ; pas revalidé après les derniers commits) | `evidence-graphics.md` |
| Compositor | TEST-GFX-003/004 | PASS | `evidence-graphics.md` |
| Espaces interopérables (`ext-workspace-v1`) | TEST-WS-002 | **PARTIEL** — implémentation compilée, 3 tests unitaires PASS ; client indépendant sous QEMU non exécuté | `05-design/07-compositor.md` § v0.8 |
| Verrouillage, inactivité, presse-papiers (`ext-session-lock-v1`, `ext-idle-notify-v1`, `ext-data-control-v1`) | — | **PARTIEL** — globals implémentés dans le compositor, `cargo check` PASS ; aucun client de verrou/veille, aucune validation QEMU | `11-adr/ADR-031`, `11-adr/ADR-032` |
| Desktop Core, tiling, multi-écrans | TEST-DESK-001 | PASS | `evidence-graphics.md` |
| Profils classique / macOS / tiling | TEST-UI-001/002/003/004 | PASS (TEST-UI-001/003 dans `evidence-graphics.md` ; TEST-UI-002/004 historique, harnais hors dépôt) | `evidence-graphics.md`, `01-product/06-milestones.md` |
| Matière verre et Braise | TEST-UI-005 | PASS (26 contrôles `qa-glass` ; tiling non capturé) | `handover-v07-verre.md` |
| Notifications, centre, lanceur, sélecteur | TEST-UI-006/007 | **NON EXÉCUTÉ** — `qa/qa-components.sh` non exécuté ; seuls `yaor-settings` et `yaor-dock` sont consignés connectés et rendus | `handover-v07-verre.md` (settings/dock) |
| Parité CPU↔GPU | TEST-GFX-005 | PASS (llvmpipe) | `handover-v07-glowup.md` |
| Réseau, sessions, stockage | TEST-NET/SESS/STOR | PASS (versions antérieures) | harnais historique |
| Installation et mise à jour | TEST-INST-001/002, TEST-UPD-001 | PASS (versions antérieures) | harnais historique |
| Intégrité et signature de distribution | TEST-SEC-001 | **PARTIEL** — empreintes SHA-256 vérifiées historiquement ; signature ISO et barrière de publication non vérifiées ; `Verify=no` pour les images de mise à jour | `ADR-007`, `04-security/01-security-privacy.md`, `05-design/09-installer.md` |
| Accessibilité — moteur et TTS | TEST-A11Y-001/002 | NON EXÉCUTÉ (cibles v0.8, moteurs absents) | `05-design/11-accessibility-engine.md` |
| Contraste | TEST-A11Y-003 | NON EXÉCUTÉ — aucune capture représentative mesurée | `07-brand/03-color/02-contrast-matrix.md` (valeurs opaques seulement) |
| Assets audio (statique, ajoutés le 01/12) | catalogue SND-001 à SND-005 | **PASS** — générateur déterministe, 5 WAV PCM 24 bits/48 kHz/mono ; `ffprobe` durées, `ffmpeg volumedetect` pic −3,1 dBFS | `10-sound-design/05-catalog/01-system-sounds.md` |
| Lecture audio / écoute | hors test runtime | **NON EXÉCUTÉ** — aucun moteur YAOR ; pas d'écoute contrôlée | `10-sound-design/07-production/05-listening-tests.md` |
| Performance (démarrage, mémoire) | TEST-PERF-001 | NON EXÉCUTÉ | — |
| Rendu sans GPU / repli explicite | TEST-COMPAT-001/002 | PASS (session de référence) | `evidence-graphics.md` |

## 4. Validation de la session desktop (29–30/11/2026)

| Contrôle | Résultat |
|---|---|
| ISO desktop reconstruite | **PASS** — 01/12/2026 11:58, `out/yaor-desktop-current-test.iso` ; 14 binaires ELF vérifiés, aucune dépendance manquante |
| Binaire `yaor-session` embarqué | **PASS** — `NEEDED` résolus contre le rootfs de référence |
| Démarrage de la session graphique | **EN COURS** — VM relancée le 01/12 (`virtio-vga-gl`, `qemu-xhci`, `usb-tablet`) ; confirmation visuelle attendue |
| Bureau Braise affiché | **EN COURS** — dépend du point précédent |
| Nouveau logo dans l'ISO | **PASS** — asset et préset `glass-braise` conformes dans l'image reconstruite |

La correction du chargement des bibliothèques avait été vérifiée statiquement pour l'ISO
construite le 29/11. Cette image est antérieure au nouvel asset logo : la reconstruction,
la vérification `NEEDED` sur l'image courante et l'exécution QEMU restent requises. Ce sont
les contrôles bloquants de clôture.

## 5. Écarts connus

| ID | Écart | Effet | Réponse | Responsable | Échéance |
|---|---|---|---|---|---|
| E-01 | Un build sans `PKG_CONFIG_SYSROOT_DIR` lie les bibliothèques de l'hôte | `yaor-session` sort en 127 dans l'image | Build documenté avec le rootfs de référence ; vérifier `readelf -d` avant livraison | Mainteneur | Fait (procédure) |
| E-02 | Menu décalé de 36 px possible (`MENU_GAP`) | Flou du volet subtilement décalé | Constante `paint_menu` à ajuster après capture | Mainteneur | v0.8 |
| E-03 | Alt+Tab dépend du premier état de modificateurs | Sélecteur inopérant si l'état n'arrive pas | Vérifier en session ; repli clavier à définir | Mainteneur | v0.8 |
| E-04 | Volume masqué sans `amixer` | Contrôle absent du centre | Comportement voulu (pas de repli silencieux) ; documenter | Mainteneur | Fait (documenté) |
| E-05 | Sondes pixel historiques obsolètes | Faux négatifs QA | Ré-étalonner avec `anim_ms = 0` | Mainteneur | v0.8 |
| E-06 | Flou limité au fond d'écran | Pas de flou des fenêtres derrière une barre | `GlPainter` prévu (`gl-preparation-v07.md`) | Mainteneur | v0.8 |
| E-07 | `yaor-term` = tampon de lignes | `vim`/`htop` inutilisables | `yaor-term` retiré : `foot` 1.21.0 (émulateur VT complet) tient le rôle `terminal` | Mainteneur | Fait (code) — à confirmer en QEMU |
| E-08 | Validation matérielle réelle absente | Compatibilité non prouvée hors QEMU | Campagne matérielle à planifier | Mainteneur | Avant v1.0 |

## 6. Ce qui n'a pas été testé

- Session graphique de l'ISO corrigée (contrôle bloquant, § 4).
- Interopérabilité des protocoles `ext-idle-notify-v1`, `ext-session-lock-v1` et
  `ext-data-control-v1` : aucun client de verrouillage ou de veille n'est livré.
- Parcours de verrouillage/déverrouillage et reprise après veille (aucun essai).
- Parité GPU sur matériel réel (seul VirGL/llvmpipe a été exercé).
- Accessibilité et sortie vocale Mooré (v0.8).
- Lecture des sons dans le système et écoute utilisateur (les assets seuls ont été testés statiquement).
- Performance de démarrage et mémoire au repos (cibles REQ-NF-001/002 non mesurées).
- Restauration après sinistre (aucun essai chronométré).

## 7. Décision

| Question | Réponse |
|---|---|
| La version est-elle livrable ? | **Non déclarée** : l'ISO courante est reconstruite et testée unitairement ; la confirmation visuelle de la session desktop dans QEMU reste le contrôle bloquant |
| Les régressions connues sont-elles bloquantes ? | Aucun nouveau échec Rust ; les limites du § 5 restent ouvertes selon le périmètre de release |
| Le rapport est-il complet ? | Partiel : QEMU visuel, audio réel, mémoire mesurée et restauration restent à faire ou hors périmètre explicitement indiqué |

## 8. Historique

- v0.8 (06/12/2026) : précision du périmètre de commit testé et statut partiel de
  `TEST-SEC-001` ; alignement du rapport sur la nouvelle décomposition des cas
  d'accessibilité/contraste.
- v0.6 (05/12/2026) : revue sur le commit `bca618d` — `cargo check` et `cargo test`
  PASS (206 tests, 32 suites), avec le rootfs construit localement ; protocoles
  `ext-idle-notify-v1`, `ext-session-lock-v1` et `ext-data-control-v1` consignés comme
  implémentés sans client ni validation QEMU ; build release non relancé. Le décompte de
  206 tests remplace celui de 231 utilisé le 01/12.
- v0.5 (01/12/2026) : pilote `ext-workspace-v1` implémenté et testé (231 tests PASS), build
  release PASS, ISO de test reconstruite et VM relancée ; confirmation visuelle en attente.
- v0.4 (01/12/2026) : revue documentaire RECIPE, traçabilité HRS et exigences audio
  corrigées ; aucune nouvelle campagne QEMU ni release build.
- v0.3 (01/12/2026) : `cargo check` PASS, 226 tests PASS, clarification des preuves
  historiques, nouveaux assets audio vérifiés statiquement ; ISO non reconstruite avec le
  nouvel asset logo et session QEMU toujours non confirmée.
- v0.2 (30/11/2026) : intégration de la livraison v0.7, rebuild hors ligne, correction
  `libdisplay-info`, ISO desktop reconstruite ; rapport au format du guide.
- v0.1 (14/11/2026) : résultats de la livraison « glow-up » (221 tests, parité PASS),
  consignés dans `06-testing/07-handover-v07-glowup.md`.
