use chisel::codec::{CslImage, VERSION, decode_csl, encode_csl};

#[test]
fn test_v20_rgba_runs() {
    let w = 8;
    let h = 1;
    let mut pixels = vec![0u8; w * h * 4];

    // Create 8 pixels with varying alpha and varying color
    for i in 0..8 {
        let o = i * 4;
        pixels[o] = (i * 30) as u8; // R
        pixels[o + 1] = (i * 20) as u8; // G
        pixels[o + 2] = (i * 10) as u8; // B
        pixels[o + 3] = (i * 25) as u8; // A (Varying!)
    }

    let src = CslImage {
        width: w as u16,
        height: h as u16,
        pixels: pixels.clone(),
    };

    let csl = encode_csl(&src, |_| {}).expect("v2.0 encode failed");

    // In v2.0, this SHOULD emit a Literal RGBA run (0xC8 + 7 = 0xCF)
    // Payload: 1 opcode byte + 8 * 4 bytes = 33 bytes total.
    // In v1.3, it would have emitted 8 Raw RGBA (FE) + 8 Alpha Setters (FF) = many bytes.

    assert_eq!(VERSION, 0x20);
    println!("CSL len: {}", csl.len());
    assert!(csl.len() < 42, "v2.0 Literal RGBA run should be dense");

    let dec = decode_csl(&csl).expect("v2.0 decode failed");
    assert_eq!(dec.pixels, pixels, "v2.0 RGBA roundtrip mismatch");
}
