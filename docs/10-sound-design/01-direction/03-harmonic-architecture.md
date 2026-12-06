# Architecture harmonique : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** concepteur sonore · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Intention

Le set utilise des signaux courts à spectre simple plutôt qu'une mélodie ou des échantillons.
Les hauteurs sont des paramètres de synthèse, calculés à partir de fréquences en Hz ; elles
ne constituent pas une gamme musicale officiellement adoptée par la marque.

## 2. Motifs présents

| Son | Notes/fondamentales programmées | Mouvement |
|---|---|---|
| SND-001 | 110, 220 et 329,63 Hz | Accord doux, arrivée de session |
| SND-002 | 523,25 Hz | Une note courte |
| SND-003 | 659,25 puis 523,25 Hz ; basse de 130,81 Hz | Deux notes descendantes, alerte critique |
| SND-004 | 98 → 82 Hz | Glissando descendant d'erreur |
| SND-005 | 440 puis 659,25 Hz | Deux notes montantes, branchement |

## 3. Partiels et enveloppe

Le générateur ajoute des partiels harmoniques amortis (coefficients décroissants) à la
fondamentale. Les notes utilisent une attaque de 5 à 30 ms et une décroissance
exponentielle. Les paramètres et fichiers générés sont dans
`maquettes/sound-design/audio/` ; le catalogue machine est la source de leurs événements.

## 4. Validation non réalisée

Aucune écoute comparative n'a déterminé si les motifs sont distincts, agréables ou
appropriés culturellement. Les impressions « chaud », « feutré », « critique » sont des
intentions de direction, pas des résultats expérimentaux. Voir
`production/listening-tests.md`.
