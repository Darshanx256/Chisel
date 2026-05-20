use chisel::codec::{CslImage, decode_csl, encode_csl};

#[test]
fn test_transparent_bands() {
    let w = 256;
    let h = 256;
    let mut pixels = vec![0; w * h * 4];

    // Rows 0..100: Transparent (already 0)

    // Rows 100..110: Red
    for y in 100..110 {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            pixels[idx] = 255;
            pixels[idx + 1] = 0;
            pixels[idx + 2] = 0;
            pixels[idx + 3] = 255;
        }
    }

    // Rows 110..200: Transparent (0)

    // Rows 200..210: Blue
    for y in 200..210 {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            pixels[idx] = 0;
            pixels[idx + 1] = 0;
            pixels[idx + 2] = 255;
            pixels[idx + 3] = 255;
        }
    }

    let img = CslImage::new(w as u16, h as u16, pixels.clone()).unwrap();
    let csl = encode_csl(&img, |_| {}).unwrap();
    let dec = decode_csl(&csl).unwrap();

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            for c in 0..4 {
                if img.pixels[idx + c] != dec.pixels[idx + c] {
                    panic!(
                        "Mismatch at x={} y={} c={}. Expected {} got {}",
                        x,
                        y,
                        c,
                        img.pixels[idx + c],
                        dec.pixels[idx + c]
                    );
                }
            }
        }
    }
}
