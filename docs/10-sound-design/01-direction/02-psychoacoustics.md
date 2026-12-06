# Repères psychoacoustiques du set YAOR : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** concepteur sonore · **Relecteurs** acousticien à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Portée

Les sons v0.7 sont de courts signaux synthétiques, pas une signature sonore validée par
écoute. Les fréquences et niveaux ci-dessous sont des paramètres de synthèse et de fichier,
pas une mesure de perception, de confort ou d'innocuité auditive.

## 2. Décisions de conception actuelles

- Durées de 260 à 950 ms ; pas de boucle ni de répétition automatique.
- Attaques douces de 5 à 20 ms ; décroissance exponentielle.
- Fondamentales choisies entre 82 et 659 Hz ; partiels supérieurs amortis.
- Les événements critiques utilisent une séquence de deux notes et ont aussi un état
  visuel persistant ; aucune alerte n'est sonore seulement.
- Pas d'adaptation au bruit ambiant, pas d'accès au microphone, pas de ducking décidé.

Ces choix sont des hypothèses de design et n'ont pas été soumis à des écoutes contrôlées.

## 3. Limites

L'égalité de crête numérique ne garantit pas une égalité de sonie perçue. L'oreille dépend
de la fréquence, du niveau d'écoute et du contexte ; un rendu à haut volume peut rester
inconfortable même si le fichier ne sature pas.

`À DÉFINIR` — mesure de niveau acoustique au transducteur et revue de confort ;
responsable : concepteur sonore ; échéance : avant intégration dans une image distribuée.
