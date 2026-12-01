# Manifeste sonore : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Date** 30/11/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner

## 1. État

Le son n'est **pas une fonction livrée** en v0.7. La pile audio existe (PipeWire,
wireplumber, ALSA) et le centre de contrôle affiche le volume lorsqu'un mixer est
disponible ; aucun son système, aucune vibration et aucun retour sonore d'interface ne
sont produits par YAOR à ce jour.

Ce module est donc un **cadre**, pas une spécification de sons existants. Aucun fichier
audio n'est livré.

## 2. Principes

1. **Le silence est un état valide.** Une interface silencieuse reste complète ; le son
   ne porte jamais seul une information.
2. **Pas de repli silencieux.** Si un son ne peut pas être joué, l'information visuelle
   reste correcte ; l'absence de son n'est pas masquée par un autre bruit.
3. **Contrôle utilisateur.** Tout son système doit pouvoir être coupé, indépendamment du
   volume général.
4. **Accessibilité.** Un son d'alerte est doublé d'un signal visuel ; aucun son n'est
   déclenché en boucle.
5. **Sobriété.** Peu de sons, courts, non mélodiques ; pas de son de démarrage tonitruant.
6. **Licence claire.** Tout fichier sonore est créé pour le projet ou couvert par une
   licence compatible, avec attribution.

## 3. Décisions à prendre

| Question | Statut | Responsable | Échéance |
|---|---|---|---|
| YAOR doit-il émettre un son au démarrage ? | `À DÉFINIR` | Porteur du projet | Avant v1.0 |
| Quels événements ont un son (notification, erreur, branchement) ? | `À DÉFINIR` | Porteur du projet | Avant v0.9 |
| Son activé ou désactivé par défaut ? | `À DÉFINIR` | Porteur du projet | Avant v0.9 |
| Volume système indépendant du volume média ? | `À DÉFINIR` | Mainteneur | Avant v0.9 |

Aucune de ces décisions n'est prise par défaut dans le code : le silence actuel est un
état de fait, pas une doctrine validée.

## 4. Ce que le module ne couvre pas

- La musique et les sons applicatifs (responsabilité des applications).
- Le bruit aéraulique ou mécanique (aucun produit physique).
- La vibration (aucun matériel cible identifié).

## 5. Pièces liées

- `sound-design/catalog/system-sounds.md`
- `sound-design/production/native-integration.md`
- `ui-ux/system/design-system.md` (signal visuel)
- `architecture/sad.md` § 8 (pile audio)
