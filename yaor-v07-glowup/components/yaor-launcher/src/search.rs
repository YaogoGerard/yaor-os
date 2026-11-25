//! Recherche floue insensible à la casse et aux accents.

/// Minuscule sans accents (français) pour comparer « Éditeur » et « editeur ».
pub fn normalize(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' | 'õ' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'ÿ' => 'y',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Score de `name` pour la requête `q` (0 = pas de correspondance).
/// exact 1000 · préfixe 800 · début de mot 600 · sous-chaîne 400 ·
/// sous-suite 100..300 (plus serrée = mieux).
pub fn score(q: &str, name: &str) -> u32 {
    let q = normalize(q.trim());
    let n = normalize(name);
    if q.is_empty() {
        return 1;
    }
    if n == q {
        return 1000;
    }
    if n.starts_with(&q) {
        return 800;
    }
    if n.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) {
        return 600;
    }
    if n.contains(&q) {
        return 400;
    }
    // sous-suite : chaque lettre de q apparaît dans l'ordre
    let nc: Vec<char> = n.chars().collect();
    let mut pos = 0usize;
    let mut first = None;
    let mut last = 0usize;
    for qc in q.chars().filter(|c| !c.is_whitespace()) {
        match nc[pos..].iter().position(|&c| c == qc) {
            Some(off) => {
                let at = pos + off;
                first.get_or_insert(at);
                last = at;
                pos = at + 1;
            }
            None => return 0,
        }
    }
    let span = last + 1 - first.unwrap_or(0);
    let slack = span.saturating_sub(q.chars().filter(|c| !c.is_whitespace()).count());
    300u32.saturating_sub(slack as u32 * 20).max(100)
}

/// Indices classés par score décroissant puis ordre alphabétique ; les
/// scores nuls sont écartés.
pub fn rank<'a>(q: &str, names: impl Iterator<Item = &'a str>) -> Vec<(usize, u32)> {
    let mut v: Vec<(usize, u32, String)> =
        names.enumerate().map(|(i, n)| (i, score(q, n), normalize(n))).filter(|(_, s, _)| *s > 0).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
    v.into_iter().map(|(i, s, _)| (i, s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_et_casse_ignores() {
        assert_eq!(normalize("Éditeur de Texte ÇÀ"), "editeur de texte ca");
        assert_eq!(score("editeur", "Éditeur"), 1000);
        assert_eq!(score("EDI", "Éditeur"), 800);
    }

    #[test]
    fn echelle_de_scores() {
        assert_eq!(score("term", "Terminal"), 800);
        assert_eq!(score("ctrl", "Centre de contrôle"), 100.max(score("ctrl", "Centre de contrôle")));
        assert_eq!(score("cont", "Centre de contrôle"), 600, "début d'un mot");
        assert_eq!(score("ntre", "Centre de contrôle"), 400, "sous-chaîne");
        assert!(score("cdc", "Centre de contrôle") >= 100, "sous-suite");
        assert_eq!(score("zzz", "Terminal"), 0);
        assert_eq!(score("", "Terminal"), 1, "requête vide : tout passe");
    }

    #[test]
    fn sous_suite_serree_gagne() {
        assert!(score("fx", "firefox") > score("fx", "fabulous xylophone"));
    }

    #[test]
    fn classement_stable_et_filtre() {
        let noms = ["Terminal", "Réglages", "Fichiers", "Centre de contrôle"];
        let r = rank("e", noms.iter().copied());
        assert!(r.iter().all(|(_, s)| *s > 0));
        let r = rank("ter", noms.iter().copied());
        assert_eq!(r[0].0, 0, "Terminal en tête");
        let r = rank("", noms.iter().copied());
        let ordre: Vec<usize> = r.iter().map(|x| x.0).collect();
        assert_eq!(ordre, vec![3, 2, 1, 0], "requête vide : alphabétique (centre, fichiers, réglages, terminal)");
    }
}
