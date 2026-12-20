# SAD : document d'architecture logicielle

> **Version** 0.5 · **Statut** Brouillon · **Dernière mise à jour** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Ce document suit les 12 sections d'arc42. Une section sans objet l'indique en une phrase.

## 1. Introduction et objectifs

YAOR est un système d'exploitation Linux dont l'identité est un bureau configurable
(Caméléon), un compositor Rust et une accessibilité multilingue. Les exigences clés sont
REQ-SW-001 à REQ-SW-034 (`02-requirements/01-srs.md`).

| Objectif de qualité | Mesure | Référence |
|---|---|---|
| Démarrage rapide | ISO live → bureau < 60 s (QEMU, 2 Go, 4 vCPU) | REQ-NF-001 |
| Mémoire maîtrisée | Session Classique ≤ 6 Mo PSS par composant résident (panel, notifications) au repos | REQ-NF-002 |
| Rendu disponible sans GPU | Bureau fonctionnel en llvmpipe | REQ-NF-008, RG-012 |
| Configuration sans reconstruction | Thème/profil appliqués au SIGHUP | REQ-NF-009 |

Parties prenantes : porteur du projet, mainteneur, contributeurs, utilisateurs finaux,
référent protection des données (`01-product/01-prd.md` § 4).

## 2. Contraintes

- **Techniques** : noyau Linux, build depuis les sources, vendor hors ligne, x86_64
  d'abord, Wayland, Smithay 0.7, rendu logiciel obligatoire (ADR-001, ADR-016, ADR-018,
  ADR-019, ADR-024).
- **Organisationnelles** : une personne maintient l'essentiel ; les composants doivent
  rester remplaçables (RG-005).
- **Légales** : aucune donnée personnelle collectée par défaut ; conformité à vérifier
  (`04-security/01-security-privacy.md`).

## 3. Contexte et périmètre

Le contexte et les conteneurs sont décrits dans `03-architecture/01-c4-model.md`. Le système
fournit un environnement de bureau complet ; il ne fournit pas de suite applicative
(éditeur, tableur, navigateur) au-delà des outils listés au PRD § 5.

## 4. Stratégie de solution

1. **Réutiliser** l'écosystème Linux (noyau, systemd, Mesa, PipeWire, libinput).
2. **Un seul fournisseur par besoin** : un composant retenu remplace son homologue
   seulement après décision et validation de son périmètre (RG-001, ADR-017, ADR-030).
3. **Un seul Desktop Core** : profils et thèmes sont des configurations relues à chaud.
4. **Une couture de rendu** (`Painter`) : le CPU est la référence et le repli ; le GPU
   s'y branchera sans réécrire les widgets (ADR-026, [`préparation GL`](../06-testing/05-gl-preparation-v07.md)).
5. **Surfaces au plus juste** : jamais de tampon plein écran pour une carte de quelques
   centaines de pixels (ADR-029).

## 5. Vue des blocs

```text
Applications
     |
YAOR Desktop (panel, dock, notifications, centre, lanceur, sélecteur, réglages)
     |
YAOR Compositor (Smithay) — fenêtrage, entrées, raccourcis, couches
     |
Pile graphique (Mesa, libdrm, libinput, PipeWire)
     |
Services système (systemd, logind, seatd, D-Bus, networkd, iwd, udisks2)
     |
Userland (uutils, glibc, bibliothèques)
     |
Noyau Linux
     |
Matériel
```

| Besoin | Fournisseur retenu | Décision |
|---|---|---|
| Noyau | Linux | ADR-001 |
| Init et services | systemd | ADR-004 |
| Coreutils / findutils | uutils | ADR-012, ADR-017 |
| Élévation de privilèges | sudo-rs | ADR-012 |
| Réseau | systemd-networkd + resolved, iwd | ADR-013 |
| Stockage | udisks2 | ADR-014 |
| Installateur | `yaor-install` + `yaor-slot` | ADR-015 |
| Packaging | image immuable | ADR-003, ADR-015 |
| Compositor | Smithay | ADR-005 |
| Rendu | Mesa + libdrm, CPU de référence | ADR-024 |
| Audio | PipeWire + wireplumber | ADR-024 |
| Entrée | libinput + libevdev | ADR-024 |
| Bureau | composants YAOR et clients tiers configurés par rôle | ADR-028, ADR-030, ADR-031 |

Détail et justification : `03-architecture/04-component-selection.md`.

## 6. Vue d'exécution

**Démarrage live.** Limine → noyau → initramfs (EROFS + overlay) → systemd →
`yaor-session` → compositor (`--tty-udev`) → panel, dock, `yaor-notifyd` (ADR-010,
ADR-011, ADR-023). `yaor-notifyd` prend `org.freedesktop.Notifications` sur le bus de
session dès qu'il est libre (ADR-032) ; sinon il sert seulement YN1 et `yaor-notify`
suit le propriétaire réel.

**Changement de thème ou de profil.** `yaor-ctl theme set` ou l'application Réglages
écrit `desktop.toml` par `yaor_config::edit`, puis envoie SIGHUP ; compositor, panel et
dock relisent et réappliquent leur part ; le fond flouté est recalculé une fois.

**Outil superposé.** Le compositor lance l'outil (raccourci `[keys]`) ; l'outil crée un
bouchon 1×1 et une carte, demande le clavier exclusif si nécessaire, et se ferme sur
Échap ou clic hors carte (ADR-029).

**Mise à jour installée.** `yaor-slot` écrit l'image inactive (slot B), vérifie, puis
bascule ; le retour arrière rebascule le slot A sans toucher `/var` (ADR-015).

## 7. Vue de déploiement

Voir `03-architecture/03-deployment.md` : environnements, pipeline, médias d'amorçage,
reproductibilité, sauvegarde et retour arrière.

## 8. Concepts transverses

- **Configuration** : `desktop.toml` est la source de vérité ; un seul chemin d'écriture
  (`yaor_config::edit`) ; relecture au SIGHUP (ADR-027).
- **Erreurs** : un composant indisponible est masqué ou signalé, jamais remplacé
  silencieusement (RG-012, principe 6).
- **Journaux** : systemd journal ; le compositor journalise le renderer retenu
  (`renderer GL` / logiciel) pour la QA.
- **Sessions** : `logind` + `seatd` ; le compositor est maître DRM/KMS (ADR-014,
  ADR-025).
- **Sécurité** : vérification SHA-256 des sources ; la signature de l'ISO est une exigence
  d'ADR-007, mais reste non satisfaite opérationnellement (signature conditionnelle à
  `YAOR_GPG_KEY`, sans garde de publication) ; session graphique non privilégiée lorsque
  c'est possible (ADR-025).
- **Accessibilité** : informations AT-SPI, moteur indépendant du profil (ADR-006).
- **Mémoire** : fond décodé à taille réduite, logo maître 128 px, `malloc_trim`, surfaces
  au plus juste (ADR-029).
- **Internationalisation** : chaînes en français ; le Mooré est une cible de sortie
  vocale, pas encore une locale complète.

## 9. Décisions d'architecture

Les décisions sont consignées dans `docs/11-adr/` (ADR-000 à ADR-032). Le registre
`ADR-000-registre-des-decisions.md` en donne l'index. Toute nouvelle décision remplace
l'ancienne ; elle ne la réécrit pas.

## 10. Qualité

Scénarios mesurables : voir REQ-NF-001 à REQ-NF-013. Les résultats obtenus sont dans
`06-testing/03-test-report.md`. Un scénario non mesuré est marqué `À DÉFINIR` avec un
responsable.

## 11. Risques et dette technique

| Risque / dette | Effet | Réponse |
|---|---|---|
| `yaor-term` (tampon de lignes) ne savait pas émuler un VT | `vim`/`htop` inutilisables | **Écarté** : `yaor-term` retiré ; le rôle `terminal` est tenu par `yaor-terminal` (natif, ADR-034) — `rio` 0.5.20 l'avait brièvement tenu (ADR-030, amendement 08/12/2026) avant son retrait du 20/12/2026 (ADR-031 décision 12) |
| Flou du verre limité au fond d'écran | Pas de flou des fenêtres derrière une barre | GL dynamique prévu v0.8 ([`préparation GL`](../06-testing/05-gl-preparation-v07.md)) |
| Sondes pixel historiques obsolètes | QA visuelle à ré-étalonner | `qa/qa-glass.sh`, `qa/qa-components.sh` |
| Build LFS long et fragile | Cycle de livraison lent | Vendor + scripts ; rootfs reconstruit à partir de l'EROFS |
| Dépendance à Smithay 0.7 vendoré | Montée de version coûteuse | ADR-005, ADR-018 |
| Documentation volumineuse | Risque de dérive | Guide de documentation, en-têtes, statuts |

## 12. Glossaire

Voir `01-product/03-glossary.md`.
