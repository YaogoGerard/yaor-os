# Préparation GL (v0.7) : YAOR OS

> **Version** 0.1 · **Statut** En relecture · **Dernière mise à jour** 30/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Objectif : préparer un chemin GPU pour le matériau « verre » **sans perdre**
le chemin CPU, qui reste (1) la RÉFÉRENCE de la QA, (2) le REPLI quand il n'y
a pas de GL (QEMU sans accélération, pilote cassé, machine headless).

## Ce qui est livré
| Brique | Où | Statut |
|---|---|---|
| Shaders GLSL ES 1.00 : flou dual Kawase (réduction/agrandissement) + composition du verre | `yaor-gpu/shaders/*.frag` | **exécutés pour de vrai** (llvmpipe) |
| Passes de rendu Smithay (`Programs`, `blur`, `glass`, `clamp_to_edge`) | `yaor-gpu/src/lib.rs` | compilé contre Smithay 0.7.0 |
| Renderer GLES sans écran (EGL device) | `yaor-gpu/src/headless.rs` | utilisé par les tests |
| **Banc de parité CPU↔GPU** | `yaor-gpu/tests/parity.rs`, `qa/gpu-parity.sh` | PASS (jeton `GPU-PARITY: PASS`) ; sans EGL : `SKIP` explicite |
| Étalon CPU du flou (dual Kawase) | `yaor-ui/src/blur.rs` | 7 tests |
| Calibrage Kawase → aspect du flou boîte de production | `blur::plan_for_radius`, exemple `blur_match` | écart < 1/255 |
| **Couture `Painter`** (CPU aujourd'hui, GL demain) + `Recorder` | `yaor-ui/src/paint.rs` | 12 tests ; Réglages migré, rendu identique au pixel |
| Bancs de mesure | exemples `glass_bench` (CPU), `gpu_bench` (GPU) | – |
| Lancement QEMU CPU / VirGL | `qa/qemu-virgl.sh` | **non validé** (pas de KVM ici) |

Rien dans le bureau n'appelle `yaor-gpu` : l'activer est une décision du
compositor, pas un effet de bord de cette livraison.

## Ce que le banc de parité a attrapé (vrais pièges)
1. **Textures sans `CLAMP_TO_EDGE`** : le flou lit hors de l'image ; sans clamp
   le bord gauche se teinte de la couleur du bord droit (96 niveaux d'écart
   sur la première colonne). `yaor_gpu::clamp_to_edge` le pose explicitement.
2. **`damage` de `render_texture_from_to` est relatif au rectangle de
   destination**, pas au cadre : passer `dest` décalait de 2×(x,y) et rognait
   le coin haut-gauche des surfaces non placées en (0,0).
3. **Biais d'arrondi du filtre bilinéaire** : le pilote filtre en virgule
   fixe 8 bits ; ≈ +0,2 niveau par passe, cumulatif (1,2/255 en moyenne à
   8 passes de rendu). Imperceptible, mais le test tolère « par passe » : une
   vraie erreur de logique donne des dizaines de niveaux. Remède si besoin :
   textures intermédiaires RGBA16F (`GL_EXT_color_buffer_half_float`).
4. **Grain** : le hash GPU (flottant) diffère du hash CPU (entier) —
   visuellement équivalent, non identique ; le test de parité met `grain = 0`.

## Mesures (1920×1080, rayon 24) — à refaire sur la machine cible
| | Temps | Mémoire |
|---|---|---|
| CPU production (`Backdrop::new`, flou boîte ÷4) | **≈ 12 ms**, une seule fois (démarrage / SIGHUP / changement de sortie) | **≈ +1 Mo** résident (fond flouté basse résolution) |
| CPU étalon Kawase (`blur::dual_kawase`) | ≈ 680 ms | ≈ +18 Mo — oracle de test, **pas** un chemin de production |
| GPU sur llvmpipe (logiciel) | ≈ 100 ms | non représentatif d'un GPU |

Conséquence honnête : **pour un fond d'écran statique, le chemin CPU actuel est
déjà très bon** (12 ms une fois, ~1 Mo). Le GPU ne se justifie que pour du
flou **dynamique** (flou des fenêtres qui passent derrière une barre, flou
animé, transitions) où le CPU ne tiendrait pas 60 images/s. Les valeurs de
mémoire (« +89 Mo ») et de nombre de tests (« 117 ») d'une analyse reçue en
cours de session ne proviennent d'aucune mesure faite ici et n'ont pas été
reprises.

## Décision recommandée
1. **Garder le CPU comme référence et repli, définitivement** (la parité en
   dépend : sans étalon fixe, le shader n'a pas de juge).
2. **Ne pas migrer les widgets vers GL maintenant.** Écrire les nouveaux
   composants contre `Painter` (c'est fait pour Réglages, et ce sera le cas
   des composants du glow-up) : le jour où un `GlPainter` existe, ils suivent
   sans réécriture.
3. **Brancher `yaor-gpu` dans le compositor quand un besoin dynamique existe**
   (v0.8 : flou derrière les fenêtres). Étapes, à valider sur l'ISO :
   - compiler `Programs` une fois à la création du `GlesRenderer` (échec →
     repli CPU, jamais de panique) ;
   - dans `compositor/src/glass.rs`, mettre `material()` derrière un choix
     `cpu | gl | auto` (`YAOR_GLASS_BACKEND`), `auto` = GL si les shaders
     compilent ;
   - dans `element.rs`, une barre de titre de verre devient un élément
     texture à shader (`glass.frag`) au lieu d'un `MemoryRenderBuffer`.
   Le compositor passe par `MultiRenderer` : l'accès au `GlesRenderer` sous-
   jacent (et le cas Pixman) est le point à vérifier en premier.
4. Valider sur matériel réel / VirGL (`qa/qemu-virgl.sh virgl`) : comparer les
   captures CPU et GL avec `probe-visuals.py`.

## Non fait (volontairement)
- Aucun `GlPainter` ni rendu GL des clients (panel, dock, Réglages) : ils
  exigeraient un contexte EGL par client (wayland-egl) — chantier à part.
- Aucune modification de `compositor/` pour le GL.
- Aucun test sur GPU matériel ni VirGL.