//! Gestes multi-doigts du pavé tactile : machine à états pure.
//!
//! Le compositor alimente `begin` / `update` / `end` avec les évènements
//! libinput (`GestureSwipe*`) et applique l'action renvoyée à `end`.
//! Trois ou quatre doigts : horizontal = changer d'espace de travail,
//! haut = vue d'ensemble, bas = retour au bureau.

/// Distance cumulée (px logiques) au-delà de laquelle un geste compte.
pub const TRIGGER_PX: f64 = 90.0;
/// Rapport minimal entre l'axe dominant et l'autre (évite les diagonales).
pub const AXIS_RATIO: f64 = 1.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swipe {
    /// Doigts vers la gauche : espace suivant.
    WorkspaceNext,
    /// Doigts vers la droite : espace précédent.
    WorkspacePrev,
    /// Doigts vers le haut : vue d'ensemble.
    Overview,
    /// Doigts vers le bas : ferme la vue d'ensemble / retour.
    Back,
}

#[derive(Debug, Default)]
pub struct SwipeTracker {
    fingers: u32,
    dx: f64,
    dy: f64,
    active: bool,
}

impl SwipeTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin(&mut self, fingers: u32) {
        self.fingers = fingers;
        self.dx = 0.0;
        self.dy = 0.0;
        self.active = (3..=4).contains(&fingers);
    }

    /// Un geste suivi est en cours (le compositor peut animer en direct).
    pub fn active(&self) -> bool {
        self.active
    }

    /// Progression horizontale signée (−1..1 de la distance de déclenchement),
    /// pour l'animation de glisser-déposer des espaces.
    pub fn progress_x(&self) -> f64 {
        if self.active { (self.dx / (TRIGGER_PX * 2.0)).clamp(-1.0, 1.0) } else { 0.0 }
    }

    pub fn update(&mut self, dx: f64, dy: f64) {
        if self.active && dx.is_finite() && dy.is_finite() {
            self.dx += dx;
            self.dy += dy;
        }
    }

    /// Fin du geste : l'action reconnue, `None` si annulé / trop court / diagonal.
    pub fn end(&mut self, cancelled: bool) -> Option<Swipe> {
        let (dx, dy, was) = (self.dx, self.dy, self.active);
        *self = SwipeTracker::default();
        if cancelled || !was {
            return None;
        }
        let (ax, ay) = (dx.abs(), dy.abs());
        if ax >= TRIGGER_PX && ax >= ay * AXIS_RATIO {
            return Some(if dx < 0.0 { Swipe::WorkspaceNext } else { Swipe::WorkspacePrev });
        }
        if ay >= TRIGGER_PX && ay >= ax * AXIS_RATIO {
            return Some(if dy < 0.0 { Swipe::Overview } else { Swipe::Back });
        }
        None
    }
}

/// Espace cible d'un balayage horizontal, sans rebouclage (un geste de trop
/// au bord ne fait rien — comme GNOME/macOS).
pub fn target_workspace(current: usize, count: usize, s: Swipe) -> Option<usize> {
    match s {
        Swipe::WorkspaceNext if current + 1 < count => Some(current + 1),
        Swipe::WorkspacePrev if current > 0 => Some(current - 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swipe(fingers: u32, steps: &[(f64, f64)], cancelled: bool) -> Option<Swipe> {
        let mut t = SwipeTracker::new();
        t.begin(fingers);
        for (dx, dy) in steps {
            t.update(*dx, *dy);
        }
        t.end(cancelled)
    }

    #[test]
    fn horizontal_et_vertical() {
        assert_eq!(swipe(3, &[(-40.0, 2.0), (-60.0, -3.0)], false), Some(Swipe::WorkspaceNext));
        assert_eq!(swipe(4, &[(120.0, 10.0)], false), Some(Swipe::WorkspacePrev));
        assert_eq!(swipe(3, &[(5.0, -50.0), (0.0, -60.0)], false), Some(Swipe::Overview));
        assert_eq!(swipe(3, &[(0.0, 130.0)], false), Some(Swipe::Back));
    }

    #[test]
    fn rejette_court_diagonal_annule_et_mauvais_nombre_de_doigts() {
        assert_eq!(swipe(3, &[(-50.0, 0.0)], false), None, "trop court");
        assert_eq!(swipe(3, &[(-100.0, -90.0)], false), None, "diagonale");
        assert_eq!(swipe(3, &[(-200.0, 0.0)], true), None, "annulé");
        assert_eq!(swipe(2, &[(-200.0, 0.0)], false), None, "2 doigts = défilement");
        assert_eq!(swipe(5, &[(-200.0, 0.0)], false), None);
    }

    #[test]
    fn etat_remis_a_zero_entre_deux_gestes() {
        let mut t = SwipeTracker::new();
        t.begin(3);
        t.update(-200.0, 0.0);
        assert_eq!(t.end(false), Some(Swipe::WorkspaceNext));
        assert!(!t.active());
        assert_eq!(t.end(false), None, "fin sans début");
        t.begin(3);
        t.update(-30.0, 0.0);
        assert_eq!(t.end(false), None, "ne cumule pas avec le geste précédent");
    }

    #[test]
    fn valeurs_non_finies_ignorees_et_progression_bornee() {
        let mut t = SwipeTracker::new();
        t.begin(3);
        t.update(f64::NAN, 5.0);
        t.update(f64::INFINITY, 0.0);
        assert_eq!(t.progress_x(), 0.0);
        t.update(1000.0, 0.0);
        assert_eq!(t.progress_x(), 1.0);
        t.update(-5000.0, 0.0);
        assert_eq!(t.progress_x(), -1.0);
    }

    #[test]
    fn bords_sans_rebouclage() {
        assert_eq!(target_workspace(0, 5, Swipe::WorkspacePrev), None);
        assert_eq!(target_workspace(4, 5, Swipe::WorkspaceNext), None);
        assert_eq!(target_workspace(1, 5, Swipe::WorkspaceNext), Some(2));
        assert_eq!(target_workspace(1, 5, Swipe::WorkspacePrev), Some(0));
        assert_eq!(target_workspace(1, 5, Swipe::Overview), None);
    }
}
