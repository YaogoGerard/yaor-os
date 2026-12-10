# Protocole de test d'utilisabilité : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 10/12/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Statut

Aucune séance utilisateur n'a été conduite ni mesurée. Le contenu ci-dessous est un
protocole prêt à exécuter ; il ne constitue pas un résultat de test.

## 2. Participants et consentement

Recruter des utilisateurs Linux débutants et expérimentés, ainsi que des personnes qui
utilisent des fonctions d'accessibilité. Effectif exploratoire : `À DÉFINIR` avec le
responsable de recherche ; ne pas tirer de conclusion statistique d'un petit échantillon.
Obtenir le consentement avant enregistrement. Ne pas inclure de mineurs sans autorisation
et cadre de protection appropriés.

## 3. Tâches

| ID | Tâche donnée sans guider | Mesures |
|---|---|---|
| UX-001 | Passer du profil actuel au profil Tiling puis revenir | Réussite, temps, erreurs, besoin d'aide |
| UX-002 | Ouvrir le lanceur, trouver une application et la lancer | Réussite, temps, erreurs |
| UX-003 | Rechercher un calcul puis lancer une commande connue | Compréhension du mode `>` et résultat correct |

> **Retirée du périmètre le 10/12/2026** : REQ-SW-030 a été révisée (ADR-031) — le
> calcul et la syntaxe `> commande` ne sont plus exigés du lanceur. La tâche UX-003
> n'est donc plus jouable telle quelle ; si le besoin réapparaît, elle reviendra avec
> l'adoption éventuelle d'un lanceur à plugins (`anyrun`, sélectionnable par `[clients]`).
| UX-004 | Ouvrir le centre et repérer le volume quand le mixer est indisponible | Compréhension de l'absence de contrôle |
| UX-005 | Retrouver une notification passée et désactiver le mode Ne pas déranger | Réussite, erreurs, compréhension de l'effet |
| UX-006 | Lire des libellés sur arrière-plan clair et sombre avec thème verre | Erreurs de lecture, demandes de zoom, contraste perçu |
| UX-007 | Utiliser une tâche avec clavier seul et repérer le focus | Blocages, ordre de focus, raccourcis découverts |

## 4. Méthode et analyse

1. Utiliser une image de build identifiée et noter hash, version, profil, résolution et
   périphériques présents.
2. Donner la tâche, sans expliquer le chemin ; demander de verbaliser si le participant
   le souhaite.
3. Enregistrer réussite/échec, temps, erreurs et demandes d'aide ; ne pas enregistrer
   audio/vidéo sans consentement distinct.
4. Après chaque tâche, demander confiance et difficulté sur une échelle définie avant la
   campagne (échelle `À DÉFINIR`).
5. Regrouper les problèmes par sévérité et fréquence ; associer chaque problème à un
   changement et un nouveau test.

## 5. Critères d'arrêt

Arrêter une tâche si le participant est bloqué plus de 2 minutes, si une donnée risque
l'effacement, ou si le comportement du build n'est pas celui documenté. Le délai de 2 min
est une règle de protocole proposée, à valider avant la campagne, pas un résultat.

## 6. Rapport futur

Pour chaque campagne consigner dates, nombre et profils de participants agrégés,
configuration, tâches, métriques, incidents, limites, changements décidés et re-tests.
Responsable : porteur du projet ; échéance : avant validation UX v1.0.
