use chisel::codec::{CslImage, decode_csl, encode_csl};

#[test]
fn test_complex_alpha() {
    let w = 128;
    let h = 128;
    let mut pixels = vec![0; w * h * 4];

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            // Create a gradient of alpha
            let a = (x + y) as u8;
            pixels[idx] = (x % 256) as u8;
            pixels[idx + 1] = (y % 256) as u8;
            pixels[idx + 2] = 128;
            pixels[idx + 3] = a;

            // Zero out RGB if alpha is 0, just like encoder does
            if a == 0 {
                pixels[idx] = 0;
                pixels[idx + 1] = 0;
                pixels[idx + 2] = 0;
            }
        }
    }

    let img = CslImage::new(w as u16, h as u16, pixels.clone()).unwrap();
    let csl = encode_csl(&img, |_| {}).unwrap();
    let dec = decode_csl(&csl).unwrap();

    for i in 0..pixels.len() {
        if pixels[i] != dec.pixels[i] {
            let px = (i / 4) % w;
            let py = (i / 4) / w;
            let chan = i % 4;
            panic!(
                "Mismatch at x={} y={} channel={}! Expected {} got {}",
                px, py, chan, pixels[i], dec.pixels[i]
            );
        }
    }
}
