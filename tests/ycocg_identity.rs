/// Identity test for YCoCg-R transformation.
/// Verifies that all 16.7 million RGB combinations are perfectly reversible.
// I will copy the math here to verify the logic independently,
// or I can make the functions pub(crate) in codec.rs.

fn rgb_to_ycocg_r(r: u8, g: u8, b: u8) -> (i16, i16, i16) {
    let r = r as i16;
    let g = g as i16;
    let b = b as i16;
    let co = r - b;
    let t = b + (co >> 1);
    let cg = g - t;
    let y = t + (cg >> 1);
    (y, co, cg)
}

fn ycocg_r_to_rgb(y: i16, co: i16, cg: i16) -> (u8, u8, u8) {
    let t = y - (cg >> 1);
    let g = cg + t;
    let b = t - (co >> 1);
    let r = b + co;
    (
        r.clamp(0, 255) as u8,
        g.clamp(0, 255) as u8,
        b.clamp(0, 255) as u8,
    )
}

#[test]
fn test_exhaustive_identity() {
    for r in 0..=255 {
        for g in 0..=255 {
            for b in 0..=255 {
                let (y, co, cg) = rgb_to_ycocg_r(r, g, b);
                let (r2, g2, b2) = ycocg_r_to_rgb(y, co, cg);
                if (r, g, b) != (r2, g2, b2) {
                    panic!(
                        "Identity failed at RGB({},{},{}): got ({},{},{}) via YCoCg({},{},{})",
                        r, g, b, r2, g2, b2, y, co, cg
                    );
                }
            }
        }
    }
}
