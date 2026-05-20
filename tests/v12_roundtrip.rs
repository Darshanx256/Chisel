/// Roundtrip parity test for CHISEL v1.2.
use chisel::codec::{CslImage, VERSION, decode_csl, encode_csl};

fn roundtrip(name: &str, w: u16, h: u16, pixels: Vec<u8>) {
    let src = CslImage::new(w, h, pixels.clone()).expect("CslImage::new failed");
    let csl = encode_csl(&src, |_| {}).expect(&format!("[{name}] encode failed"));
    let dec = decode_csl(&csl).expect(&format!("[{name}] decode failed"));

    assert_eq!(VERSION, 0x20, "Codec version must be 0x20");
    assert_eq!(
        dec.pixels, pixels,
        "[{name}] pixels mismatch after roundtrip"
    );
}

#[test]
fn test_zero_crossing() {
    // Manually encode a tiny 2-pixel image with RGB (2, 0, 0) and (0, 0, 1).
    let pixels = vec![2, 0, 0, 255, 0, 0, 1, 255];
    roundtrip("zero_crossing", 2, 1, pixels);
}

#[test]
fn test_complex_gradient() {
    let (w, h) = (256u16, 256u16);
    let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let r = (x % 256) as u8;
            let g = (y % 256) as u8;
            let b = ((x + y) % 256) as u8;
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }
    roundtrip("complex_gradient", w, h, pixels);
}

#[test]
fn test_noisy_image() {
    let (w, h) = (128u16, 128u16);
    let mut pixels = Vec::with_capacity(w as usize * h as usize * 4);
    let mut seed = 0x12345678u32;
    for _ in 0..w as usize * h as usize {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        pixels.extend_from_slice(&[
            (seed & 0xFF) as u8,
            ((seed >> 8) & 0xFF) as u8,
            ((seed >> 16) & 0xFF) as u8,
            255,
        ]);
    }
    roundtrip("noisy_image", w, h, pixels);
}
