//! Lecture de la ligne d'état de ffplay, dont le premier nombre est l'horloge audio en secondes.

/// Renvoie la position de lecture annoncée par ffplay, par exemple pour « 9.88 M-A: 0.000 fd=0 … ».
pub fn parse_status(seg: &str) -> Option<f64> {
    if !(seg.contains("M-A:") || seg.contains("A-V:")) {
        return None;
    }
    let t = seg.split_whitespace().next()?.parse::<f64>().ok()?;
    t.is_finite().then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_la_position() {
        assert_eq!(parse_status("   9.88 M-A:  0.000 fd=   0 aq=    4KB vq=    0KB"), Some(9.88));
        assert_eq!(parse_status("  16.94 A-V: -0.000 fd=   0"), Some(16.94));
    }

    #[test]
    fn ignore_le_reste() {
        assert_eq!(parse_status("    nan M-A:    nan fd=   0"), None);
        assert_eq!(parse_status("Input #0, mov,mp4, from 'x.mp4':"), None);
        assert_eq!(parse_status(""), None);
    }
}
