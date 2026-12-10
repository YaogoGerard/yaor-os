# États et microcopie : YAOR OS

> **Version** 0.3 · **Statut** Brouillon · **Dernière mise à jour** 10/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Les messages sont en français, à la deuxième personne, sans jargon. Un message dit ce qui
s'est passé et ce que l'utilisateur peut faire. Les libellés ci-dessous sont ceux du
produit ; un nouveau message suit le même format.

## 1. États vides

| Contexte | Message |
|---|---|
| Sélecteur sans fenêtre | « Aucune fenêtre ouverte » |
| Historique de notifications vide | « Aucune notification » |
| Recherche sans résultat | « Aucun résultat » |

> Le message « Tapez une commande après > » a été retiré : le mode `> commande` est
> hors périmètre depuis la révision de REQ-SW-030 (10/12/2026, ADR-031 ; ex-écart
> n° 9, clos).

## 2. États de chargement et de succès

| Contexte | Message |
|---|---|
| Téléchargement | « Téléchargé : 100 % ✓ » |
| Compilation | « Compilation réussie » |
| Copie de fichier | « Copie terminée » |
| Profil appliqué | « Profil appliqué : Classique » |
| Espace actif | « Espace 2 actif — 2 fenêtres » |
| Thème | « verre : actif » / « verre : plat » |

## 3. États d'erreur et d'indisponibilité

| Contexte | Message | Règle |
|---|---|---|
| Carte son absente | « Pas de carte son » | Le contrôle est masqué ou signalé, jamais simulé |
| Volume sans mixer | Contrôle absent | Pas de faux pourcentage |
| Réseau | « Connecté » / « Hors ligne » | L'état affiché est l'état réel |
| Batterie | « Sur batterie », « En charge », « Batterie faible » | Absente si aucune batterie |
| Batterie critique | « Il reste 9 %. Branchez le chargeur. » | Alerte, pas de blocage |
| Valeur de thème invalide | Message explicite + code 2 | L'ancien fichier est conservé |

## 4. Actions destructives

| Action | Libellé | Confirmation |
|---|---|---|
| Éteindre | « Éteindre » | Oui, si des fenêtres sont ouvertes |
| Redémarrer | « Redémarrer » | Oui, si des fenêtres sont ouvertes |
| Tout effacer (historique) | « Tout effacer » | Oui |

## 5. Règles de rédaction

1. Pas de « Erreur inconnue » : le composant nomme la cause connue.
2. Pas de point d'exclamation, pas de majuscules criardes.
3. Un bouton décrit l'action (« Appliquer », « Annuler »), pas « OK ».
4. Une troncature est signalée ; le texte complet reste accessible.
5. Les identifiants techniques (YN1, SIGHUP, A/B) ne sont pas montrés à l'utilisateur
   final sans explication.
