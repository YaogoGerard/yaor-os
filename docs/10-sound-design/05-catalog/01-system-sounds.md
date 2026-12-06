# Catalogue des sons système : YAOR OS

> **Version** 0.4 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Set livré (v0.7, post-livraison)

Cinq sons créés pour YAOR par synthèse additive (aucun échantillon tiers). Les fichiers
sont dans `maquettes/sound-design/audio/`, hors `docs/`. Ils ne sont **pas encore
intégrés** : aucun moteur de sons système n'est livré. Le générateur reproductible est
`scripts/generate_sound_assets.py` (bibliothèque standard Python).

| ID | Événement | Fichier | Durée | Crête | Équivalent visuel |
|---|---|---|---|---|---|
| SND-001 | Démarrage de session | `demarrage-session-01.wav` | 950 ms | −3,1 dBFS | barre et dock affichés |
| SND-002 | Notification normale | `notification-normale-01.wav` | 380 ms | −3,1 dBFS | carte de notification |
| SND-003 | Notification critique | `notification-critique-01.wav` | 550 ms | −3,1 dBFS | carte critique |
| SND-004 | Erreur d'action | `erreur-action-01.wav` | 300 ms | −3,1 dBFS | message d'erreur |
| SND-005 | Branchement secteur | `alimentation-branchement-01.wav` | 260 ms | −3,1 dBFS | icône batterie en charge |

Les données machine sont dans `catalog/sound-catalog.json` (mêmes champs).

## 2. Caractéristiques communes

- WAV PCM 24 bits, 48 kHz, mono.
- Attaque 5 à 20 ms, décroissance exponentielle, aucun clip.
- Timbre chaud et feutré (fondamentale + harmoniques 2 à 4 amorties), jamais strident.
- Fréquences entre 82 Hz et 659 Hz ; aucun son aigu isolé.
- Pic d'échantillon à −3,1 dBFS ; true peak non mesuré, donc aucune conformité dBTP n'est affirmée.
- La sonie intégrée (LUFS) n'est fiable que pour les sons ≥ 500 ms ; elle n'est donc pas
  retenue comme critère pour les sons courts.

## 3. Ce qui n'est pas livré

- Aucun son de volume à zéro, de débranchement, de fermeture de session ni de
  verrouillage.
- Aucun son d'application : le son applicatif reste la responsabilité des applications.
- Aucune vibration : aucun matériel cible identifié.

## 4. Règles

- Un son est doublé d'un signal visuel ; aucun son ne porte seul une information.
- Pas de boucle, pas de répétition automatique.
- La coupure utilisateur reste `À DÉFINIR` avant l'intégration : responsable : mainteneur ;
  échéance : avant v0.9 ; elle dépend du moteur d'intégration
  (`production/native-integration.md`).
- Tout nouveau son ajoute une fiche ici et une entrée dans le JSON.

## 5. Vérification

Contrôles effectués sur les fichiers livrés : format (`ffprobe`), durée, crête
(`ffmpeg ebur128`), absence de clip. Aucun test de lecture en session n'est possible
tant que le moteur n'existe pas.
