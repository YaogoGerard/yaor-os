# Déploiement et exploitation : YAOR OS

> **Version** 0.6 · **Statut** Brouillon · **Dernière mise à jour** 06/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Ce document décrit les environnements, le pipeline et l'exploitation. Les détails de
construction (scripts, correctifs par paquet, répartition des répertoires) sont dans
`12-contributing/01-build-notes.md`.

## 1. Environnements

| Environnement | Usage | Support |
|---|---|---|
| Développement | Build, tests unitaires, composants | Hôte Linux x86_64, toolchain Rust hôte |
| Recette / QA | Boot, tests système et graphiques | QEMU (BIOS et UEFI), ISO `yaor-live` |
| Production | Système installé | Disque GPT, slots A/B, image immuable |

Il n'existe pas de serveur central : YAOR est un système local. La publication des mises
à jour produit des empreintes SHA-256 et, lorsque la clé de distribution est fournie, des
artefacts signés hébergés par le canal choisi par le distributeur (voir § 3). Pour l'ISO,
REQ-SW-022 rend la signature obligatoire avant distribution ; actuellement, les scripts
ne la produisent que si `YAOR_GPG_KEY` est défini et n'ont pas de garde empêchant une
publication non signée. La distribution reste donc bloquée jusqu'à la mise en place et la
vérification de cette porte.

## 2. Pipeline de livraison

```text
Sources épinglées (SHA-256)
  -> Toolchain croisée
  -> Root filesystem
  -> Noyau + initramfs
  -> Image EROFS (immuable)
  -> ISO Limine (BIOS + UEFI), empreinte SHA-256 (signature détachée si `YAOR_GPG_KEY`)
  -> Images de mise à jour + manifestes `SHA256SUMS` (signature si clé)
```

| Étape | Script | Privilèges |
|---|---|---|
| Vérification de l'hôte | `scripts/00_check_host.sh` | utilisateur |
| Téléchargement et empreintes | `scripts/01_download.sh` | utilisateur |
| Toolchain croisée | `scripts/02_toolchain.sh` | utilisateur |
| Outils temporaires | `scripts/03_temp_tools.sh` | utilisateur |
| Système de base (chroot) | `scripts/04_chroot_build.sh` | root |
| Initramfs | `scripts/05_initramfs.sh` | utilisateur |
| EROFS + ISO | `scripts/06_make_iso.sh` | root |
| Publication des mises à jour | `scripts/07_publish.sh` | root, explicite |

`scripts/build.sh` enchaîne 00 à 06 et s'arrête à la première erreur. Chaque étape est
idempotente ; les journaux sont dans `build/logs/`, les marqueurs dans `build/stamps/`.

**Médias produits** :

- `yaor-live-x86_64-<ver>.iso` — console au boot, pour les bancs QA.
- `yaor-desktop-x86_64-<ver>.iso` — bureau au boot (`yaor-session.service` activée,
  porte `/etc/yaor/desktop-autostart`).

## 3. Gestion des secrets

| Secret | Usage | Stockage |
|---|---|---|
| Clé de signature de l'ISO | Signature des images (ADR-007) | Hors dépôt ; à définir avec le distributeur |
| Clé de signature `SHA256SUMS` | Mises à jour (`systemd-sysupdate`) | Hors dépôt ; à définir |
| Identifiants réseau | Aucun par défaut | — |

Aucune clé privée n'est versionnée. La procédure de génération, de sauvegarde et de
rotation des clés est `À DÉFINIR` — responsable : mainteneur ; échéance : avant la
première publication publique. La même échéance s'applique à une garde de release qui
refuse une ISO non signée et à la vérification indépendante de sa signature. Pour les
mises à jour, le trousseau `import-pubring` doit être provisionné et la vérification
par signature (défaut `yes` de sysupdate 262, manifeste `SHA256SUMS.gpg`) testée avant
d'être activée.

## 4. Migration des données

- Les mises à jour remplacent la racine ; `/var` est préservé (RG-009, ADR-015).
- Aucun schéma de base de données n'est embarqué. Les données applicatives restent dans
  les répertoires personnels et `/var`, hors image.
- Un retour arrière rebascule le slot précédent sans toucher aux données.

## 5. Retour arrière

1. Le slot actif est identifié par `yaor-slot`.
2. En cas d'échec de démarrage, `yaor-slot-confirm` ne confirme pas le nouveau slot ;
   le chargeur rebascule l'entrée Limine vers le slot précédent.
3. Le noyau et la racine sont repointés ensemble (ADR-022).
4. Procédure manuelle : `yaor-slot rollback` (voir `yaor-slot --help`).

## 6. Supervision et journaux

- Journaux système : `journald` (volatil en live, persistant sur installation).
- Le compositor journalise le renderer retenu (`renderer GL` ou logiciel) et les erreurs
  de session.
- QA : `qa/qa-glass.sh`, `qa/qa-components.sh` (invité), `qa/gpu-parity.sh` (hôte),
  `qa/qemu-virgl.sh` (lancement QEMU CPU / VirGL).
- Aucune télémétrie distante (RG-014).

## 7. Sauvegarde et restauration

- Données utilisateur : sauvegarde à la charge de l'utilisateur ; aucun service de
  sauvegarde n'est fourni en v0.7.
- **Essai de restauration** : `À DÉFINIR` — responsable : mainteneur ; échéance : avant
  v1.0. L'essai devra être chronométré et consigné dans `06-testing/03-test-report.md`.

## 8. Procédure d'incident

1. Constater et consigner (journal, capture, version d'image).
2. Isoler : revenir au slot précédent si le démarrage est en cause.
3. Corriger sur une branche, avec un test de non-régression.
4. Publier une nouvelle image (version produit incrémentée).
5. Consigner l'incident et la décision dans le rapport de test de la version.

## 9. Responsables

| Activité | Responsable |
|---|---|
| Build et publication | Mainteneur du dépôt |
| QA et décision de livraison | Mainteneur, avec relecture |
| Clés de signature | Mainteneur + porteur du projet ; politique et détenteurs à définir avant première publication |
| Protection des données | Référent désigné (`04-security/01-security-privacy.md`) |
