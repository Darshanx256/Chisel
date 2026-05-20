/// Comprehensive roundtrip test suite for the Chisel CSL codec.
/// Covers a wide range of image patterns with special focus on transparency.
use chisel::codec::{CslImage, decode_csl, encode_csl};

// --- Test Helper ---
fn roundtrip(name: &str, w: u16, h: u16, pixels: Vec<u8>) {
    let total = w as usize * h as usize;
    assert_eq!(
        pixels.len(),
        total * 4,
        "[{name}] pixel buffer wrong length"
    );

    // Pre-condition: fully-transparent pixels must have RGB zeroed (codec norm)
    let mut normalised = pixels.clone();
    for chunk in normalised.chunks_exact_mut(4) {
        if chunk[3] == 0 {
            chunk[0] = 0;
            chunk[1] = 0;
            chunk[2] = 0;
        }
    }

    let src = CslImage::new(w, h, normalised.clone()).expect("CslImage::new failed");
    let csl = encode_csl(&src, |_| {}).expect(&format!("[{name}] encode failed"));
    let dec = decode_csl(&csl).expect(&format!("[{name}] decode failed"));

    assert_eq!(dec.width, w, "[{name}] width mismatch");
    assert_eq!(dec.height, h, "[{name}] height mismatch");

    let mut mismatches = 0usize;
    for i in 0..total {
        let o = i * 4;
        if normalised[o..o + 4] != dec.pixels[o..o + 4] {
            mismatches += 1;
        }
    }

    let ratio = csl.len() as f64 / (total * 4) as f64 * 100.0;
    println!(
        "[{name}] {w}x{h} raw={}B csl={}B ({ratio:.1}%) mismatches={mismatches}",
        total * 4,
        csl.len()
    );

    assert_eq!(mismatches, 0, "[{name}] {mismatches} pixel mismatches");
}

fn roundtrip_v21(name: &str, w: u16, h: u16, pixels: Vec<u8>) {
    let total = w as usize * h as usize;
    assert_eq!(pixels.len(), total * 4);

    let mut normalised = pixels.clone();
    for chunk in normalised.chunks_exact_mut(4) {
        if chunk[3] == 0 {
            chunk[0] = 0;
            chunk[1] = 0;
            chunk[2] = 0;
        }
    }

    let src = chisel::codec::CslImage::new(w, h, normalised.clone()).expect("CslImage::new failed");
    let csl =
        chisel::codec::encode_csl_v21(&src, |_| {}).expect(&format!("[{name}] encode v21 failed"));
    let dec = chisel::codec::decode_csl(&csl).expect(&format!("[{name}] decode v21 failed"));

    assert_eq!(dec.width, w);
    assert_eq!(dec.height, h);
    assert_eq!(normalised, dec.pixels, "[{name}] v21 pixel mismatch");
}

// --- 1. Opaque Patterns ---

#[test]
fn v21_stress_test() {
    let (w, h) = (32u16, 32u16);
    let mut pixels = Vec::new();
    for i in 0..(w as usize * h as usize) {
        // Pseudo-randomish pixels to trigger different opcodes
        let r = (i % 256) as u8;
        let g = ((i * 3) % 256) as u8;
        let b = ((i * 7) % 256) as u8;
        pixels.extend_from_slice(&[r, g, b, 255]);
    }
    roundtrip_v21("v21_stress", w, h, pixels);
}

#[test]
fn solid_opaque_red() {
    let (w, h) = (64u16, 64u16);
    let pixels = vec![[255, 0, 0, 255]; w as usize * h as usize]
        .into_iter()
        .flatten()
        .collect();
    roundtrip("solid_opaque_red", w, h, pixels);
}

#[test]
fn checkerboard_opaque() {
    let (w, h) = (64u16, 64u16);
    let mut pixels = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let c = if (x / 8 + y / 8) % 2 == 0 { 0 } else { 255 };
            pixels.extend_from_slice(&[c, c, c, 255]);
        }
    }
    roundtrip("checkerboard_opaque", w, h, pixels);
}

// --- 2. Transparency Stress Tests ---

#[test]
fn alternating_alpha_rows() {
    // Tests row-skip logic stability
    let (w, h) = (128u16, 64u16);
    let mut pixels = Vec::new();
    for y in 0..h {
        for _x in 0..w {
            if y % 2 == 0 {
                pixels.extend_from_slice(&[100, 200, 50, 255]);
            } else {
                pixels.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    roundtrip("alternating_alpha_rows", w, h, pixels);
}

#[test]
fn sparse_islands() {
    // Single pixels separated by large transparent gaps
    let (w, h) = (128u16, 128u16);
    let mut pixels = vec![0u8; w as usize * h as usize * 4];
    for y in (0..h).step_by(16) {
        for x in (0..w).step_by(16) {
            let o = (y as usize * w as usize + x as usize) * 4;
            pixels[o..o + 4].copy_from_slice(&[255, 0, 128, 255]);
        }
    }
    roundtrip("sparse_islands", w, h, pixels);
}

#[test]
fn alpha_gradient_horizontal() {
    let (w, h) = (256u16, 32u16);
    let mut pixels = Vec::new();
    for _y in 0..h {
        for x in 0..w {
            let a = (x as f32 / (w as f32 - 1.0) * 255.0) as u8;
            if a == 0 {
                pixels.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                pixels.extend_from_slice(&[180, 80, 255, a]);
            }
        }
    }
    roundtrip("alpha_gradient", w, h, pixels);
}

// --- 3. Bug Regression Tests ---

#[test]
fn surgical_fill_wrap_regression() {
    // Specifically tests the F0 wrap bug (row tails)
    let (w, h) = (128u16, 2u16);
    let mut pixels = vec![[100, 200, 50, 255]; 128]
        .into_iter()
        .flatten()
        .collect::<Vec<u8>>();
    pixels.extend(vec![0u8; 128 * 4]); // Row 2 transparent
    roundtrip("surgical_wrap", w, h, pixels);
}

#[test]
fn long_solid_run_clamping() {
    // Tests 0xCF run-length desync fix
    let (w, h) = (40u16, 1u16);
    let pixels = vec![[77, 88, 99, 255]; 40].into_iter().flatten().collect();
    roundtrip("long_run", w, h, pixels);
}

#[test]
fn identical_rows_with_gap() {
    // Tests F6 Safe Multi-Row Clone logic
    let (w, h) = (64u16, 32u16);
    let mut pixels = vec![0u8; w as usize * h as usize * 4];
    // Rows 0-7: opaque, 8-15: transparent, 16-23: opaque
    for y in 0..8 {
        for x in 0..w {
            let o = (y as usize * w as usize + x as usize) * 4;
            pixels[o..o + 4].copy_from_slice(&[1, 2, 3, 255]);
        }
    }
    for y in 16..24 {
        for x in 0..w {
            let o = (y as usize * w as usize + x as usize) * 4;
            pixels[o..o + 4].copy_from_slice(&[1, 2, 3, 255]);
        }
    }
    roundtrip("row_gap_clone", w, h, pixels);
}

// --- 4. Boundary Conditions ---

#[test]
fn tiny_1x1() {
    roundtrip("1x1_opaque", 1, 1, vec![255, 128, 64, 255]);
    roundtrip("1x1_trans", 1, 1, vec![0, 0, 0, 0]);
}

#[test]
fn non_power_of_two() {
    let (w, h) = (37u16, 53u16);
    let mut pixels = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if (x + y) % 3 == 0 {
                pixels.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                pixels.extend_from_slice(&[x as u8, y as u8, 100, 255]);
            }
        }
    }
    roundtrip("non_pot", w, h, pixels);
}
