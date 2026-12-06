# Signature sensorielle : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Portée

YAOR est un système logiciel de bureau ; aucun écran tactile, actionneur haptique ou
châssis propriétaire n'est spécifié. La signature sensorielle se limite donc à l'image et
aux cinq assets audio décrits dans `10-sound-design/05-catalog/01-system-sounds.md`.

## 2. Correspondances prévues

| Événement | Visuel livré | Son asset | État d'intégration |
|---|---|---|---|
| Session prête | Bureau, barre et dock | SND-001 | Asset prêt ; lecture non intégrée |
| Notification normale | Carte + historique | SND-002 | Asset prêt ; lecture non intégrée |
| Notification critique | Carte persistante critique | SND-003 | Asset prêt ; lecture non intégrée |
| Échec d'action | Message textuel d'erreur | SND-004 | Asset prêt ; lecture non intégrée |
| Chargeur branché | État de batterie en charge | SND-005 | Asset prêt ; lecture non intégrée |

Les sons ne portent aucune information seule. Si l'audio est coupé ou indisponible, le
visuel reste le signal fonctionnel. Pas de vibration prévue.

## 3. Limites et suite

La coupure utilisateur, le volume, la politique par défaut et la lecture effective sont
`À DÉFINIR` lors du choix d'un moteur audio — responsable : mainteneur ; échéance : avant
v0.9. Aucune étude d'écoute ni mesure psychoacoustique n'a encore été menée ; ne pas
présenter le timbre « chaud et feutré » comme validé par des participants.
