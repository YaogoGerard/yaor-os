# Stratégie de test : YAOR OS

> **Version** 0.5 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Ce document définit les niveaux de test, les environnements, les critères d'entrée et de
sortie, et la politique de non-régression. Les cas sont dans `06-testing/02-test-cases.md` ; les
résultats dans `06-testing/03-test-report.md`.

## 1. Objectifs

1. Vérifier que chaque exigence obligatoire de `02-requirements/01-srs.md` a au moins une
   vérification (REQ-SW-018).
2. Prouver que le système démarre et reste utilisable **sans GPU** (RG-012).
3. Détecter les régressions de comportement avant chaque livraison.
4. Rendre les résultats reproductibles : une commande, un journal, un artefact.

## 2. Niveaux

| Niveau | Objet | Outil | Où |
|---|---|---|---|
| Unitaire | Modèles, parseurs, rendu pur | `cargo test` | Hôte |
| Composant | Interaction entre crates (config ↔ UI, notifications ↔ démon) | `cargo test`, tests d'intégration | Hôte |
| Intégration | Desktop Core ↔ compositor, configuration ↔ clients, pile graphique | QEMU + harnais série | Invité |
| Système | Boot, session, réseau, stockage, installation, mise à jour | QEMU + harnais | Invité |
| Graphique | Composition, couches, profils, rendu verre | Sondes pixel + `qa/qa-glass.sh` | Invité |
| Accessibilité | AT-SPI, contraste, sortie vocale | Inspection + tests dédiés | Invité |
| Compatibilité | Wayland/X11, BIOS/UEFI, CPU/GPU, entrées, audio | QEMU (BIOS, UEFI, VirGL) | Invité |

## 3. Environnements

| Environnement | Usage | Prérequis |
|---|---|---|
| Hôte de build | Tests unitaires, `cargo check`, build hors ligne | Rust épinglé, vendor, rootfs de référence |
| QEMU BIOS | Boot, console, réseau, stockage, installation | ISO `yaor-live`, 2 Go, 4 vCPU |
| QEMU UEFI | Boot UEFI, Limine | OVMF |
| QEMU VirGL | Chemin GPU virtuel, parité CPU↔GPU | `virtio-vga-gl`, EGL hôte |
| Matériel réel | Validation finale | Campagne non planifiée — mainteneur, avant v1.0 |

## 4. Règles d'exécution

- **La console série est lente** (~1 o/s) : les commandes invité produisent des sorties
  compactes (un chiffre, une ligne) ; le parse tolère les séquences ANSI/CR.
- **Après un reformattage GPT massif**, les outils invités appuyés sur udev (`lsblk`)
  peuvent suspendre : le slot écrit est déduit côté hôte du stdout de `sysupdate`.
- **Après un redémarrage invité**, attendre le marqueur unique du démarrage (ligne
  d'autologin agetty), pas une invite déjà présente dans le tampon.
- **Un update interrompu** laisse un slot « partial » : `yaor-slot update` ordonne
  `systemd-sysupdate vacuum` avant chaque mise à jour.
- **Instance unique** : deux compositors ne peuvent pas prendre le maître DRM ; les bancs
  QA démarrent leur propre instance, l'ISO desktop la démarre au boot.
- **Animations** : `anim_ms = 0` dans le `desktop.toml` de QA pour des sondes stables.
- **Sondes pixel** : ré-étalonnées après le changement de palette, de police et de
  géométrie de la v0.7 ; une sonde héritée de la v0.6 n'est pas valide.

## 5. Critères d'entrée

- `cargo check --workspace --all-targets --offline` sans erreur.
- `cargo test --workspace --offline` vert.
- ISO construite et empreinte SHA-256 calculée.
- Version produit et version d'image cohérentes (ADR-022).

## 6. Critères de sortie

Une version est livrable lorsque :

1. tous les cas obligatoires de `06-testing/02-test-cases.md` sont **PASS** ou **SKIP**
   documenté (jamais un faux PASS) ;
2. aucune régression sur les cas des versions antérieures ;
3. le rapport `06-testing/03-test-report.md` est rempli avec les résultats et les écarts ;
4. les écarts connus ont un responsable et une échéance.

## 7. Suspension et reprise

Une campagne est **suspendue** si : l'environnement de test n'est pas représentatif, une
dépendance externe empêche l'exécution, ou un défaut bloquant rend les résultats
suivants non significatifs. La suspension est consignée avec sa cause, son responsable et
la condition de reprise. Aucun résultat partiel n'est présenté comme un PASS.

## 8. Défauts

| Gravité | Définition | Délai de correction |
|---|---|---|
| Bloquant | Empêche le démarrage, la session ou l'installation | Avant toute livraison |
| Majeur | Fonction obligatoire dégradée, sans contournement acceptable | Avant la livraison ou écart accepté par écrit |
| Mineur | Gêne d'usage, contournement documenté | Version suivante |
| Cosmétique | Écart visuel sans perte de fonction | Backlog |

Chaque défaut a un responsable, une version cible et une nouvelle vérification. Un défaut
bloquant ouvert interdit la livraison.

## 9. Non-régression

| Domaine | Cas de garde |
|---|---|
| Boot BIOS/UEFI | TEST-BOOT-001 |
| Session et siège | TEST-SESS-001/002/003 |
| Compositor et fenêtrage | TEST-GFX-003/004, TEST-DESK-001 |
| Profils et configuration | TEST-UI-001/002/003/004, TEST-CONFIG-001/002 |
| Thème et outils v0.7 | TEST-UI-005/006/007, TEST-KEYS-001 |
| Rendu sans GPU | TEST-COMPAT-001/002 |
| Installation et mise à jour | TEST-INST-001/002, TEST-UPD-001 |

## 10. Accessibilité

Trois cas sont définis : TEST-A11Y-001 (transmission des informations accessibles),
TEST-A11Y-002 (sortie vocale Mooré) et TEST-A11Y-003 (contraste du thème). En v0.7,
TEST-A11Y-001/002 ne sont pas exécutables faute de moteur d'accessibilité et de TTS
(REQ-SW-012/013 et REQ-NF-004 sont reportées à v0.8). TEST-A11Y-003 est défini mais
n'a pas été exécuté : aucune capture représentative n'a été mesurée. État consigné dans
`06-testing/03-test-report.md` (NON EXÉCUTÉ, v0.8).

## 11. Compatibilité

Applications Linux (Wayland et X11), protocoles graphiques, périphériques d'entrée, GPU
supportés, audio, BIOS, UEFI et virtualisation. Les combinaisons non testées sont listées
comme telles dans le rapport ; elles ne sont pas déclarées compatibles.

## 12. Harnais existant

| Élément | Rôle |
|---|---|
| `qa/qa-glass.sh` | Présets, relecture du thème, bornes, retour plat (invité) |
| `qa/qa-components.sh` | Notifications, centre, lanceur, sélecteur (invité) |
| `qa/gpu-parity.sh` | Parité CPU↔GPU, jeton `GPU-PARITY: PASS` (hôte) |
| `qa/qemu-virgl.sh` | Lancement QEMU CPU ou VirGL |
| Harnais historique `/home/gerard/yaor-qa` | `yaexpect.py` + `t-*.py` (hors dépôt) |

Le harnais historique n'est pas versionné dans le dépôt ; sa reproduction est
`À DÉFINIR` — responsable : mainteneur ; échéance : avant v1.0.
