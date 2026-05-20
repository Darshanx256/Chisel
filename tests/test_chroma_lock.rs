use chisel::codec::{CslImage, decode_csl, encode_csl};

#[test]
fn test_chroma_lock() {
    let w = 64;
    let h = 64;
    let mut pixels = vec![0; w * h * 4];

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            // Create a gradient of Y, but keep Co and Cg constant
            // Let's use a constant R=100, B=50 (Co = 50)
            // Cg: G=150, t = 50 + 25 = 75, Cg = 150 - 75 = 75.
            // But we want Y to vary!
            // If Co=50, Cg=75.
            // Y = t + 37. t = Y - 37.
            // B = t - 25 = Y - 62.
            // R = B + 50 = Y - 12.
            // G = 75 + t = Y + 38.
            // We need Y to be such that R, G, B are valid (0..255).
            // Y can range from 62 to 255-38 = 217.

            let y_val = 100 + (x + y) % 100; // 100..200
            let t = y_val - 37;
            let b = t - 25;
            let r = b + 50;
            let g = 75 + t;

            pixels[idx] = r as u8;
            pixels[idx + 1] = g as u8;
            pixels[idx + 2] = b as u8;
            pixels[idx + 3] = 255;
        }
    }

    let img = CslImage::new(w as u16, h as u16, pixels.clone()).unwrap();
    let csl = encode_csl(&img, |_| {}).unwrap();

    // Check if 0xF7 or 0xF5 is in the output stream
    assert!(
        csl.contains(&0xF7) || csl.contains(&0xF5),
        "Chroma Lock (0xF7 or 0xF5) was not used!"
    );

    let dec = decode_csl(&csl).unwrap();

    // Verify perfect roundtrip
    assert_eq!(img.pixels.len(), dec.pixels.len());
    for i in 0..img.pixels.len() {
        if img.pixels[i] != dec.pixels[i] {
            let p = i / 4;
            let x = p % w;
            let y = p / w;
            let c = i % 4;
            panic!(
                "Mismatch at x={}, y={}, c={}: expected {} got {}",
                x, y, c, img.pixels[i], dec.pixels[i]
            );
        }
    }
}
