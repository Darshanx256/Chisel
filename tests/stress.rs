use chisel::codec::{CslImage, decode_csl, encode_csl};
use rand::Rng;

#[test]
fn test_stress_random_images() {
    let mut rng = rand::thread_rng();
    for i in 0..10 {
        let w = rng.gen_range(1..200);
        let h = rng.gen_range(1..200);
        let mut pixels = vec![0u8; w * h * 4];
        for p in pixels.iter_mut() {
            *p = rng.r#gen::<u8>();
        }

        let img = CslImage::new(w as u16, h as u16, pixels.clone()).unwrap();
        let mut expected_pixels = pixels.clone();
        for chunk in expected_pixels.chunks_exact_mut(4) {
            if chunk[3] == 0 {
                chunk[0] = 0;
                chunk[1] = 0;
                chunk[2] = 0;
            }
        }

        let encoded = encode_csl(&img, |_| {}).expect("Encode failed");
        let decoded = decode_csl(&encoded).expect("Decode failed");

        assert_eq!(decoded.width, w as u16);
        assert_eq!(decoded.height, h as u16);
        if decoded.pixels != expected_pixels {
            for px_idx in 0..(w * h) {
                let o = px_idx * 4;
                if decoded.pixels[o..o + 4] != expected_pixels[o..o + 4] {
                    println!(
                        "Iteration {} mismatch at pixel {}: expected={:?}, got={:?}",
                        i,
                        px_idx,
                        &expected_pixels[o..o + 4],
                        &decoded.pixels[o..o + 4]
                    );
                    break;
                }
            }
        }
        assert_eq!(
            decoded.pixels, expected_pixels,
            "Stress test iteration {} failed: pixels mismatch",
            i
        );
    }
}

#[test]
fn test_compression_efficiency() {
    // Test with a smooth gradient (should compress well with UltraFold)
    let w = 256;
    let h = 256;
    let mut pixels = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            pixels[idx] = x as u8;
            pixels[idx + 1] = y as u8;
            pixels[idx + 2] = ((x + y) / 2) as u8;
            pixels[idx + 3] = 255;
        }
    }

    let img = CslImage::new(w as u16, h as u16, pixels.clone()).unwrap();
    let encoded = encode_csl(&img, |_| {}).unwrap();

    let raw_size = w * h * 4;
    let csl_size = encoded.len();
    let ratio = csl_size as f64 / raw_size as f64;

    println!(
        "Gradient test: raw={} csl={} ratio={:.2}%",
        raw_size,
        csl_size,
        ratio * 100.0
    );

    // Gradient should be significantly smaller than raw
    assert!(
        csl_size < raw_size / 2,
        "Compression too poor for gradient: {} bytes",
        csl_size
    );
}
