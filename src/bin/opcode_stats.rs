use chisel::codec::{CslImage, encode_csl};
use std::collections::HashMap;

fn main() {
    let w = 512;
    let h = 512;
    let mut pixels = vec![0; w * h * 4];

    // Create a complex image to test opcodes
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            // Mixed content: gradients, noise, solid colors
            if x < 128 && y < 128 {
                // Solid red
                pixels[idx] = 255;
                pixels[idx + 1] = 0;
                pixels[idx + 2] = 0;
                pixels[idx + 3] = 255;
            } else if x > 384 && y > 384 {
                // Transparent
                pixels[idx] = 0;
                pixels[idx + 1] = 0;
                pixels[idx + 2] = 0;
                pixels[idx + 3] = 0;
            } else if x > 128 && x < 384 && y > 128 && y < 384 {
                // Gradient
                pixels[idx] = (x % 256) as u8;
                pixels[idx + 1] = (y % 256) as u8;
                pixels[idx + 2] = ((x + y) / 2 % 256) as u8;
                pixels[idx + 3] = 255;
            } else {
                // Noise
                let noise = ((x * 13 + y * 17) % 256) as u8;
                pixels[idx] = noise;
                pixels[idx + 1] = noise;
                pixels[idx + 2] = noise;
                pixels[idx + 3] = 255;
            }
        }
    }

    let img = CslImage::new(w as u16, h as u16, pixels).unwrap();
    let csl = encode_csl(&img, |_| {}).unwrap();

    // Parse csl and count opcodes
    let mut counts = HashMap::new();
    let mut i = 8; // skip header
    while i < csl.len() {
        let op = csl[i];
        *counts.entry(op).or_insert(0) += 1;

        // Skip payload
        match op {
            0x00..=0x3F => {
                i += 1;
            }
            0x40..=0x7F => {
                i += 1;
            }
            0x80..=0xBF => {
                i += 1;
            }
            0xC0..=0xCF => {
                let len = (op - 0xC0) as usize + 1;
                i += 1 + len * 4;
            }
            0xD0..=0xDF => {
                i += 1;
            }
            0xE0..=0xEF => {
                i += 1;
            }
            0xF0 => {
                i += 1 + 3 + 2 + 2;
            }
            0xF1 => {
                i += 1 + 2;
            }
            0xF2 => {
                i += 1 + 2;
            }
            0xF3 => {
                i += 1 + 2 + 2;
            }
            0xF4 => {
                i += 1 + 2;
            }
            0xF5 => {
                i += 1 + 2;
            }
            0xF6 => {
                i += 1 + 2 + 2 + 1 + 1;
            }
            0xF7 => {
                let len = u16::from_le_bytes([csl[i + 1], csl[i + 2]]) as usize;
                i += 1 + 2 + 2 + 2 + len;
            }
            0xF8 => {
                i += 1 + 2;
            }
            0xF9 => {
                i += 1 + 1;
            }
            0xFE => {
                i += 1 + 4;
            }
            0xFF => {
                i += 1 + 1;
            }
            _ => {
                i += 1;
            }
        }
    }

    let mut sorted: Vec<_> = counts.into_iter().collect();
    sorted.sort_by_key(|&(_, v)| std::cmp::Reverse(v));
    for (op, count) in sorted {
        println!("Opcode {:02X}: {}", op, count);
    }
    println!("Total size: {} bytes", csl.len());
    println!(
        "Pixels: {}, BPP: {:.2}",
        w * h,
        csl.len() as f64 / (w * h) as f64
    );
}
