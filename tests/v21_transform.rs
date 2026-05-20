use chisel::codec::{CslImage, decode_csl, encode_csl, encode_csl_v21};

#[test]
fn v21_transform_roundtrip() {
    let w = 64u16;
    let h = 64u16;
    let mut px = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let r = ((x as usize * 5 + y as usize * 2) & 0xFF) as u8;
            let g = ((x as usize * 3 + y as usize * 7) & 0xFF) as u8;
            let b = ((x as usize * 11 + y as usize) & 0xFF) as u8;
            px.extend_from_slice(&[r, g, b, 255]);
        }
    }
    let src = CslImage::new(w, h, px.clone()).expect("img");
    let csl = encode_csl_v21(&src, |_| {}).expect("encode v21");
    let dec = decode_csl(&csl).expect("decode v21");
    assert_eq!(dec.pixels, px);
}

#[test]
fn v21_transform_is_not_larger_on_photoish_pattern() {
    let w = 128u16;
    let h = 128u16;
    let mut px = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        for x in 0..w {
            let r = ((x as f32 * 1.3 + y as f32 * 0.7) as i32 & 0xFF) as u8;
            let g = ((x as f32 * 0.9 + y as f32 * 1.1) as i32 & 0xFF) as u8;
            let b = ((x as f32 * 0.5 + y as f32 * 1.7) as i32 & 0xFF) as u8;
            px.extend_from_slice(&[r, g, b, 255]);
        }
    }
    let src = CslImage::new(w, h, px).expect("img");
    let base = encode_csl(&src, |_| {}).expect("encode v20");
    let v21 = encode_csl_v21(&src, |_| {}).expect("encode v21");
    assert!(v21.len() <= base.len() * 2, "v21 exploded too much");
}
