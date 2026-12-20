# YAOR — version finale : état réel (mise à jour 2)

## Vérifié (compilé + testé ici — 463 tests, 0 échec, `cargo test --workspace`)
Le **compositeur compile** contre Smithay 0.7.0 (crates.io) avec tout le code ajouté, et ses 20 tests passent.
Pas de GPU ni de session Wayland ici : le rendu à l'écran n'a pas pu être vu en vrai.

| Lot | Contenu |
|---|---|
| Caméléon | palette dérivée du fond d'écran (Oklab, WCAG), tous les outils + terminal à chaud, `yaor-ctl chameleon/wallpaper` |
| Fluidité | `yaor-motion` : ressorts, glissement des fenêtres, pacer de frames (qualité adaptative) |
| Apps natives | `yaor-calc`, `yaor-edit` (sélection, annuler, presse-papiers, enregistrement atomique), `yaor-monitor` (CPU/mémoire/processus, TERM/KILL), `yaor-view` (PNG/JPEG, zoom, navigation) sur le squelette `yaor-app` (thème + SIGHUP + clavier répété + presse-papiers) ; fichiers `.desktop` dans `data/applications` |
| Accessibilité | `[accessibility]` : contraste ≥ 7:1 garanti, animations/transparence réduites, pointeur 1–3×, touches rémanentes (option lue) ; `yaor-ctl access …` |
| Écrans | `[output.NOM]` : échelle fractionnaire, mode/fréquence, rotation/miroir, position, extinction ; appliqué à la connexion, échelle/rotation/position à chaud au SIGHUP ; `yaor-ctl display …` |
| Gestes | balayage 3–4 doigts : espace suivant/précédent, vue d'ensemble (machine à états testée, branchée dans l'entrée libinput) |
| Saisie | text-input-v3 + input-method-v2 (fcitx5/ibus/clavier virtuel), **réservé à une liste blanche de binaires** (`YAOR_IME_ALLOW` pour étendre) |
| Son | cloche système → son du thème XDG (`yaor_sys::sound`) |
| Stabilité par bureau | matrice de 240 configurations (Classic/macOS/Tiling × 4 fonds × 4 réglages Caméléon × 5 réglages d'accessibilité) : aucune panique, couleurs valides, texte ≥ 4.5:1 (≥ 7:1 en contraste renforcé), options effectives |
| Polices | repli automatique (DejaVu/Noto/FreeSans/WQY si présentes, ou `YAOR_FALLBACK_FONT`) pour symboles, grec, etc. |
| Fluidité+ | glissement d'entrée à chaque changement d'espace de travail ; taille du pointeur rechargée à chaud ; VRR appliqué si le pilote l'annonce |
| Polices+ | TTC et CJK à contours TrueType (WenQuanYi, IPA…), plans > BMP, **emoji couleur** (Noto Color Emoji, tables CBDT/PNG), sélecteurs de variante et teintes de peau ignorés proprement |
| PDF | `yaor-view` ouvre les PDF (rendu 100 % Rust `hayro`, pages ←/→, testé sur un vrai PDF) |
| Écrans à chaud | changement de mode/fréquence au SIGHUP (modeset DRM, ancien mode conservé si refusé) |
| Espaces | entrée **et sortie** animées (fantôme de la fenêtre qui part) |
| Capture d'écran | wlr-screencopy (sortie entière ou région, tampons shm) implémenté dans le compositeur, **réservé à une liste blanche** (grim, portail wlr, wf-recorder, wayvnc, `yaor-*`, `YAOR_CAPTURE_ALLOW`) ; débloque les portails Screenshot/ScreenCast |
| Portails | `data/portals/yaor-portals.conf` + `yaor.portal` (config seulement) |

## À valider sur machine réelle (compile, mais jamais exécuté)
1. Démarrer la session ; vérifier glissement des fenêtres et fluidité (`RUST_LOG=debug`, voir `pacing`).
2. `yaor-ctl display set <écran> scale=1.5 mode=…` sur un vrai écran ; mode/extinction = au branchement.
3. Pavé tactile : balayage 3 doigts. 4. fcitx5 : saisie + fenêtre de candidats. 5. `yaor-ctl access contrast on`.
6. Apps : `yaor-calc`, `yaor-edit f.txt`, `yaor-monitor`, `yaor-view img.png` — copier/coller entre elles.

## Limites connues / non fait
- **Flou temps réel des fenêtres derrière une surface translucide (backdrop GPU)** : NON branché, volontairement. Il exige de lire le framebuffer en cours de composition dans le chemin de rendu principal ; faute de GPU ici, une erreur donnerait un écran noir. Le verre actuel floute le fond d'écran (mis en cache). Les shaders `yaor-gpu` restent testés (parité CPU) pour un branchement fait sur machine réelle.
- **Capture** : curseur non incrusté, pas de dmabuf (copie CPU, un peu plus lente qu'un partage GPU) ; le chemin de lecture des pixels est compilé et ses conversions testées, mais jamais exécuté sans vrai GPU — à valider avec `grim out.png` puis le portail.
- **CJK en CFF** (Noto Sans CJK .otf/.ttc) toujours illisible par le rastériseur : repli sur WenQuanYi/IPA/Droid s'ils sont installés. Emoji : un caractère à la fois (pas de fusion des séquences ZWJ en un seul glyphe).
- **PDF** : pas de sélection/recherche de texte, rendu fixe à 144 dpi puis zoom bitmap.
- **Build hors ligne** : nouvelles dépendances `hayro`/`hayro-syntax` (et leurs sous-dépendances, déjà dans `Cargo.lock`) à ajouter au dossier vendored (`cargo vendor`).
- Caméléon activé par défaut (`yaor-ctl chameleon off`). « Parfait » ne se prouve pas sans usage réel : suivre la checklist et remonter les défauts.
