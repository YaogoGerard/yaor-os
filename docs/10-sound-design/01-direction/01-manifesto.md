# Manifeste sonore : YAOR OS

> **Version** 0.2 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** porteur du projet · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. État

Cinq sons système sont **livrés comme assets** (01/12/2026) : démarrage, notification
normale, notification critique, erreur d'action, branchement secteur. Ils sont dans
`maquettes/sound-design/audio/` et décrits dans `catalog/system-sounds.md`.

Ils ne sont **pas encore intégrés** : aucun moteur de sons système ne les joue. La pile
audio existe (PipeWire, wireplumber, ALSA) et le centre de contrôle affiche le volume
lorsqu'un mixer est disponible. Aucune vibration ni retour sonore d'interface n'est
produit par YAOR à ce jour.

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
| YAOR doit-il émettre un son au démarrage ? | **Oui**, discret (SND-001) | Porteur du projet | Décidé le 01/12/2026 |
| Quels événements ont un son ? | **Cinq** : démarrage, notification normale/critique, erreur, secteur | Porteur du projet | Décidé le 01/12/2026 |
| Son activé ou désactivé par défaut ? | `À DÉFINIR` — dépend du moteur d'intégration | Porteur du projet | Avant v0.9 |
| Volume système indépendant du volume média ? | `À DÉFINIR` | Mainteneur | Avant v0.9 |

Le silence reste l'état par défaut tant qu'aucun moteur ne joue les fichiers : la
livraison des assets ne crée pas de son inattendu.

## 4. Ce que le module ne couvre pas

- La musique et les sons applicatifs (responsabilité des applications).
- Le bruit aéraulique ou mécanique (aucun produit physique).
- La vibration (aucun matériel cible identifié).

## 5. Pièces liées

- `10-sound-design/05-catalog/01-system-sounds.md`
- `10-sound-design/07-production/04-native-integration.md`
- `08-ui-ux/02-system/01-design-system.md` (signal visuel)
- `03-architecture/02-sad.md` § 8 (pile audio)
