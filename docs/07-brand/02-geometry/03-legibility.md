# Lisibilité des déclinaisons de marque : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 01/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Déclinaisons

| Usage | Fichier | Taille de sortie | État vérifié |
|---|---|---:|---|
| Barre | `logo-mark-24.png` | 24 × 24 px | Rendu inspecté ; silhouette visible, pas de wordmark |
| Menu | `logo-mark-32.png` | 32 × 32 px | Rendu disponible |
| Dock | `logo-mark-56.png` | 56 × 56 px | Rendu disponible |
| Asset système | `logo-mark-128.png` | 128 × 128 px | Source de `components/yaor-assets/assets/logo.png` |
| Communication | `logo-primary-512.png`, `logo-primary-1024.png` | 512/1024 px | Dérivés du SVG maître |

Les tailles indiquent les pixels du fichier, pas des pixels CSS à un facteur d'échelle donné.
Le wordmark complet n'est pas utilisé sous 512 px dans cette série.

## 2. Résultats et limites

Les fichiers ont été rendus depuis les SVG par `rsvg-convert`. Le mark seul est destiné aux
petites tailles ; les lettres du verrouillage complet ne sont pas adaptées à 24 px.
Aucun essai imprimé, écran haute densité ou test de reconnaissance utilisateur n'a été
réalisé.

| Validation manquante | Responsable | Échéance |
|---|---|---|
| Test de reconnaissance à 24 px auprès d'utilisateurs | Porteur du projet | Avant v1.0 |
| Épreuve imprimée et seuil de taille minimale | Porteur du projet | Avant tout usage imprimé |
| Favicon 16 px dédié | Mainteneur | Avant lancement d'un site |

## 3. Vérification technique

À chaque export : comparer le PNG au maître, conserver l'alpha, vérifier le format et les
dimensions avec `file`/`identify`, et ne pas ré-échantillonner un PNG pour créer une autre
taille (rendre chaque taille depuis le SVG).
