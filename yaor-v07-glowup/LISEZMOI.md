# YAOR v0.7 « Verre » + « Braise » — livraison

- `components/`  workspace complet mis à jour — à copier sur `components/` du dépôt
- `docs/PASSATION-v07.md`  **à lire en premier** : statut de vérification mesuré, ce qui n'est PAS vérifié, intégration
- `docs/ADR-025-theme-verre.md`, `ADR-026-identite-braise.md`  décisions
- `docs/GL-PREPARATION.md`  préparation GPU (parité CPU↔GPU, mesures, décision)
- `qa/`  `qa-glass.sh`, `qa-components.sh` (dans l'invité), `gpu-parity.sh` (hôte), `qemu-virgl.sh`
- `previews/`  rendus produits par le VRAI code de dessin (14 images)

Première commande : `cd components && cargo check --workspace --offline`
(la vérification a été faite avec Smithay 0.7.0 de crates.io et rustc 1.97).

Nouveautés à essayer :
    yaor-ctl theme list | set glass-glacier | tune glass_blur=30
    Alt+Tab · Mod+Space (recherche, calcul, > commande) · Mod+n (centre) · Mod+o (vue d'ensemble)
    yaor-notify "Titre" "Corps"
