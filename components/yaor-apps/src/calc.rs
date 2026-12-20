//! Calculatrice : évaluateur d'expressions (descente récursive) + clavier.

use yaor_app::{App, Key, KeyInput, Pointer, Reply, Sizes, BTN_LEFT};
use yaor_ui::text::Weight;
use yaor_ui::{Painter, Rect, Theme};

// ----------------------------- évaluateur ---------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Id(String),
    Op(char),
    LP,
    RP,
    Comma,
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < cs.len() {
        let c = cs[i];
        match c {
            ' ' | '\t' => i += 1,
            '0'..='9' | '.' | ',' => {
                let st = i;
                while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.' || cs[i] == ',') {
                    i += 1;
                }
                let t: String = cs[st..i].iter().map(|c| if *c == ',' { '.' } else { *c }).collect();
                out.push(Tok::Num(t.parse().map_err(|_| format!("nombre invalide « {t} »"))?));
            }
            '+' | '-' | '*' | '/' | '^' | '%' | '!' => {
                out.push(Tok::Op(c));
                i += 1;
            }
            '×' => {
                out.push(Tok::Op('*'));
                i += 1;
            }
            '÷' => {
                out.push(Tok::Op('/'));
                i += 1;
            }
            '−' => {
                out.push(Tok::Op('-'));
                i += 1;
            }
            '√' => {
                out.push(Tok::Id("sqrt".into()));
                i += 1;
            }
            'π' => {
                out.push(Tok::Id("pi".into()));
                i += 1;
            }
            '(' => {
                out.push(Tok::LP);
                i += 1;
            }
            ')' => {
                out.push(Tok::RP);
                i += 1;
            }
            ';' => {
                out.push(Tok::Comma);
                i += 1;
            }
            c if c.is_alphabetic() => {
                let st = i;
                while i < cs.len() && (cs[i].is_alphanumeric() || cs[i] == '_') {
                    i += 1;
                }
                out.push(Tok::Id(cs[st..i].iter().collect::<String>().to_lowercase()));
            }
            c => return Err(format!("caractère inattendu « {c} »")),
        }
    }
    Ok(out)
}

struct Parser {
    t: Vec<Tok>,
    i: usize,
    last: f64,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i)
    }
    fn expr(&mut self) -> Result<f64, String> {
        let mut v = self.term()?;
        while let Some(Tok::Op(c @ ('+' | '-'))) = self.peek().cloned() {
            self.i += 1;
            let r = self.term()?;
            v = if c == '+' { v + r } else { v - r };
        }
        Ok(v)
    }
    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.unary()?;
        loop {
            match self.peek().cloned() {
                Some(Tok::Op(c @ ('*' | '/' | '%'))) => {
                    self.i += 1;
                    let r = self.unary()?;
                    v = match c {
                        '*' => v * r,
                        '/' => {
                            if r == 0.0 {
                                return Err("division par zéro".into());
                            }
                            v / r
                        }
                        _ => {
                            if r == 0.0 {
                                return Err("modulo par zéro".into());
                            }
                            v % r
                        }
                    };
                }
                // multiplication implicite : 2(3+4), 2pi
                Some(Tok::LP) | Some(Tok::Id(_)) | Some(Tok::Num(_)) => {
                    let r = self.unary()?;
                    v *= r;
                }
                _ => break,
            }
        }
        Ok(v)
    }
    fn unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some(Tok::Op('-')) => {
                self.i += 1;
                Ok(-self.unary()?)
            }
            Some(Tok::Op('+')) => {
                self.i += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }
    fn power(&mut self) -> Result<f64, String> {
        let base = self.postfix()?;
        if let Some(Tok::Op('^')) = self.peek() {
            self.i += 1;
            let e = self.unary()?; // associatif à droite, accepte -n
            return Ok(base.powf(e));
        }
        Ok(base)
    }
    fn postfix(&mut self) -> Result<f64, String> {
        let mut v = self.atom()?;
        while let Some(Tok::Op('!')) = self.peek() {
            self.i += 1;
            if v < 0.0 || v.fract() != 0.0 || v > 170.0 {
                return Err("factorielle hors domaine".into());
            }
            v = (1..=v as u64).fold(1.0, |a, b| a * b as f64);
        }
        Ok(v)
    }
    fn atom(&mut self) -> Result<f64, String> {
        match self.peek().cloned() {
            Some(Tok::Num(n)) => {
                self.i += 1;
                Ok(n)
            }
            Some(Tok::LP) => {
                self.i += 1;
                let v = self.expr()?;
                match self.peek() {
                    Some(Tok::RP) => {
                        self.i += 1;
                        Ok(v)
                    }
                    _ => Err("parenthèse fermante manquante".into()),
                }
            }
            Some(Tok::Id(name)) => {
                self.i += 1;
                match name.as_str() {
                    "pi" => return Ok(std::f64::consts::PI),
                    "e" => return Ok(std::f64::consts::E),
                    "ans" => return Ok(self.last),
                    _ => {}
                }
                if !matches!(self.peek(), Some(Tok::LP)) {
                    return Err(format!("« {name} » inconnu"));
                }
                self.i += 1;
                let mut args = vec![self.expr()?];
                while let Some(Tok::Comma) = self.peek() {
                    self.i += 1;
                    args.push(self.expr()?);
                }
                if !matches!(self.peek(), Some(Tok::RP)) {
                    return Err("parenthèse fermante manquante".into());
                }
                self.i += 1;
                call(&name, &args)
            }
            Some(t) => Err(format!("inattendu : {t:?}")),
            None => Err("expression incomplète".into()),
        }
    }
}

fn call(name: &str, a: &[f64]) -> Result<f64, String> {
    let one = |f: fn(f64) -> f64| {
        if a.len() == 1 {
            Ok(f(a[0]))
        } else {
            Err(format!("{name} attend 1 argument"))
        }
    };
    match name {
        "sqrt" => {
            if a.first().is_some_and(|v| *v < 0.0) {
                Err("racine d'un négatif".into())
            } else {
                one(f64::sqrt)
            }
        }
        "sin" => one(|x| x.to_radians().sin()),
        "cos" => one(|x| x.to_radians().cos()),
        "tan" => one(|x| x.to_radians().tan()),
        "asin" => one(|x| x.asin().to_degrees()),
        "acos" => one(|x| x.acos().to_degrees()),
        "atan" => one(|x| x.atan().to_degrees()),
        "ln" => one(f64::ln),
        "log" => one(f64::log10),
        "exp" => one(f64::exp),
        "abs" => one(f64::abs),
        "floor" => one(f64::floor),
        "ceil" => one(f64::ceil),
        "round" => one(f64::round),
        "min" | "max" if a.len() >= 2 => Ok(a.iter().cloned().fold(
            a[0],
            if name == "min" { f64::min } else { f64::max },
        )),
        "pow" if a.len() == 2 => Ok(a[0].powf(a[1])),
        _ => Err(format!("fonction « {name} » inconnue ou arguments invalides")),
    }
}

/// Évalue une expression (angles en degrés, virgule ou point décimal).
pub fn eval(s: &str, last: f64) -> Result<f64, String> {
    let t = lex(s)?;
    if t.is_empty() {
        return Err("expression vide".into());
    }
    let mut p = Parser { t, i: 0, last };
    let v = p.expr()?;
    if p.i != p.t.len() {
        return Err("expression invalide".into());
    }
    if v.is_nan() || v.is_infinite() {
        return Err("résultat hors domaine".into());
    }
    Ok(v)
}

/// Format lisible : 12 chiffres significatifs, sans zéros inutiles,
/// virgule décimale, notation scientifique aux extrêmes.
pub fn format_num(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let a = v.abs();
    if !(1e-9..1e15).contains(&a) {
        let s = format!("{v:.9e}");
        let (m, e) = s.split_once('e').unwrap();
        let m = m.trim_end_matches('0').trim_end_matches('.');
        return format!("{m}e{e}").replace('.', ",");
    }
    let digits = 12 - (a.log10().floor() as i32 + 1).max(0);
    let s = format!("{:.*}", digits.clamp(0, 15) as usize, v);
    let s = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    s.replace('.', ",")
}

// ------------------------------- appli ------------------------------------

const KEYS: [[&str; 5]; 6] = [
    ["C", "(", ")", "⌫", "÷"],
    ["sin(", "7", "8", "9", "×"],
    ["cos(", "4", "5", "6", "−"],
    ["√(", "1", "2", "3", "+"],
    ["^", "0", ",", "ans", "="],
    ["π", "!", "%", "ln(", "log("],
];

pub struct Calc {
    pub expr: String,
    pub result: Option<Result<f64, String>>,
    pub last: f64,
    pub history: Vec<(String, f64)>,
}

impl Default for Calc {
    fn default() -> Self {
        Calc { expr: String::new(), result: None, last: 0.0, history: Vec::new() }
    }
}

impl Calc {
    pub fn press(&mut self, label: &str) -> Reply {
        match label {
            "C" => {
                self.expr.clear();
                self.result = None;
            }
            "⌫" => {
                self.expr.pop();
                self.live();
            }
            "=" => self.commit(),
            s => {
                if self.result.as_ref().is_some_and(|r| r.is_ok()) && self.expr.is_empty() {
                    // enchaîne sur le résultat si on tape un opérateur
                    if s.starts_with(|c: char| "+−×÷^%".contains(c)) {
                        self.expr = "ans".into();
                    }
                }
                self.expr.push_str(s);
                self.live();
            }
        }
        Reply { redraw: true, ..Default::default() }
    }

    /// Aperçu en direct sans erreur tant que l'expression est incomplète.
    fn live(&mut self) {
        // aperçu : on referme les parenthèses ouvertes
        let open = self.expr.matches('(').count().saturating_sub(self.expr.matches(')').count());
        let probe = format!("{}{}", self.expr, ")".repeat(open));
        self.result = if self.expr.is_empty() { None } else { eval(&probe, self.last).ok().map(Ok) };
    }

    fn commit(&mut self) {
        if self.expr.is_empty() {
            return;
        }
        match eval(&self.expr, self.last) {
            Ok(v) => {
                self.history.push((self.expr.clone(), v));
                if self.history.len() > 50 {
                    self.history.remove(0);
                }
                self.last = v;
                self.result = Some(Ok(v));
                self.expr.clear();
            }
            Err(e) => self.result = Some(Err(e)),
        }
    }

    fn grid(w: i32, h: i32) -> (i32, i32, i32, i32) {
        // (x0, y0, cell_w, cell_h)
        let top = 150;
        let cw = (w - 24) / 5;
        let ch = ((h - top - 12) / 6).max(30);
        (12, top, cw, ch)
    }
}

impl App for Calc {
    fn app_id(&self) -> &'static str {
        "yaor-calc"
    }
    fn title(&self) -> String {
        "Calculatrice".into()
    }
    fn sizes(&self) -> Sizes {
        Sizes { min: (300, 420), pref: (340, 520) }
    }

    fn paint(&mut self, p: &mut dyn Painter, th: &Theme, w: i32, h: i32) {
        // zone d'affichage
        p.fill_rrect(Rect { x: 12, y: 12, w: w - 24, h: 128 }, 14, th.surface_card);
        let (shown, color) = match &self.result {
            Some(Err(e)) => (e.clone(), th.danger),
            Some(Ok(v)) => (format_num(*v), th.text_fg),
            None => (String::new(), th.text_fg),
        };
        let expr = if self.expr.is_empty() {
            self.history.last().map(|(e, _)| e.clone()).unwrap_or_default()
        } else {
            self.expr.clone()
        };
        let mut e = expr;
        while p.text_width(&e, 18, Weight::Regular) > w - 52 && e.chars().count() > 1 {
            e.remove(0);
        }
        let ew = p.text_width(&e, 18, Weight::Regular);
        p.text(&e, w - 24 - ew, 28, 18, Weight::Regular, th.text_gray);
        let size = if shown.chars().count() > 14 { 22 } else { 34 };
        let shown = yaor_ui::fit_text(p, &shown, w - 52, size, Weight::Bold);
        let sw = p.text_width(&shown, size, Weight::Bold);
        p.text(&shown, w - 24 - sw, 84, size, Weight::Bold, color);

        let (x0, y0, cw, ch) = Calc::grid(w, h);
        for (r, row) in KEYS.iter().enumerate() {
            for (c, label) in row.iter().enumerate() {
                let rect = Rect { x: x0 + c as i32 * cw + 3, y: y0 + r as i32 * ch + 3, w: cw - 6, h: ch - 6 };
                let (bg, fg) = match *label {
                    "=" => (th.accent, th.panel_bg),
                    "C" => (th.danger, th.panel_bg),
                    "÷" | "×" | "−" | "+" | "^" => (th.surface_elevated, th.accent_light),
                    l if l.chars().all(|c| c.is_ascii_digit() || c == ',') => (th.surface_card, th.text_fg),
                    _ => (th.surface, th.text_gray),
                };
                crate::button(p, rect, label, bg, fg, 17);
            }
        }
    }

    fn pointer(&mut self, e: Pointer, w: i32, h: i32) -> Reply {
        if let Pointer::Press { x, y, button } = e {
            if button != BTN_LEFT {
                return Reply::none();
            }
            let (x0, y0, cw, ch) = Calc::grid(w, h);
            if x >= x0 && y >= y0 {
                let (c, r) = ((x - x0) / cw, (y - y0) / ch);
                if (0..5).contains(&c) && (0..6).contains(&r) {
                    return self.press(KEYS[r as usize][c as usize]);
                }
            }
        }
        Reply::none()
    }

    fn key(&mut self, k: KeyInput) -> Reply {
        if k.ctrl {
            return match k.key {
                Key::Char('c') => {
                    let t = match &self.result {
                        Some(Ok(v)) => format_num(*v),
                        _ => self.expr.clone(),
                    };
                    Reply { copy: Some(t), ..Default::default() }
                }
                Key::Char('v') => Reply { want_paste: true, ..Default::default() },
                Key::Char('q') => Reply { quit: true, ..Default::default() },
                _ => Reply::none(),
            };
        }
        match k.key {
            Key::Enter => self.press("="),
            Key::Backspace => self.press("⌫"),
            Key::Escape | Key::Delete => self.press("C"),
            Key::Char('*') => self.press("×"),
            Key::Char('/') => self.press("÷"),
            Key::Char('-') => self.press("−"),
            Key::Char('=') => self.press("="),
            Key::Char('.') => self.press(","),
            Key::Char(c) if !k.alt => {
                let mut b = [0u8; 4];
                self.press(c.encode_utf8(&mut b))
            }
            _ => Reply::none(),
        }
    }

    fn paste(&mut self, text: &str) -> Reply {
        for c in text.chars().filter(|c| !c.is_whitespace()) {
            self.expr.push(c);
        }
        self.live();
        Reply::redraw()
    }
}

pub fn main() -> std::process::ExitCode {
    yaor_app::run(Calc::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ev(s: &str) -> f64 {
        eval(s, 0.0).unwrap()
    }

    #[test]
    fn priorites_et_parentheses() {
        assert_eq!(ev("2+3*4"), 14.0);
        assert_eq!(ev("(2+3)*4"), 20.0);
        assert_eq!(ev("2^3^2"), 512.0);
        assert_eq!(ev("-2^2"), -4.0, "l'opposé porte sur la puissance");
        assert_eq!(ev("10-4-3"), 3.0);
        assert_eq!(ev("7%4"), 3.0);
    }

    #[test]
    fn virgule_symboles_et_multiplication_implicite() {
        assert_eq!(ev("1,5×2"), 3.0);
        assert_eq!(ev("6÷4"), 1.5);
        assert_eq!(ev("2(3+4)"), 14.0);
        assert!((ev("2π") - 2.0 * std::f64::consts::PI).abs() < 1e-12);
        assert_eq!(ev("√(16)"), 4.0);
    }

    #[test]
    fn fonctions_degres() {
        assert!((ev("sin(30)") - 0.5).abs() < 1e-12);
        assert!((ev("cos(60)") - 0.5).abs() < 1e-12);
        assert!((ev("atan(1)") - 45.0).abs() < 1e-9);
        assert_eq!(ev("max(1;5;3)"), 5.0);
        assert_eq!(ev("5!"), 120.0);
        assert!((ev("ln(e)") - 1.0).abs() < 1e-12);
        assert_eq!(ev("log(1000)"), 3.0);
    }

    #[test]
    fn erreurs_claires() {
        assert!(eval("1/0", 0.0).unwrap_err().contains("zéro"));
        assert!(eval("(1+2", 0.0).is_err());
        assert!(eval("sqrt(-1)", 0.0).is_err());
        assert!(eval("2+", 0.0).is_err());
        assert!(eval("foo", 0.0).is_err());
        assert!(eval("", 0.0).is_err());
        assert!(eval("1 2 )", 0.0).is_err());
        assert!(eval("(-1)!", 0.0).is_err());
        assert!(eval("10^999", 0.0).is_err(), "infini refusé");
    }

    #[test]
    fn formatage() {
        assert_eq!(format_num(0.1 + 0.2), "0,3");
        assert_eq!(format_num(1.0 / 3.0), "0,333333333333");
        assert_eq!(format_num(1234.5), "1234,5");
        assert_eq!(format_num(-8.0), "-8");
        assert_eq!(format_num(1e20), "1e20");
        assert_eq!(format_num(1.5e-12), "1,5e-12");
    }

    #[test]
    fn saisie_resultat_et_ans() {
        let mut c = Calc::default();
        for k in ["2", "+", "3", "="] {
            c.press(k);
        }
        assert_eq!(c.result, Some(Ok(5.0)));
        c.press("×");
        assert_eq!(c.expr, "ans×");
        c.press("4");
        c.press("=");
        assert_eq!(c.last, 20.0);
        assert_eq!(c.history.len(), 2);
    }

    #[test]
    fn apercu_ferme_les_parentheses() {
        let mut c = Calc::default();
        for k in ["√(", "1", "6"] {
            c.press(k);
        }
        assert_eq!(c.result, Some(Ok(4.0)));
    }

    #[test]
    fn clavier_physique() {
        let mut c = Calc::default();
        for ch in "12*3".chars() {
            c.key(KeyInput::plain(Key::Char(ch)));
        }
        c.key(KeyInput::plain(Key::Enter));
        assert_eq!(c.last, 36.0);
        let r = c.key(KeyInput::ctrl('c'));
        assert_eq!(r.copy.as_deref(), Some("36"));
        c.key(KeyInput::plain(Key::Backspace));
        c.paste("1 + 1");
        assert_eq!(c.expr, "1+1");
    }

    #[test]
    fn hit_test_clavier_ecran() {
        let mut c = Calc::default();
        let (x0, y0, cw, ch) = Calc::grid(340, 520);
        // touche « 7 » : ligne 1, colonne 1
        c.pointer(Pointer::Press { x: x0 + cw + 5, y: y0 + ch + 5, button: BTN_LEFT }, 340, 520);
        assert_eq!(c.expr, "7");
    }
}
