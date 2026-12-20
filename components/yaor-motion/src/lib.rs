//! Mouvement et cadence (voir `Cargo.toml`).
//!
//! * [`Spring`] : ressort amorti 1D, **intégré analytiquement** — le résultat
//!   ne dépend pas du pas de temps (60, 144 ou 33 ms donnent la même
//!   trajectoire), et la vitesse est conservée quand on change de cible en
//!   plein vol (animation interruptible, sans à-coup).
//! * [`Slide`] : décalage 2D d'une fenêtre qui rejoint sa nouvelle position
//!   (re-tuilage, échange maître/pile, maximisation…).
//! * [`FramePacer`] : mesure le temps de frame, détecte les saccades et
//!   recommande un niveau de qualité, avec hystérésis (pas de clignotement).
//! * [`ease`] : courbes d'accélération partagées.

pub mod gesture;

pub mod ease {
    //! Courbes 0..1 → 0..1, bornées (jamais de NaN ni de dépassement).
    fn c(t: f32) -> f32 {
        if t.is_nan() { 1.0 } else { t.clamp(0.0, 1.0) }
    }
    pub fn linear(t: f32) -> f32 {
        c(t)
    }
    /// Démarre vite, finit doucement (ouverture).
    pub fn cubic_out(t: f32) -> f32 {
        1.0 - (1.0 - c(t)).powi(3)
    }
    /// Démarre doucement, finit vite (fermeture).
    pub fn cubic_in(t: f32) -> f32 {
        c(t).powi(3)
    }
    /// Symétrique (changement d'espace de travail).
    pub fn cubic_in_out(t: f32) -> f32 {
        let t = c(t);
        if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
    }
}

/// Réglages d'un ressort : raideur (rad²/s²), amortissement, masse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringParams {
    pub stiffness: f64,
    pub damping: f64,
    pub mass: f64,
}

impl SpringParams {
    /// Ressort défini par ses grandeurs perceptibles : durée approximative
    /// de stabilisation (s) et rebond (0 = aucun, 0.3 = léger).
    pub fn from_response(settle_s: f64, bounce: f64) -> SpringParams {
        let settle = settle_s.clamp(0.05, 5.0);
        let zeta = (1.0 - bounce.clamp(0.0, 0.9)).clamp(0.1, 1.0);
        // Stabilisation à ~2 % : ζ·ω0·t ≈ 6 (amorti critique : (1+6)e⁻⁶ ≈ 1,7 %).
        let w0 = 6.0 / (zeta * settle);
        SpringParams { stiffness: w0 * w0, damping: 2.0 * zeta * w0, mass: 1.0 }
    }
    /// Glissement de fenêtre : posé en ~220 ms, sans rebond (sobre).
    pub const WINDOW: SpringParams = SpringParams { stiffness: 744.0, damping: 54.55, mass: 1.0 };

    fn omega0(&self) -> f64 {
        (self.stiffness / self.mass).sqrt()
    }
    fn zeta(&self) -> f64 {
        self.damping / (2.0 * (self.stiffness * self.mass).sqrt())
    }
}

/// Ressort 1D : position/vitesse relatives à une cible.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    pub pos: f64,
    pub vel: f64,
}

impl Spring {
    pub fn at(pos: f64) -> Spring {
        Spring { pos, vel: 0.0 }
    }

    /// Avance de `dt` secondes vers `target` (solution exacte).
    pub fn step(&mut self, target: f64, dt: f64, p: &SpringParams) {
        if !(dt > 0.0) || !dt.is_finite() {
            return;
        }
        let x0 = self.pos - target;
        let v0 = self.vel;
        let (w0, z) = (p.omega0(), p.zeta());
        let (x, v);
        if z < 1.0 - 1e-6 {
            let wd = w0 * (1.0 - z * z).sqrt();
            let e = (-z * w0 * dt).exp();
            let (s, c) = (wd * dt).sin_cos();
            let b = (v0 + z * w0 * x0) / wd;
            x = e * (x0 * c + b * s);
            v = e * (-z * w0 * (x0 * c + b * s) + (-x0 * wd * s + b * wd * c));
        } else if z <= 1.0 + 1e-6 {
            let e = (-w0 * dt).exp();
            let b = v0 + w0 * x0;
            x = e * (x0 + b * dt);
            v = e * (b - w0 * (x0 + b * dt));
        } else {
            let s = (z * z - 1.0).sqrt();
            let (r1, r2) = (-w0 * (z - s), -w0 * (z + s));
            let c2 = (v0 - r1 * x0) / (r2 - r1);
            let c1 = x0 - c2;
            let (e1, e2) = ((r1 * dt).exp(), (r2 * dt).exp());
            x = c1 * e1 + c2 * e2;
            v = c1 * r1 * e1 + c2 * r2 * e2;
        }
        self.pos = target + x;
        self.vel = v;
    }

    /// Posé : écart et vitesse sous le seuil (inutile de redessiner).
    pub fn settled(&self, target: f64, eps: f64) -> bool {
        (self.pos - target).abs() < eps && self.vel.abs() < eps * 8.0
    }
}

/// Glissement 2D d'une fenêtre vers sa position logique.
///
/// On ne stocke que le **décalage visuel** par rapport à la position réelle :
/// `offset()` s'ajoute à l'emplacement de rendu. Une fenêtre qui n'a pas
/// bougé a un décalage nul — coût zéro.
#[derive(Debug, Clone, PartialEq)]
pub struct Slide {
    x: Spring,
    y: Spring,
    last: Option<(i32, i32)>,
    active: bool,
}

impl Default for Slide {
    fn default() -> Self {
        Slide { x: Spring::at(0.0), y: Spring::at(0.0), last: None, active: false }
    }
}

impl Slide {
    /// Déplacements plus petits que ceci (px) : pas d'animation (arrondis,
    /// ajustements de bordure) — seuls les vrais sauts glissent.
    pub const MIN_JUMP: i32 = 24;

    /// Annonce la position réelle de cette image. Si elle a sauté, le
    /// décalage visuel est recalé pour que la fenêtre **reste où elle
    /// était** à l'écran, puis glisse (la vitesse en cours est conservée).
    pub fn retarget(&mut self, loc: (i32, i32)) {
        if let Some(prev) = self.last {
            let (dx, dy) = (prev.0 - loc.0, prev.1 - loc.1);
            if dx.abs().max(dy.abs()) >= Self::MIN_JUMP {
                self.x.pos += dx as f64;
                self.y.pos += dy as f64;
                self.active = true;
            }
        }
        self.last = Some(loc);
    }

    /// Décale visuellement la fenêtre de `(dx, dy)` px par rapport à sa
    /// position réelle, puis la laisse glisser vers elle (entrée d'un espace
    /// de travail : les fenêtres arrivent du côté d'où l'on vient).
    pub fn kick(&mut self, dx: i32, dy: i32) {
        self.x.pos += dx as f64;
        self.y.pos += dy as f64;
        self.active = dx != 0 || dy != 0 || self.active;
    }

    /// Interrompt tout glissement (déplacement à la souris, redim.) : la
    /// fenêtre colle immédiatement à sa position réelle.
    pub fn cancel(&mut self) {
        self.x = Spring::at(0.0);
        self.y = Spring::at(0.0);
        self.active = false;
        self.last = None;
    }

    /// Avance de `dt` secondes ; renvoie le décalage visuel (px) à ajouter.
    pub fn advance(&mut self, dt: f64, p: &SpringParams) -> (i32, i32) {
        if !self.active {
            return (0, 0);
        }
        self.x.step(0.0, dt, p);
        self.y.step(0.0, dt, p);
        if self.x.settled(0.0, 0.4) && self.y.settled(0.0, 0.4) {
            self.x = Spring::at(0.0);
            self.y = Spring::at(0.0);
            self.active = false;
            return (0, 0);
        }
        (self.x.pos.round() as i32, self.y.pos.round() as i32)
    }

    /// Faut-il redessiner une frame de plus ?
    pub fn active(&self) -> bool {
        self.active
    }
}

/// Niveau de qualité recommandé (du plus riche au plus économe).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quality {
    /// Tout : animations, verre, ombres.
    Full,
    /// Animations raccourcies, flou réduit.
    Reduced,
    /// Rien de décoratif : priorité à la réactivité.
    Minimal,
}

impl Quality {
    /// Multiplicateur de la durée des animations.
    pub fn anim_scale(self) -> f32 {
        match self {
            Quality::Full => 1.0,
            Quality::Reduced => 0.6,
            Quality::Minimal => 0.0,
        }
    }
    /// Multiplicateur du rayon de flou.
    pub fn blur_scale(self) -> f32 {
        match self {
            Quality::Full => 1.0,
            Quality::Reduced => 0.5,
            Quality::Minimal => 0.0,
        }
    }
}

/// Régulateur de cadence.
///
/// `record(frame_ms)` à chaque image rendue. Une image est « ratée » au-delà
/// de 1,5 × le budget (1000/Hz). La qualité baisse quand ≥ 4 des 12 dernières
/// images sont ratées, et ne remonte qu'après 180 images consécutives sous
/// 85 % du budget : pas de va-et-vient.
#[derive(Debug, Clone)]
pub struct FramePacer {
    budget_ms: f64,
    window: u16,
    ema_ms: f64,
    calm: u32,
    quality: Quality,
    frames: u64,
    missed: u64,
}

impl FramePacer {
    pub fn new(refresh_hz: f64) -> FramePacer {
        let mut p = FramePacer {
            budget_ms: 16.667,
            window: 0,
            ema_ms: 0.0,
            calm: 0,
            quality: Quality::Full,
            frames: 0,
            missed: 0,
        };
        p.set_refresh(refresh_hz);
        p
    }

    /// Fréquence de l'écran (change quand on branche un autre moniteur).
    pub fn set_refresh(&mut self, hz: f64) {
        self.budget_ms = if hz.is_finite() && hz >= 24.0 { 1000.0 / hz.min(500.0) } else { 16.667 };
    }

    pub fn budget_ms(&self) -> f64 {
        self.budget_ms
    }

    /// Enregistre le temps de rendu d'une image (ms). Renvoie `Some(q)` si
    /// le niveau recommandé vient de changer.
    pub fn record(&mut self, frame_ms: f64) -> Option<Quality> {
        if !frame_ms.is_finite() || frame_ms < 0.0 {
            return None;
        }
        self.frames += 1;
        self.ema_ms = if self.frames == 1 { frame_ms } else { self.ema_ms * 0.9 + frame_ms * 0.1 };
        let miss = frame_ms > self.budget_ms * 1.5;
        self.window = (self.window << 1) | miss as u16;
        self.window &= 0x0FFF;
        if miss {
            self.missed += 1;
        }
        if frame_ms < self.budget_ms * 0.85 {
            self.calm += 1;
        } else {
            self.calm = 0;
        }
        let before = self.quality;
        if self.window.count_ones() >= 4 {
            self.quality = match self.quality {
                Quality::Full => Quality::Reduced,
                _ => Quality::Minimal,
            };
            self.window = 0; // laisse le temps de constater l'effet
            self.calm = 0;
        } else if self.calm >= 180 && self.quality != Quality::Full {
            self.quality = match self.quality {
                Quality::Minimal => Quality::Reduced,
                _ => Quality::Full,
            };
            self.calm = 0;
        }
        (self.quality != before).then_some(self.quality)
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }
    /// Temps de frame lissé (ms).
    pub fn ema_ms(&self) -> f64 {
        self.ema_ms
    }
    /// (images rendues, images ratées) depuis le début.
    pub fn counters(&self) -> (u64, u64) {
        (self.frames, self.missed)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn kick_fait_glisser_vers_la_position_reelle() {
        let mut sl = Slide::default();
        sl.retarget((100, 100));
        sl.kick(400, 0);
        assert!(sl.active());
        let (x0, _) = sl.advance(0.016, &SpringParams::WINDOW);
        assert!(x0 > 0 && x0 < 400, "en route : {x0}");
        let mut last = x0;
        for _ in 0..60 {
            last = sl.advance(0.016, &SpringParams::WINDOW).0;
        }
        assert_eq!(last, 0);
        assert!(!sl.active(), "posé");
        let mut z = Slide::default();
        z.kick(0, 0);
        assert!(!z.active());
    }

    use super::*;

    const P: SpringParams = SpringParams::WINDOW;

    fn run(mut s: Spring, target: f64, dt: f64, secs: f64) -> Spring {
        let n = (secs / dt).round() as usize;
        for _ in 0..n {
            s.step(target, dt, &P);
        }
        s
    }

    #[test]
    fn le_ressort_converge_vers_la_cible() {
        let s = run(Spring::at(300.0), 0.0, 1.0 / 60.0, 1.0);
        assert!(s.pos.abs() < 0.5 && s.vel.abs() < 5.0, "{s:?}");
    }

    #[test]
    fn independant_de_la_frequence_d_image() {
        let a = run(Spring::at(200.0), 0.0, 1.0 / 30.0, 0.3);
        let b = run(Spring::at(200.0), 0.0, 1.0 / 240.0, 0.3);
        assert!((a.pos - b.pos).abs() < 1e-6, "{} vs {}", a.pos, b.pos);
        assert!((a.vel - b.vel).abs() < 1e-4);
    }

    #[test]
    fn les_trois_regimes_sont_stables_et_convergent() {
        for (damping, name) in [(30.0, "sous-amorti"), (2.0 * 1000f64.sqrt(), "critique"), (200.0, "sur-amorti")] {
            let p = SpringParams { stiffness: 1000.0, damping, mass: 1.0 };
            let mut s = Spring { pos: 100.0, vel: -50.0 };
            for _ in 0..600 {
                s.step(0.0, 1.0 / 60.0, &p);
                assert!(s.pos.is_finite() && s.vel.is_finite(), "{name}");
            }
            assert!(s.pos.abs() < 1e-3, "{name} : {}", s.pos);
        }
    }

    #[test]
    fn sans_rebond_ne_depasse_pas_la_cible() {
        let mut s = Spring::at(100.0);
        for _ in 0..300 {
            s.step(0.0, 1.0 / 120.0, &P);
            assert!(s.pos > -0.01, "dépassement : {}", s.pos);
        }
    }

    #[test]
    fn from_response_produit_un_ressort_qui_se_pose_a_temps() {
        let p = SpringParams::from_response(0.3, 0.0);
        let mut s = Spring::at(100.0);
        for _ in 0..(0.3 * 240.0) as usize {
            s.step(0.0, 1.0 / 240.0, &p);
        }
        assert!(s.pos.abs() < 3.0, "à 0,3 s : {}", s.pos);
        let bouncy = SpringParams::from_response(0.5, 0.5);
        let mut s = Spring::at(100.0);
        let mut min = 0.0f64;
        for _ in 0..240 {
            s.step(0.0, 1.0 / 240.0, &bouncy);
            min = min.min(s.pos);
        }
        assert!(min < -1.0, "un rebond est attendu");
    }

    #[test]
    fn fenetre_se_pose_en_environ_220_ms() {
        let mut s = Spring::at(400.0);
        let mut t = 0.0;
        while !s.settled(0.0, 0.4) && t < 2.0 {
            s.step(0.0, 1.0 / 240.0, &P);
            t += 1.0 / 240.0;
        }
        assert!((0.15..0.40).contains(&t), "posé en {t:.3} s");
    }

    #[test]
    fn pas_de_temps_invalide_est_ignore() {
        let mut s = Spring::at(10.0);
        for dt in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            s.step(0.0, dt, &P);
        }
        assert_eq!(s, Spring::at(10.0));
    }

    #[test]
    fn slide_garde_la_fenetre_a_l_ecran_puis_la_ramene() {
        let mut sl = Slide::default();
        sl.retarget((100, 100));
        assert_eq!(sl.advance(0.016, &P), (0, 0), "première image : rien");
        sl.retarget((500, 100)); // saut de +400 px
        let (ox, oy) = sl.advance(1e-9, &P);
        assert!((ox + 400).abs() <= 1 && oy == 0, "reste à l'ancienne place : {ox}");
        let mut last = ox;
        for _ in 0..120 {
            let (x, _) = sl.advance(1.0 / 120.0, &P);
            assert!(x >= last, "monotone vers 0");
            last = x;
        }
        assert_eq!(sl.advance(1.0 / 120.0, &P), (0, 0));
        assert!(!sl.active(), "plus de frames à planifier");
    }

    #[test]
    fn petits_deplacements_n_animent_pas() {
        let mut sl = Slide::default();
        sl.retarget((10, 10));
        sl.retarget((20, 15));
        assert!(!sl.active());
        assert_eq!(sl.advance(0.016, &P), (0, 0));
    }

    #[test]
    fn interruption_conserve_la_vitesse_sans_saut_visuel() {
        let mut sl = Slide::default();
        sl.retarget((0, 0));
        sl.retarget((600, 0));
        for _ in 0..6 {
            sl.advance(1.0 / 120.0, &P);
        }
        let visuel_avant = 600 + sl.advance(1e-9, &P).0; // position à l'écran
        sl.retarget((100, 0)); // nouvelle cible en plein vol
        let visuel_apres = 100 + sl.advance(1e-9, &P).0;
        assert!((visuel_avant - visuel_apres).abs() <= 1, "{visuel_avant} vs {visuel_apres}");
    }

    #[test]
    fn cancel_colle_a_la_position_reelle() {
        let mut sl = Slide::default();
        sl.retarget((0, 0));
        sl.retarget((500, 500));
        assert!(sl.active());
        sl.cancel();
        assert_eq!(sl.advance(0.016, &P), (0, 0));
        sl.retarget((900, 900)); // après cancel, la 1re annonce ne saute pas
        assert!(!sl.active());
    }

    #[test]
    fn easings_bornes() {
        for f in [ease::linear, ease::cubic_out, ease::cubic_in, ease::cubic_in_out] {
            assert_eq!(f(-3.0), 0.0);
            assert_eq!(f(9.0), 1.0);
            assert_eq!(f(f32::NAN), 1.0);
            let mut prev = 0.0;
            for i in 0..=100 {
                let v = f(i as f32 / 100.0);
                assert!(v >= prev - 1e-6);
                prev = v;
            }
        }
    }

    #[test]
    fn pacer_stable_reste_en_qualite_pleine() {
        let mut p = FramePacer::new(60.0);
        for _ in 0..1000 {
            assert_eq!(p.record(8.0), None);
        }
        assert_eq!(p.quality(), Quality::Full);
        assert_eq!(p.counters(), (1000, 0));
        assert!((p.ema_ms() - 8.0).abs() < 0.1);
    }

    #[test]
    fn pacer_degrade_puis_remonte_avec_hysteresis() {
        let mut p = FramePacer::new(60.0);
        let mut changes = vec![];
        for i in 0..40 {
            if let Some(q) = p.record(if i % 2 == 0 { 40.0 } else { 10.0 }) {
                changes.push(q);
            }
        }
        assert_eq!(changes.first(), Some(&Quality::Reduced));
        assert!(p.quality() >= Quality::Reduced);
        // Retour au calme : ne remonte pas avant 180 images fluides.
        for _ in 0..150 {
            assert_eq!(p.record(5.0), None);
        }
        let q = p.quality();
        assert!(q != Quality::Full);
        let mut up = None;
        for _ in 0..400 {
            up = p.record(5.0).or(up);
        }
        assert_eq!(p.quality(), Quality::Full, "remonte par paliers (dernier : {up:?})");
    }

    #[test]
    fn pacer_s_adapte_a_la_frequence_et_rejette_les_mesures_invalides() {
        let mut p = FramePacer::new(144.0);
        assert!((p.budget_ms() - 6.944).abs() < 0.01);
        p.set_refresh(f64::NAN);
        assert!((p.budget_ms() - 16.667).abs() < 0.01);
        p.set_refresh(0.0);
        assert!((p.budget_ms() - 16.667).abs() < 0.01);
        assert_eq!(p.record(f64::NAN), None);
        assert_eq!(p.record(-1.0), None);
        assert_eq!(p.counters().0, 0);
    }

    #[test]
    fn echelles_de_qualite() {
        assert_eq!(Quality::Full.anim_scale(), 1.0);
        assert_eq!(Quality::Minimal.anim_scale(), 0.0);
        assert!(Quality::Reduced.blur_scale() < 1.0);
    }
}
