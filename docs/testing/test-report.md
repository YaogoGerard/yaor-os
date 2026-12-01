# Rapport de test : YAOR OS v0.7

> **Version** 0.2 · **Statut** En relecture · **Date** 30/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner

Ce rapport consigne les résultats **mesurés** de la version 0.7 (« Verre » + identité
« Braise »). Il ne remplace pas les cas de test (`testing/test-cases.md`) ni les preuves
détaillées (`testing/evidence-graphics.md`, `testing/handover-v07-verre.md`,
`testing/handover-v07-glowup.md`).

**Verdict** : intégration et build **conformes** ; validation graphique en invité
**partielle**. La livraison reste en relecture tant que la session desktop de l'ISO
corrigée n'a pas été confirmée dans QEMU.

## 1. Objet et périmètre

| Élément | Valeur |
|---|---|
| Version produit | 0.7 |
| Image | `yaor-desktop-x86_64-0.2.0.iso` (version d'image 0.2.0, ADR-022) |
| Commit de référence | voir `git log` au moment de la livraison |
| Environnement hôte | Linux x86_64, Rust épinglé, build hors ligne |
| Environnement invité | QEMU, 2 Go, 4 vCPU, `virtio-vga-gl` |
| Auteur du rapport | mainteneur du dépôt |

## 2. Résultats de build et de tests unitaires

| Contrôle | Commande | Résultat |
|---|---|---|
| Analyse statique | `cargo check --workspace --all-targets --offline` | **PASS** — 0 erreur, 0 avertissement |
| Tests unitaires et composants | `cargo test --workspace --offline` | **PASS** — 228 tests, 0 échec |
| Build de livraison | `cargo build --release --workspace --offline` | **PASS** |
| Fermeture des dépendances | `readelf -d` sur les 15 binaires vs rootfs | **PASS** — aucune bibliothèque absente |
| Cohérence `Cargo.lock` | comparaison aux manifestes (20 crates) | **PASS** — 0 écart |
| Encodage | scan U+FFFD / CRLF / cyrillique | **PASS** — propre |

**Condition de build** : les bibliothèques de référence sont celles du rootfs cible, pas
celles de l'hôte :

```sh
cd components
PKG_CONFIG_PATH=/tmp/opencode/rootfs-live/usr/lib/pkgconfig \
PKG_CONFIG_SYSROOT_DIR=/tmp/opencode/rootfs-live \
cargo build --release --workspace --offline
```

Sans `PKG_CONFIG_SYSROOT_DIR`, le linker prend les bibliothèques de l'hôte et produit un
binaire non exécutable dans l'image (voir § 6, écart E-01).

## 3. Résultats par domaine

| Domaine | Cas | Résultat | Preuve |
|---|---|---|---|
| Boot BIOS/UEFI | TEST-BOOT-001 | PASS (versions antérieures) | `evidence-graphics.md` |
| Pile graphique | TEST-GFX-002 | PASS | `evidence-graphics.md` |
| Compositor | TEST-GFX-003/004 | PASS | `evidence-graphics.md` |
| Desktop Core, tiling, multi-écrans | TEST-DESK-001 | PASS | `evidence-graphics.md` |
| Profils classique / macOS / tiling | TEST-UI-001/002/003/004 | PASS | `evidence-graphics.md` |
| Matière verre et Braise | TEST-UI-005 | PASS (26 contrôles `qa-glass` ; tiling non capturé) | `handover-v07-verre.md` |
| Notifications, centre, lanceur, sélecteur | TEST-UI-006/007 | PARTIEL — binaires connectés et rendus, `qa-components.sh` non exécuté | `handover-v07-verre.md` |
| Parité CPU↔GPU | TEST-GFX-005 | PASS (llvmpipe) | `handover-v07-glowup.md` |
| Réseau, sessions, stockage | TEST-NET/SESS/STOR | PASS (versions antérieures) | harnais historique |
| Installation et mise à jour | TEST-INST-001/002, TEST-UPD-001 | PASS (versions antérieures) | harnais historique |
| Accessibilité | TEST-A11Y-001/002/003 | NON EXÉCUTÉ (v0.8) | — |
| Performance (démarrage, mémoire) | TEST-PERF-001 | NON EXÉCUTÉ | — |
| Rendu sans GPU / repli explicite | TEST-COMPAT-001/002 | PASS (session de référence) | `evidence-graphics.md` |

## 4. Validation de la session desktop (29–30/11/2026)

| Contrôle | Résultat |
|---|---|
| ISO desktop reconstruite | **PASS** — 29/11/2026 21:23 |
| Binaire `yaor-session` embarqué | **PASS** — `NEEDED libdisplay-info.so.2`, présent dans le rootfs |
| Démarrage de la session graphique | **NON CONFIRMÉ** — à rejouer dans QEMU |
| Bureau Braise affiché | **NON CONFIRMÉ** — dépend du point précédent |

La correction du chargement des bibliothèques est vérifiée statiquement (en-têtes
`NEEDED` du binaire contre le contenu du rootfs). Elle n'est pas encore confirmée à
l'exécution : c'est le seul contrôle bloquant la clôture de ce rapport.

## 5. Écarts connus

| ID | Écart | Effet | Réponse | Responsable | Échéance |
|---|---|---|---|---|---|
| E-01 | Un build sans `PKG_CONFIG_SYSROOT_DIR` lie les bibliothèques de l'hôte | `yaor-session` sort en 127 dans l'image | Build documenté avec le rootfs de référence ; vérifier `readelf -d` avant livraison | Mainteneur | Fait (procédure) |
| E-02 | Menu décalé de 36 px possible (`MENU_GAP`) | Flou du volet subtilement décalé | Constante `paint_menu` à ajuster après capture | Mainteneur | v0.8 |
| E-03 | Alt+Tab dépend du premier état de modificateurs | Sélecteur inopérant si l'état n'arrive pas | Vérifier en session ; repli clavier à définir | Mainteneur | v0.8 |
| E-04 | Volume masqué sans `amixer` | Contrôle absent du centre | Comportement voulu (pas de repli silencieux) ; documenter | Mainteneur | Fait (documenté) |
| E-05 | Sondes pixel historiques obsolètes | Faux négatifs QA | Ré-étalonner avec `anim_ms = 0` | Mainteneur | v0.8 |
| E-06 | Flou limité au fond d'écran | Pas de flou des fenêtres derrière une barre | `GlPainter` prévu (GL-PREPARATION) | Mainteneur | v0.8 |
| E-07 | `yaor-term` = tampon de lignes | `vim`/`htop` inutilisables | Chantier émulateur VT | Mainteneur | À DÉFINIR |
| E-08 | Validation matérielle réelle absente | Compatibilité non prouvée hors QEMU | Campagne matérielle à planifier | Mainteneur | Avant v1.0 |

## 6. Ce qui n'a pas été testé

- Session graphique de l'ISO corrigée (contrôle bloquant, § 4).
- Parité GPU sur matériel réel (seul VirGL/llvmpipe a été exercé).
- Accessibilité et sortie vocale Mooré (v0.8).
- Performance de démarrage et mémoire au repos (cibles REQ-NF-001/002 non mesurées).
- Restauration après sinistre (aucun essai chronométré).

## 7. Décision

| Question | Réponse |
|---|---|
| La version est-elle livrable ? | **Sous réserve** : confirmer la session desktop dans QEMU |
| Les régressions connues sont-elles bloquantes ? | Non, sauf E-01 (corrigé) |
| Le rapport est-il complet ? | Non : § 4 et § 6 à compléter |

## 8. Historique

- v0.2 (30/11/2026) : intégration de la livraison v0.7, rebuild hors ligne, correction
  `libdisplay-info`, ISO desktop reconstruite ; rapport au format du guide.
- v0.1 (14/11/2026) : résultats de la livraison « glow-up » (221 tests, parité PASS),
  consignés dans `testing/handover-v07-glowup.md`.
