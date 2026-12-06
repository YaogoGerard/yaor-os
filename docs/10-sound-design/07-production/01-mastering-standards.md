# Spécification de livraison audio : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** concepteur sonore à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Format des assets v0.7

| Paramètre | Valeur | Contrôle |
|---|---|---|
| Conteneur | WAV | `ffprobe` |
| Encodage | PCM signé little-endian 24 bits (`pcm_s24le`) | `ffprobe` |
| Échantillonnage | 48 000 Hz | `ffprobe` |
| Canaux | Mono | `ffprobe` |
| Durée | 260–950 ms selon le son | `ffprobe` |
| Pic d'échantillon | −3,1 dBFS mesuré | `ffmpeg ebur128` / inspection du signal |

Aucun seuil LUFS n'est fixé pour les sons très courts : l'analyseur n'est pas stable sur
les impulsions brèves du set. Le pic d'échantillon n'est pas une mesure de true peak ;
aucune valeur dBTP ne doit être publiée sans mesure dédiée.

## 2. Limites de livraison

Les assets ne sont pas normalisés au niveau sonore d'un haut-parleur particulier. Ils ne
sont pas intégrés à PipeWire et ne sont pas testés sur des haut-parleurs, casques ou
sorties Bluetooth. Aucun contrôle de sonie acoustique (dB SPL) n'est réalisé.

## 3. Règle future

Avant intégration runtime, comparer la sonie perçue après lecture sur les sorties cibles,
fixer le niveau par événement, mesurer le vrai pic (true peak) et faire contrôler l'absence
de clipping et de fatigue auditive. Responsable : concepteur sonore ; échéance : avant
intégration de la lecture dans une release.
