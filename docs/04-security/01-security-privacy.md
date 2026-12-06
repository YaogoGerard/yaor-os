# Sécurité et données personnelles : YAOR OS

> **Version** 0.6 · **Statut** Brouillon · **Dernière mise à jour** 06/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner (référent technique, référent protection des données)
> **Vérifié le** — · **Périmètre** —

## 1. Périmètre

YAOR est un système d'exploitation local. Il ne fournit **aucun service en ligne**, ne
collecte **aucune télémétrie** et ne crée **aucun compte distant**. Les données
personnelles éventuelles sont celles que l'utilisateur crée lui-même sur sa machine.

Ce document couvre : les données présentes localement, les menaces liées au système et à
la chaîne d'approvisionnement, les mesures, et les obligations à vérifier avant une
distribution publique.

## 2. Cadre juridique (Burkina Faso)

État relevé le 29/11/2026, à partir de sources secondaires :

| Sujet | Situation |
|---|---|
| Loi sur les données personnelles | Loi n° 037-2026/ALP (adoptée le 3 août 2026), abrogeant la loi n° 001-2021/AN |
| Autorité | ARCOD, créée par la loi organique n° 038-2026/ALP |
| Transition | La CIL reste compétente jusqu'à l'installation effective de l'ARCOD |
| Mise en conformité | Six mois à compter de l'entrée en vigueur |
| Entrée en vigueur | À CONFIRMER sur le texte officiel ; une source secondaire indique une promulgation le 22 septembre 2026 |
| Repère de planification | Être conforme avant le **22 mars 2027** (repère prudent, pas une échéance légale vérifiée) |

> **Limite.** Ces informations proviennent de sources secondaires ; le texte officiel n'a
> pas été vérifié par un juriste. Elles ne constituent pas un avis juridique.

**Qualification à trancher** : YAOR n'effectue aucun traitement pour son propre compte.
Un utilisateur qui installe YAOR reste responsable de ses données. Une distribution
publique du système peut néanmoins créer des obligations (information, sécurité,
vulnérabilités). `À DÉFINIR` — responsable : porteur du projet, avec un juriste ;
échéance : avant toute distribution publique.

## 3. Inventaire des données locales

| Donnée | Finalité | Emplacement | Accès | Conservation |
|---|---|---|---|---|
| Nom de compte et répertoire personnel | Identifier l'utilisateur local | `/etc/passwd`, `/home/<nom>` | Utilisateur, root | Jusqu'à suppression du compte |
| Configuration du bureau | Préférences | `~/.config/yaor/desktop.toml`, `/etc/yaor/desktop.toml` | Utilisateur, root | Jusqu'à suppression |
| Historique des notifications | Consulter les notifications passées | `$XDG_RUNTIME_DIR/yaor/history.log` (volatil) | Utilisateur | Session |
| Identifiants Wi-Fi (PSK) | Connexion aux réseaux connus | `/var/lib/iwd/*.psk` | root | Jusqu'à oubli du réseau |
| Journaux système | Diagnostic | journald | root, groupe journal | Politique locale |
| Fichiers utilisateur | Usage personnel | `/home/<nom>` | Utilisateur, root | À la charge de l'utilisateur |

Aucune de ces données n'est transmise à YAOR ni à un tiers par le système.

## 4. Rôles

| Rôle | Responsabilité |
|---|---|
| Utilisateur | Propriétaire de ses données ; gère ses sauvegardes et ses comptes |
| Mainteneur du projet | Chaîne d'approvisionnement, intégrité des images, correctifs |
| Référent protection des données | Vérifie la qualification juridique et les obligations de distribution |
| Distributeur (le cas échéant) | Information des utilisateurs, publication des mises à jour |

## 5. Analyse des menaces (STRIDE)

| Menace | Scénario | Mesure | Exigence |
|---|---|---|---|
| Usurpation | Un processus local se fait passer pour un autre | Permissions POSIX, `logind`/`seatd`, pas de D-Bus pour les notifications (YN1 sur socket utilisateur) | REQ-SW-023 |
| Falsification | Une source ou une image est remplacée | SHA-256 épinglé ; signature ISO cible ADR-007, non opérationnelle (clé à définir) | REQ-SW-022 |
| Répudiation | Contestation d'une action | Journal systemd horodaté | — |
| Divulgation | Lecture des fichiers d'un autre utilisateur | Permissions, répertoires personnels 0700 | REQ-SW-023 |
| Interception | Écoute réseau | Aucun service en ligne ; mises à jour vérifiées par somme SHA-256 (signature à activer) | REQ-SW-022 |
| Déni de service | Compositor en échec | Console tty de secours, redémarrage du service | REQ-NF-007 |
| Élévation de privilèges | Un client Wayland atteint root | Session non privilégiée lorsque possible, `sudo-rs`, polkit | ADR-025 |
| Fuite par télémétrie | Collecte cachée | Aucune télémétrie (RG-014) | REQ-NF-005 |

## 6. Mesures retenues

1. **Chaîne d'approvisionnement** : toutes les sources sont vérifiées par SHA-256. REQ-SW-022
   exige une ISO distribuée signée, mais la signature reste une cible non satisfaite : les
   scripts ne signent que si `YAOR_GPG_KEY` est défini et n'interdisent pas la publication
   sans signature ; la clé de distribution et la porte de release restent à définir
   (`03-architecture/03-deployment.md` § 3).
2. **Moindre privilège (cible non atteinte en v0.7)** : ADR-025 retient une session non
   privilégiée via `logind`, avec `sudo-rs` pour l'élévation. Dans l'image actuelle, le
   compositor et les clients de session tournent encore en root (`yaor-session.service`,
   autologin `/run/user/0`) ; l'écart est assumé et suivi par ADR-025, au statut Proposé.
3. **Aucune collecte** : pas de télémétrie, pas de compte en ligne, pas d'identifiant
   persistant (RG-014).
4. **Données locales supprimables** : configuration et historique sont des fichiers
   ordinaires, supprimables par l'utilisateur (RG-015).
5. **Isolation des notifications** : socket Unix dans `$XDG_RUNTIME_DIR`, permissions
   utilisateur, pas de D-Bus système.
6. **Mises à jour vérifiées** : les transferts `systemd-sysupdate` vérifient toujours la
   somme SHA-256 de l'artefact ; ils portent `Verify=no`, donc la signature du manifeste
   n'est **pas** exigée. La clé publique n'est pas provisionnée et la vérification par
   signature doit encore être activée et testée avant toute affirmation de mise à jour
   authentifiée (ADR-007).

## 7. Violation de données

Procédure : détecter → contenir → informer le mainteneur → évaluer → notifier les
utilisateurs si nécessaire → corriger → consigner. Le délai légal et la forme de
notification sont `À DÉFINIR` — responsable : juriste/référent protection des données ;
échéance : avant toute distribution publique. En l'absence de service central, une
violation concerne la chaîne de publication (clé compromise, image falsifiée) plus que des
données utilisateur.

## 8. À confirmer avant distribution publique

| Question | Qui | Échéance |
|---|---|---|
| Qualification juridique de la distribution de YAOR | Juriste | Avant distribution |
| Obligations d'information et de sécurité | Juriste | Avant distribution |
| Procédure de notification des vulnérabilités | Mainteneur | Avant distribution |
| Gestion et rotation des clés de signature | Mainteneur | Avant première publication |
| Politique de conservation des journaux par défaut | Mainteneur | v1.0 |
