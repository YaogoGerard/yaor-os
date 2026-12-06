# Licences des sons : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Sons livrés

| Fichier | Origine | Droits |
|---|---|---|
| `demarrage-session-01.wav` | synthèse additive ; `scripts/generate_sound_assets.py` | Généré pour YAOR OS ; aucune banque ni échantillon tiers |
| `notification-normale-01.wav` | idem | idem |
| `notification-critique-01.wav` | idem | idem |
| `erreur-action-01.wav` | idem | idem |
| `alimentation-branchement-01.wav` | idem | idem |

Aucun enregistrement, boucle ou instrument échantillonné n'est utilisé : les fichiers
sont entièrement calculés (sinusoïdes et enveloppes). La licence de distribution suit
celle du projet ; `À DÉFINIR` — responsable : porteur du projet ; échéance : avant
distribution publique (voir la licence du dépôt).

## 2. Outils

| Outil | Usage | Licence |
|---|---|---|
| Python 3 (bibliothèque standard `wave`, `math`, `struct`) | génération via `scripts/generate_sound_assets.py` | PSF License |
| `ffmpeg` / `ffprobe` | mesure (format, crête) | LGPL/GPL selon build, non livré |

Aucun outil de génération n'est embarqué dans l'image : les WAV sont des livrables, pas
des dépendances d'exécution.

## 3. Règles

1. Un son dont la provenance n'est pas documentée n'est pas livré.
2. Une banque tierce exige une licence compatible et une attribution.
3. Le fichier de licence du projet reste la référence ; ce document décrit l'origine,
   pas les termes complets.
