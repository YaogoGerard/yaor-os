# Catalogue des sons système : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Date** 30/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner

## 1. État du catalogue

**Aucun son n'est livré en v0.7.** Le tableau ci-dessous liste les événements candidats ;
tous sont `À DÉFINIR` et aucun fichier n'existe.

| ID | Événement | Son | Durée | Fichier | Statut |
|---|---|---|---|---|---|
| SND-001 | Démarrage de session | — | — | — | `À DÉFINIR` |
| SND-002 | Notification normale | — | — | — | `À DÉFINIR` |
| SND-003 | Notification critique | — | — | — | `À DÉFINIR` |
| SND-004 | Erreur d'action | — | — | — | `À DÉFINIR` |
| SND-005 | Branchement / débranchement d'alimentation | — | — | — | `À DÉFINIR` |
| SND-006 | Volume à zéro | — | — | — | `À DÉFINIR` |

## 2. Règles d'un son système

- Durée courte (cible indicative : moins d'une seconde ; valeur exacte `À DÉFINIR`).
- Attaque douce, pas de pointe agressive ; pas de boucle.
- Timbre cohérent avec l'identité « Braise » : chaud, feutré, jamais strident.
- Un son critique ne se répète pas indéfiniment.
- Un son est doublé d'un signal visuel (REQ-NF-004, accessibilité).

## 3. Formats et livraison

- Format de livraison : `À DÉFINIR` (WAV non compressé pour le mastering, format runtime
  à décider).
- Emplacement des fichiers livrés : `maquettes/sound-design/audio/` (hors `docs/`).
- Nommage : `snd-<id>-<evenement>.<ext>`.

## 4. Vérification

Aucun test audio n'est défini à ce jour. Les futurs cas devront vérifier : présence du
fichier, lecture via la pile audio, coupure utilisateur, absence de son si la sortie est
indisponible, et non-régression visuelle.
