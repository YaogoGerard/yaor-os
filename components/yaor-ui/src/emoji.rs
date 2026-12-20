//! Glyphes bitmap couleur (tables OpenType `CBLC`/`CBDT`, format PNG —
//! Noto Color Emoji). Pure analyse d'octets + décodage PNG : la sélection de
//! la face et la mise en cache restent dans `text.rs`.

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes(d.get(o..o + 2)?.try_into().ok()?))
}
fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

/// PNG brut d'un glyphe et ses métriques (en pixels du « strike »).
pub struct RawGlyph<'a> {
    pub png: &'a [u8],
    pub bearing_x: i32,
    pub bearing_y: i32,
    pub ppem: u32,
}

/// Cherche le glyphe `gid` dans les strikes de `cblc`/`cbdt`.
pub fn find<'a>(cblc: &[u8], cbdt: &'a [u8], gid: u16) -> Option<RawGlyph<'a>> {
    let n_sizes = u32_at(cblc, 4)? as usize;
    for i in 0..n_sizes.min(16) {
        let rec = 8 + i * 48;
        let arr = u32_at(cblc, rec)? as usize;
        let n_sub = u32_at(cblc, rec + 8)? as usize;
        let (start, end) = (u16_at(cblc, rec + 40)?, u16_at(cblc, rec + 42)?);
        let ppem = *cblc.get(rec + 44)? as u32;
        if gid < start || gid > end {
            continue;
        }
        for j in 0..n_sub.min(4096) {
            let e = arr + j * 8;
            let (first, last) = (u16_at(cblc, e)?, u16_at(cblc, e + 2)?);
            if gid < first || gid > last {
                continue;
            }
            let sub = arr + u32_at(cblc, e + 4)? as usize;
            let (fmt, imgfmt, imgoff) = (u16_at(cblc, sub)?, u16_at(cblc, sub + 2)?, u32_at(cblc, sub + 4)? as usize);
            let k = (gid - first) as usize;
            let (a, b) = match fmt {
                1 => (u32_at(cblc, sub + 8 + k * 4)? as usize, u32_at(cblc, sub + 12 + k * 4)? as usize),
                3 => (u16_at(cblc, sub + 8 + k * 2)? as usize, u16_at(cblc, sub + 10 + k * 2)? as usize),
                _ => return None,
            };
            if b <= a {
                return None;
            }
            let p = imgoff + a;
            let (bx, by, hdr) = match imgfmt {
                17 => (*cbdt.get(p + 2)? as i8 as i32, *cbdt.get(p + 3)? as i8 as i32, 5),
                18 => (*cbdt.get(p + 2)? as i8 as i32, *cbdt.get(p + 3)? as i8 as i32, 8),
                _ => return None,
            };
            let len = u32_at(cbdt, p + hdr)? as usize;
            let png = cbdt.get(p + hdr + 4..p + hdr + 4 + len)?;
            return Some(RawGlyph { png, bearing_x: bx, bearing_y: by, ppem });
        }
    }
    None
}

/// Bitmap prêt à dessiner : RGBA non prémultiplié, à `size` px d'em.
pub struct Scaled {
    pub w: i32,
    pub h: i32,
    pub left: i32,
    pub top: i32,
    pub rgba: Vec<u8>,
}

/// Décode le PNG et le réduit (moyenne par aire, en prémultiplié) pour que
/// l'em du strike (`ppem`) mesure `size` pixels.
pub fn scale(g: &RawGlyph, size: u32) -> Option<Scaled> {
    let img = image::load_from_memory_with_format(g.png, image::ImageFormat::Png).ok()?.to_rgba8();
    let (sw, sh) = (img.width() as usize, img.height() as usize);
    let k = size as f64 / g.ppem.max(1) as f64;
    let (dw, dh) = (((sw as f64 * k).round() as usize).max(1), ((sh as f64 * k).round() as usize).max(1));
    let mut out = vec![0u8; dw * dh * 4];
    for dy in 0..dh {
        let (y0, y1) = (dy * sh / dh, ((dy + 1) * sh / dh).max(dy * sh / dh + 1).min(sh));
        for dx in 0..dw {
            let (x0, x1) = (dx * sw / dw, ((dx + 1) * sw / dw).max(dx * sw / dw + 1).min(sw));
            let (mut r, mut gg, mut b, mut a, mut n) = (0u64, 0u64, 0u64, 0u64, 0u64);
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = img.get_pixel(x as u32, y as u32).0;
                    let al = p[3] as u64;
                    r += p[0] as u64 * al;
                    gg += p[1] as u64 * al;
                    b += p[2] as u64 * al;
                    a += al;
                    n += 1;
                }
            }
            let o = (dy * dw + dx) * 4;
            if a > 0 {
                out[o] = (r / a) as u8;
                out[o + 1] = (gg / a) as u8;
                out[o + 2] = (b / a) as u8;
            }
            out[o + 3] = (a / n.max(1)) as u8;
        }
    }
    Some(Scaled {
        w: dw as i32,
        h: dh as i32,
        left: (g.bearing_x as f64 * k).round() as i32,
        top: -((g.bearing_y as f64 * k).round() as i32),
        rgba: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_invalides_ne_paniquent_pas() {
        assert!(find(&[], &[], 5).is_none());
        assert!(find(&[0; 8], &[0; 8], 5).is_none());
        let mut c = vec![0u8; 64];
        c[7] = 1; // 1 strike mais enregistrement tronqué
        assert!(find(&c, &[0; 4], 5).is_none());
    }
}
