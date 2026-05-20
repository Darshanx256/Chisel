use chisel::codec::{CslImage, decode_csl, encode_csl};

#[test]
fn test_transparent_lines() {
    let w = 64;
    let h = 64;
    let mut pixels = vec![0; w * h * 4];

    // Draw a red square in the middle
    for y in 16..48 {
        for x in 16..48 {
            let idx = (y * w + x) * 4;
            pixels[idx] = 255;
            pixels[idx + 3] = 255; // Red, opaque
        }
    }

    // Add some random noise to transparent areas so it isn't skipped perfectly
    pixels[4] = 0;
    pixels[5] = 0;
    pixels[6] = 0;
    pixels[7] = 0;

    let img = CslImage::new(w as u16, h as u16, pixels.clone()).unwrap();
    let csl = encode_csl(&img, |_| {}).unwrap();
    let dec = decode_csl(&csl).unwrap();

    assert_eq!(img.pixels, dec.pixels, "Transparency mismatch!");
}
