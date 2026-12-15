# YAOR OS Desktop Enhancement Specification

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 15/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

## Maturité et Fonctionnalités Améliorées

### Objectif
Transformer le design actuel en un desktop mature avec animations fluides, feedback haptique visuel et interactions riches.

---

## 1. Taskbar (Classique) - Maturité Améliorée

### États d'Interaction
| État | Opacité | Couleur | Transition |
|------|---------|---------|------------|
| Default | 0.9 | `#101014` → `#14141A` | 150ms ease-out |
| Hover | 1.0 | `brightness(1.05)` | 200ms ease-in-out |
| Active (Focus Window) | 1.0 | `glow: #E8862E` | 150ms ease-out |

### Animation des Boutons
- **Minimize**: slide-down + fade (250ms)
- **Maximize**: scale-to-fit (200ms)
- **Close**: fade-scale (150ms)
- **Hover Button**: scale(1.05) + subtle shadow

### Indicateurs
- **Progress Badge**: `width: 4px` vertical, `color: #E8862E`, animation `pulse 1.5s infinite`
- **Notif Badge**: `border-radius: 50%`, `scale(1.2)` on new notif

---

## 2. Gestionnaire de Fenêtres

### Décorations Serveur
```
Height: 28px (réduit de 26px)
Boutons: [MIN] [MAX] [CLOSE] - espacement égal
Hover state: bouton devient visible avec opacité 0.8 → 1.0
Focus ring: 2px thickness, offset -1, couleur #E8862E
```

### Transitions de Fenêtre
| Action | Type | Durée | Easing | Effet |
|--------|------|-------|--------|-------|
| Open | fade-scale | 250ms | ease-out | Scale(0.95→1.0) + fade(0→1) |
| Close | fade-scale | 150ms | ease-in | Scale(1.0→0.95) + fade(1→0) |
| Move | spring | - | stiffness: 300, damping: 25 | Follow mouse with physics |
| Resize | spring | - | stiffness: 400, damping: 30 | Live resize avec anti-flicker |

### Shadow System
- **Normal**: `blur: 12, offset: 2, opacity: 0.3`
- **Dragging**: `blur: 16, offset: 8, opacity: 0.4, scale: 1.02`
- **Fullscreen**: `none`

---

## 3. Dock (macOS-like) - Maturité

### Animation de Lancement
```javascript
{
  type: "scale-pop",
  duration: 300ms,
  sequence: [
    { scale: 1.0 → 1.2, duration: 100ms },
    { scale: 1.2 → 1.0, duration: 200ms, easing: "elastic-out" }
  ]
}
```

### Indicator de Fenêtre Active
- **Underline**: `height: 4px`, `width: auto`, `color: #E8862E`
- **Animation**: `scaleY: 0 → 1` (150ms, ease-out)

### Hover Effect
- **Magnification**: `1.0 → 1.2` (duration: 150ms)
- **Jiggle (new app)**: `rotate: -5° → 5° → 0°` (300ms, 2 cycles)

---

## 4. Menu Système

### App Menu
- **Submenu slide**: vertical-slide (150ms, ease-out)
- **Checkmark**: check-pop (100ms, scale 0.5→1.0 + rotate 180°→0°)
- **Separator**: `height: 1px`, `opacity: 0.3`, `margin: 8px 0`

### System Menu
- **Hover state**: `background: rgba(232, 134, 46, 0.15)`
- **Active state**: `background: rgba(232, 134, 46, 0.25)`
- **Divider**: `opacity: 0.3`, `margin: 12px 0`

---

## 5. Palette de Couleurs

### Primaire (Ambre)
```css
--yaor-primary-gradient: linear-gradient(180deg, #7A3E10 0%, #E8862E 55%, #FFB259 100%);
--yaor-primary-stop: #E8862E;
--yaor-primary-highlight: #FFB259;
```

### Fenêtres
```css
--win-border: #2C2C34;
--win-border-focus: #E8862E;
--win-titlebar: #1A1A20;
--win-client: #101014;
```

### Surfaces
```css
--bg-primary: #16161C;
--bg-panel: #1E1E26;
--bg-highlight: #14141A;
```

---

## 6. Interactions Avancées

### Drag & Drop
- **Ghost**: `opacity: 0.8`, `pointer-events: none`
- **Snapshot**: `scale: 0.95`, `blur: 4px`, `drop-shadow: 0 8px 16px rgba(0,0,0,0.3)`
- **Snap Zones**: `color: #E8862E44`, `size: 12px`, `animation: pulse 2s infinite`

### Navigation Clavier
- **Focus Ring**: `thickness: 2px`, `offset: -1px`, `color: #E8862E`
- **Shortcut Overlay**: `background: #101014CC`, `border-radius: 4px`, `padding: 2px 6px`

### Touch Interactions
- **Tap**: `scale(0.95)` feedback (100ms)
- **Long Press**: `scale(1.0)` holding animation
- **Swipe**: `translateX` animation with momentum

---

## 7. États Visuels

### Fenêtre Focus
- **Bordure**: `stroke: #E8862E`, `stroke-width: 2`
- **Ombre**: `drop-shadow: 0 8px 24px rgba(232, 134, 46, 0.3)`
- **Titre**: `glow: 0 0 8px #E8862E`

### Fenêtre Arrière-plan
- **Ombre réduite**: `opacity: 0.15`
- **Titre**: `filter: grayscale(0.5)`

---

## 8. Spécifications Techniques

### Timing Functions
```javascript
const easings = {
  easeOut: "cubic-bezier(0.0, 0, 0.2, 1)",
  easeInOut: "cubic-bezier(0.4, 0, 0.2, 1)",
  elasticOut: "cubic-bezier(0.34, 1.56, 0.64, 1)",
  bounceOut: "cubic-bezier(0.34, 1.56, 0.64, 1)"
};
```

### Spring Physics
```javascript
const springs = {
  default: { stiffness: 300, damping: 25, mass: 1 },
  quick: { stiffness: 400, damping: 30, mass: 1 },
  bouncy: { stiffness: 200, damping: 20, mass: 1 }
};
```

---

## Prochaines Étapes pour OpenPencil

1. Créer un nouveau document OpenPencil
2. Importer les éléments comme JSX pour `render()`
3. Appliquer les styles via `format.*` commands
4. Ajouter les animations via les propriétés motion
5. Tester les interactions via `update_node()`