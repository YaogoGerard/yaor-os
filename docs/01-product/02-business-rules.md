# Règles métier : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 30/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Une règle est soit un **invariant** (le système empêche toute violation), soit une
**politique** (un événement réel peut la violer ; la conséquence est décrite). Ces règles
s'appliquent quelle que soit la technique retenue.

| ID | Type | Règle |
|---|---|---|
| RG-001 | Politique | YAOR DEVRAIT réutiliser un composant existant lorsqu'il satisfait le besoin fonctionnel et technique ; tout écart est justifié par écrit. |
| RG-002 | Politique | Lorsqu'une implémentation Rust suffisamment adaptée existe, YAOR DEVRAIT la privilégier. |
| RG-003 | Politique | Une implémentation Rust expérimentale NE DOIT PAS remplacer une solution mature pour la seule raison qu'elle est en Rust. |
| RG-004 | Invariant | Aucun composant existant NE DOIT être réimplémenté sans justification technique documentée (ADR). |
| RG-005 | Invariant | Les composants externes DOIVENT être intégrés de manière à pouvoir être remplacés sans modification majeure des autres couches. |
| RG-006 | Invariant | Le comportement configurable du bureau DOIT être défini par des fichiers de configuration, et un seul fichier fait foi par paramètre. |
| RG-007 | Invariant | Les composants développés spécifiquement pour YAOR DOIVENT se concentrer sur les fonctionnalités qui constituent l'identité du système. |
| RG-008 | Invariant | L'image NE DOIT PAS dépendre d'un gestionnaire de paquets classique : le système est construit depuis les sources et mis à jour par image immuable (ADR-001, ADR-003). |
| RG-009 | Invariant | Une mise à jour d'un système installé DOIT écrire l'image inactive (A/B) ; un retour arrière DOIT être possible sans perte des données de `/var` (ADR-015). |
| RG-010 | Invariant | Un seul démon réseau est actif : `systemd-networkd` + `systemd-resolved` pour le filaire, `iwd` pour le Wi-Fi (ADR-013). |
| RG-011 | Invariant | Il n'existe qu'un seul Desktop Core : les profils (classique, macOS-like, tiling) sont des configurations, pas des systèmes indépendants. |
| RG-012 | Invariant | Le rendu logiciel reste la référence et le repli permanent : une accélération GPU ne DOIT jamais provoquer un échec silencieux ; en cas d'indisponibilité, le chemin CPU est utilisé (ADR-024). |
| RG-013 | Invariant | Chaque source téléchargée DOIT être vérifiée par empreinte SHA-256 avant usage (ADR-007). |
| RG-014 | Politique | Le système NE DOIT PAS collecter de données personnelles par défaut : ni télémétrie, ni compte en ligne, ni identifiant persistant (voir `04-security/01-security-privacy.md`). |
| RG-015 | Politique | Une donnée personnelle éventuellement traitée (par exemple un nom d'utilisateur local) DOIT rester sur la machine et être supprimable par l'utilisateur. |
| RG-016 | Invariant | Un besoin fonctionnel NE DOIT PAS avoir plus d'un fournisseur dans l'image : un composant Rust retenu remplace son homologue C/GNU, qui n'est pas embarqué (ADR-017). |

## Portée

- RG-001 à RG-007 reprennent les règles historiques du projet et les précisent.
- RG-008 à RG-013 et RG-016 découlent des ADR d'architecture (ADR-001, ADR-003, ADR-007,
  ADR-013, ADR-015, ADR-017, ADR-024).
- RG-014 et RG-015 découlent de l'analyse `04-security/01-security-privacy.md`.

## Vérification

Chaque invariant est vérifié par inspection (RG-002, RG-004, RG-005, RG-007, RG-010,
RG-011, RG-013, RG-016) ou par test (RG-001, RG-003, RG-006, RG-008, RG-009, RG-012).
La traçabilité est tenue dans `02-requirements/03-traceability.md`.
