use chisel::codec::{CslImage, encode_csl};

#[test]
fn test_transparent_bands_debug() {
    let w = 256;
    let h = 256;
    let mut pixels = vec![0; w * h * 4];

    // Rows 100..110: Red
    for y in 100..110 {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            pixels[idx] = 255;
            pixels[idx + 3] = 255;
        }
    }

    let img = CslImage::new(w as u16, h as u16, pixels).unwrap();
    let csl = encode_csl(&img, |_| {}).unwrap();
    println!("CSL Opcodes: {:02X?}", &csl[0..30]);
}
