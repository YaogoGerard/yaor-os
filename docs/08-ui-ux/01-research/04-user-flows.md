# Flux utilisateurs : YAOR OS

> **Version** 0.5 · **Statut** En relecture · **Dernière mise à jour** 10/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Les écrans de référence sont dans `maquettes/ui-ux/screens/` (hors `docs/`) ; les
composants dans `08-ui-ux/02-system/01-design-system.md`. Chaque flux se termine par un état
observable, pas par une intention.

## 1. Changement de profil

Deux voies équivalentes vers le même résultat : le Desktop Core recharge la configuration
et le comportement change sans toucher à la logique (REQ-SW-015).

```text
Utilisateur -> Menu YAOR / Réglages -> Profils de bureau -> Sélection -> Appliquer
            -> yaor_config::edit -> SIGHUP -> compositor + clients -> nouveau comportement
```

1. **GUI** : dialog « Profils de bureau » (trois cartes Classique / macOS-like / Tiling,
   badge « Actif », boutons `Annuler` / `Appliquer`) ; l'application n'a lieu qu'à la
   confirmation.
2. **CLI** : `yaor-ctl profile set classic` → « Profil appliqué : Classique ».

État : **livré**. Le rechargement à chaud (SIGHUP) est prouvé par `t-yaor-profil` ;
aucune session n'est relancée.

## 2. Lancement d'applications (profil classique)

```text
Taskbar / Menu YAOR -> Volet menu -> Recherche ou Épinglées -> Lancement -> Fenêtre centrée
```

Rendu : `maquettes/ui-ux/screens/classique/07-ecran.png`. Le volet contient la recherche, la
grille « Épinglées » (Fichiers, Terminal, Web, Éditeur, Réglages, Profils, Musique,
Calcul), la ligne utilisateur et le bouton d'alimentation.

État : livré (v0.6 étape 1b).

## 3. Manipulation d'une fenêtre

```text
Clic (focus + raise) -> Move (barre de titre) / Resize (bord)
                     -> Minimiser (Mod+m ou bouton) -> Restaurer (taskbar ou Mod+m)
```

État : focus, raise, move, resize, minimiser/restaurer et décorations serveur livrés
(`t-yaor-float`).

## 4. Espaces de travail (profil tiling)

```text
Barre supérieure (1-5) ou yaor-ctl workspace N -> espace actif -> fenêtres maître+pile
```

Rendu : `maquettes/ui-ux/screens/tiling/07-ecran.png`. État : layout maître+pile (v0.5) et
espaces 1-5 (v0.6) livrés ; `t-yaor-espaces`.

## 5. Modification de la présentation

```text
Édition desktop.toml ou yaor-ctl theme ... -> SIGHUP -> Desktop Core -> nouvelle présentation
```

Un thème ne modifie que la présentation ; jamais la logique du Desktop Core. Une valeur
hors bornes est refusée (code 2), l'ancien fichier est conservé.

## 6. Notification

```text
Application -> yaor-notify -> socket YN1 -> yaor-notifyd -> carte + history.log
```

- Une notification normale est masquée si le mode « ne pas déranger » est actif ; elle
  reste dans l'historique.
- Une notification **critique** traverse le mode « ne pas déranger » et reste jusqu'au
  clic.
- Le centre de contrôle permet de consulter l'historique et de basculer le mode.

État : code livré (v0.7). L'aller-retour complet **n'est pas prouvé en QEMU** :
`qa/qa-components.sh` n'a pas été exécuté (`06-testing/03-test-report.md`, TEST-UI-006).

## 7. Centre de contrôle

```text
Mod+n ou clic sur le tray -> carte du centre -> réseau / volume / luminosité /
batterie / silence / verre / historique / alimentation
```

Une fonction indisponible est **masquée**, jamais simulée : sans `amixer`, le volume
n'apparaît pas ; sans batterie (VM), la jauge de batterie est absente.

État : code livré (v0.7) ; parcours non exécuté en QEMU (`qa/qa-components.sh` non
exécuté, `06-testing/03-test-report.md`, TEST-UI-007).

## 8. Lanceur de recherche

```text
Mod+Space -> fuzzel -> recherche d'applications (.desktop) -> lancement
```

`fuzzel` remplace `yaor-launcher` depuis le 02/12/2026 (ADR-030, ADR-031) : il couvre la
recherche d'applications et le mode dmenu. Le calcul et la syntaxe `> commande` de
l'ancien lanceur sont **hors périmètre** depuis la révision de REQ-SW-030 (10/12/2026,
ADR-031) ; un lanceur à plugins reste sélectionnable par `[clients]` si le besoin
réapparaît.

État : livré (rôle `launcher` de `[clients]`, défaut `fuzzel`).

## 9. Sélecteur Alt+Tab et vue d'ensemble

```text
Alt+Tab maintenu -> sélecteur parcourt les fenêtres -> relâchement d'Alt -> activation
Mod+o -> vue d'ensemble -> clic ou Échap
```

État : code livré (v0.7) ; parcours non exécuté en QEMU (`qa/qa-components.sh` non
exécuté) ; point à surveiller : le sélecteur suppose recevoir un premier état
de modificateurs à l'obtention du clavier exclusif (`06-testing/03-test-report.md`, E-03).

## 10. Réglages

```text
yaor-settings -> thème / bureau -> mêmes fonctions que yaor-ctl -> même fichier
```

Aucune logique propre à l'application : elle appelle `yaor-config` et envoie le même
SIGHUP. État : livré (v0.7).
