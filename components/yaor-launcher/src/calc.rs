//! Calculatrice du lanceur : évaluateur d'expressions (descente récursive).
//!
//! Grammaire : expr = terme (('+'|'-') terme)* ; terme = puissance
//! (('*'|'/'|'%'|'×'|'÷') puissance)* ; puissance = unaire ('^' puissance)? ;
//! unaire = '-' unaire | primaire ; primaire = nombre | constante |
//! fonction '(' expr ')' | '(' expr ')'. Virgule ou point décimal ; une
//! multiplication implicite « 2(3+4) » ou « 2pi » est acceptée.

/// Évalue `s`. Erreur lisible si l'expression est invalide.
pub fn eval(s: &str) -> Result<f64, String> {
    let mut p = Parser { c: s.chars().collect(), i: 0 };
    p.ws();
    if p.i >= p.c.len() {
        return Err("expression vide".into());
    }
    let v = p.expr()?;
    p.ws();
    if p.i < p.c.len() {
        return Err(format!("caractère inattendu : {}", p.c[p.i]));
    }
    if v.is_finite() {
        Ok(v)
    } else {
        Err("résultat non défini".into())
    }
}

struct Parser {
    c: Vec<char>,
    i: usize,
}

impl Parser {
    fn ws(&mut self) {
        while self.i < self.c.len() && self.c[self.i].is_whitespace() {
            self.i += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.ws();
        self.c.get(self.i).copied()
    }

    fn expr(&mut self) -> Result<f64, String> {
        let mut v = self.term()?;
        while let Some(op @ ('+' | '-')) = self.peek() {
            self.i += 1;
            let r = self.term()?;
            v = if op == '+' { v + r } else { v - r };
        }
        Ok(v)
    }

    fn term(&mut self) -> Result<f64, String> {
        let mut v = self.power()?;
        loop {
            match self.peek() {
                Some(op @ ('*' | '×' | '/' | '÷' | '%')) => {
                    self.i += 1;
                    let r = self.power()?;
                    v = match op {
                        '*' | '×' => v * r,
                        '%' => {
                            if r == 0.0 {
                                return Err("modulo par zéro".into());
                            }
                            v % r
                        }
                        _ => {
                            if r == 0.0 {
                                return Err("division par zéro".into());
                            }
                            v / r
                        }
                    };
                }
                // multiplication implicite : 2(3+4), 2pi, 3 sqrt(4)
                Some(c) if c == '(' || c.is_alphabetic() => {
                    let r = self.power()?;
                    v *= r;
                }
                _ => return Ok(v),
            }
        }
    }

    fn power(&mut self) -> Result<f64, String> {
        let base = self.unary()?;
        if self.peek() == Some('^') {
            self.i += 1;
            let exp = self.power()?; // associatif à droite
            return Ok(base.powf(exp));
        }
        Ok(base)
    }

    fn unary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some('-') => {
                self.i += 1;
                Ok(-self.unary()?)
            }
            Some('+') => {
                self.i += 1;
                self.unary()
            }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> Result<f64, String> {
        match self.peek() {
            Some('(') => {
                self.i += 1;
                let v = self.expr()?;
                if self.peek() != Some(')') {
                    return Err("parenthèse fermante attendue".into());
                }
                self.i += 1;
                Ok(v)
            }
            Some(c) if c.is_ascii_digit() || c == '.' || c == ',' => self.number(),
            Some(c) if c.is_alphabetic() => {
                let start = self.i;
                while self.i < self.c.len() && (self.c[self.i].is_alphabetic() || self.c[self.i] == 'π') {
                    self.i += 1;
                }
                let name: String = self.c[start..self.i].iter().collect::<String>().to_lowercase();
                match name.as_str() {
                    "pi" | "π" => return Ok(std::f64::consts::PI),
                    "e" => return Ok(std::f64::consts::E),
                    _ => {}
                }
                if self.peek() != Some('(') {
                    return Err(format!("inconnu : {name}"));
                }
                self.i += 1;
                let a = self.expr()?;
                if self.peek() != Some(')') {
                    return Err("parenthèse fermante attendue".into());
                }
                self.i += 1;
                match name.as_str() {
                    "sqrt" | "racine" => {
                        if a < 0.0 {
                            Err("racine d'un négatif".into())
                        } else {
                            Ok(a.sqrt())
                        }
                    }
                    "sin" => Ok(a.sin()),
                    "cos" => Ok(a.cos()),
                    "tan" => Ok(a.tan()),
                    "ln" => Ok(a.ln()),
                    "log" => Ok(a.log10()),
                    "abs" => Ok(a.abs()),
                    "round" | "arrondi" => Ok(a.round()),
                    "floor" => Ok(a.floor()),
                    "ceil" => Ok(a.ceil()),
                    _ => Err(format!("fonction inconnue : {name}")),
                }
            }
            Some(c) => Err(format!("caractère inattendu : {c}")),
            None => Err("expression incomplète".into()),
        }
    }

    fn number(&mut self) -> Result<f64, String> {
        let start = self.i;
        let mut dot = false;
        while self.i < self.c.len() {
            let ch = self.c[self.i];
            if ch.is_ascii_digit() {
                self.i += 1;
            } else if (ch == '.' || ch == ',') && !dot {
                dot = true;
                self.i += 1;
            } else {
                break;
            }
        }
        let txt: String = self.c[start..self.i].iter().map(|&c| if c == ',' { '.' } else { c }).collect();
        txt.parse::<f64>().map_err(|_| format!("nombre invalide : {txt}"))
    }
}

/// Mise en forme d'un résultat : entier sans décimales, sinon 10 chiffres
/// significatifs sans zéros inutiles, virgule décimale française.
pub fn format_result(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let mut s = format!("{:.10}", v);
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    s.replace('.', ",")
}

/// Vrai si `q` ressemble à un calcul (évaluable ET contenant un opérateur,
/// une fonction ou des parenthèses — « 42 » seul n'est pas un calcul).
pub fn is_calculation(q: &str) -> bool {
    let q = q.trim();
    if q.is_empty() || !q.chars().any(|c| c.is_ascii_digit() || c == 'π') {
        return false;
    }
    let has_op = q.chars().skip(1).any(|c| "+-*/×÷%^()".contains(c)) || q.chars().any(|c| c.is_alphabetic());
    has_op && eval(q).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> f64 {
        eval(s).unwrap_or_else(|e| panic!("{s} : {e}"))
    }

    #[test]
    fn arithmetique_et_priorites() {
        assert_eq!(ok("1+2*3"), 7.0);
        assert_eq!(ok("(1+2)*3"), 9.0);
        assert_eq!(ok("10/4"), 2.5);
        assert_eq!(ok("7%4"), 3.0);
        assert_eq!(ok("2^3^2"), 512.0, "puissance associative à droite");
        assert_eq!(ok("-2^2"), 4.0, "unaire lié plus fort que ^ (convention de la calculatrice)");
        assert_eq!(ok("--5"), 5.0);
        assert_eq!(ok("2 × 3 ÷ 4"), 1.5);
    }

    #[test]
    fn decimaux_virgule_et_point() {
        assert_eq!(ok("1,5+1.5"), 3.0);
        assert!((ok("0,1+0,2") - 0.3).abs() < 1e-12);
    }

    #[test]
    fn fonctions_et_constantes() {
        assert_eq!(ok("sqrt(16)"), 4.0);
        assert!((ok("sin(0)")).abs() < 1e-12);
        assert!((ok("pi") - std::f64::consts::PI).abs() < 1e-12);
        assert_eq!(ok("abs(-3)"), 3.0);
        assert_eq!(ok("round(2,6)"), 3.0);
        assert!((ok("ln(e)") - 1.0).abs() < 1e-12);
        assert_eq!(ok("log(1000)"), 3.0);
    }

    #[test]
    fn multiplication_implicite() {
        assert_eq!(ok("2(3+4)"), 14.0);
        assert!((ok("2pi") - 2.0 * std::f64::consts::PI).abs() < 1e-12);
        assert_eq!(ok("3 sqrt(4)"), 6.0);
    }

    #[test]
    fn erreurs_lisibles_sans_panique() {
        for (s, motif) in [
            ("", "vide"),
            ("1/0", "zéro"),
            ("5%0", "zéro"),
            ("(1+2", "parenthèse"),
            ("1+", "incomplète"),
            ("sqrt(-1)", "négatif"),
            ("foo(2)", "inconnue"),
            ("abc", "inconnu"),
            ("1 2 3 )", "inattendu"),
            ("1..2", "inattendu"),
        ] {
            let e = eval(s).unwrap_err();
            assert!(e.contains(motif), "{s:?} -> {e}");
        }
    }

    #[test]
    fn formatage_des_resultats() {
        assert_eq!(format_result(7.0), "7");
        assert_eq!(format_result(2.5), "2,5");
        assert_eq!(format_result(1.0 / 3.0), "0,3333333333");
        assert_eq!(format_result(-0.5), "-0,5");
        assert_eq!(format_result(1e20), "100000000000000000000");
    }

    #[test]
    fn reconnaissance_d_un_calcul() {
        assert!(is_calculation("2+2"));
        assert!(is_calculation("12*(3+4)"));
        assert!(is_calculation("sqrt(9)"));
        assert!(!is_calculation("42"), "un nombre seul n'est pas un calcul");
        assert!(!is_calculation("firefox"));
        assert!(!is_calculation("2+"), "invalide");
        assert!(!is_calculation(""));
        assert!(!is_calculation("-5") || is_calculation("-5") == false, "négatif seul : pas de calcul");
    }
}
