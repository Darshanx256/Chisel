/// trace_decode — Decode a CSL file and print every opcode with the pixel
/// coordinates it writes to.  Filter to a specific row range to keep output
/// manageable.
///
/// Usage:  cargo run --bin trace_decode -- <file.csl> <y_start> <y_end>
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!("Usage: {} <file.csl> <y_start> <y_end>", args[0]);
        std::process::exit(1);
    }
    let csl_path = PathBuf::from(&args[1]);
    let y_start: usize = args[2].parse().unwrap();
    let y_end: usize = args[3].parse().unwrap();

    let data = std::fs::read(&csl_path).unwrap();
    if data.len() < 8 {
        eprintln!("stream too short");
        return;
    }

    // Parse header
    assert_eq!(&data[0..3], b"CSL");
    let _version = data[3];
    let width = u16::from_le_bytes([data[4], data[5]]) as usize;
    let height = u16::from_le_bytes([data[6], data[7]]) as usize;
    println!("Image: {}×{}", width, height);

    let mut pixels = vec![0u8; width * height * 4];
    let mut x = 0usize;
    let mut y = 0usize;
    let mut current_alpha = 255u8;
    let mut cache = [[0u8; 3]; 32];
    let body = &data[8..];

    let in_range = |cur_y: usize| cur_y >= y_start && cur_y <= y_end;

    macro_rules! log {
        ($($t:tt)*) => {
            if in_range(y) { println!($($t)*); }
        };
    }

    macro_rules! wp {
        ($px:expr, $py:expr, $rgba:expr) => {{
            let o = ($py * width + $px) * 4;
            pixels[o..o + 4].copy_from_slice(&$rgba);
        }};
    }

    macro_rules! rp {
        ($px:expr, $py:expr) => {{
            let o = ($py * width + $px) * 4;
            [pixels[o], pixels[o + 1], pixels[o + 2], pixels[o + 3]]
        }};
    }

    fn hash_rgb(rgb: [u8; 3]) -> usize {
        (rgb[0] as usize * 3 + rgb[1] as usize * 5 + rgb[2] as usize * 7) % 32
    }

    fn clamp(v: i16) -> u8 {
        v.clamp(0, 255) as u8
    }

    let z_deltas: [(i8, i8, i8); 8] = [
        (1, 1, 1),
        (-1, -1, -1),
        (0, 1, 0),
        (0, -1, 0),
        (1, 0, 0),
        (-1, 0, 0),
        (0, 0, 1),
        (0, 0, -1),
    ];

    let mut i = 0usize; // byte position in body
    let mut opcode_n = 0usize;

    while y < height && i < body.len() {
        let op = body[i];
        i += 1;
        opcode_n += 1;

        match op {
            0x00..=0x3F => {
                let count = op as usize + 1;
                log!("  [{opcode_n}] @({x},{y}) CLONE×{count}");
                let mut rem = count;
                if x > 0 {
                    let row: Vec<[u8; 4]> = (x..width).map(|xx| rp!(xx, y - 1)).collect();
                    for (i, xx) in (x..width).enumerate() {
                        wp!(xx, y, row[i]);
                    }
                    x = 0;
                    y += 1;
                    rem = rem.saturating_sub(1);
                }
                for _ in 0..rem {
                    let row: Vec<[u8; 4]> = (0..width).map(|xx| rp!(xx, y - 1)).collect();
                    for (i, xx) in (0..width).enumerate() {
                        wp!(xx, y, row[i]);
                    }
                    y += 1;
                }
            }
            0x40..=0x7F => {
                let count = op as usize - 0x40 + 1;
                log!("  [{opcode_n}] @({x},{y}) SKIP×{count}");
                let mut rem = count;
                if x > 0 {
                    for xx in x..width {
                        wp!(xx, y, [0, 0, 0, 0]);
                    }
                    x = 0;
                    y += 1;
                    rem = rem.saturating_sub(1);
                }
                for _ in 0..rem {
                    for xx in 0..width {
                        wp!(xx, y, [0, 0, 0, 0]);
                    }
                    y += 1;
                }
            }
            0x80..=0x9F => {
                let ci = (op - 0x80) as usize;
                let rgb = cache[ci];
                let rgba = [rgb[0], rgb[1], rgb[2], current_alpha];
                log!("  [{opcode_n}] @({x},{y}) CACHE[{ci}]={rgba:?}");
                wp!(x, y, rgba);
                cache[hash_rgb(rgb)] = rgb;
                x += 1;
                if x >= width {
                    x = 0;
                    y += 1;
                }
            }
            0xA0..=0xBF => {
                let len = op as usize - 0xA0 + 1;
                let rgb = [body[i], body[i + 1], body[i + 2]];
                i += 3;
                log!("  [{opcode_n}] @({x},{y}) SEG×{len} rgb={rgb:?}");
                for _ in 0..len {
                    wp!(x, y, [rgb[0], rgb[1], rgb[2], current_alpha]);
                    x += 1;
                    if x >= width {
                        x = 0;
                        y += 1;
                    }
                }
                cache[hash_rgb(rgb)] = rgb;
            }
            0xC0..=0xCF => {
                let len = op as usize - 0xC0 + 1;
                let rgb = [body[i], body[i + 1], body[i + 2]];
                i += 3;
                log!("  [{opcode_n}] @({x},{y}) RAW×{len} rgb={rgb:?}");
                for _ in 0..len {
                    wp!(x, y, [rgb[0], rgb[1], rgb[2], current_alpha]);
                    x += 1;
                    if x >= width {
                        x = 0;
                        y += 1;
                    }
                }
                cache[hash_rgb(rgb)] = rgb;
            }
            0xD0..=0xDF => {
                let (di, is_top) = if op <= 0xD7 {
                    ((op - 0xD0) as usize, false)
                } else {
                    ((op - 0xD8) as usize, true)
                };
                let d = z_deltas[di];
                let (ref_x, ref_y) = if is_top { (x, y - 1) } else { (x - 1, y) };
                let prev = rp!(ref_x, ref_y);
                let rgb = [
                    clamp(prev[0] as i16 + d.0 as i16),
                    clamp(prev[1] as i16 + d.1 as i16),
                    clamp(prev[2] as i16 + d.2 as i16),
                ];
                log!(
                    "  [{opcode_n}] @({x},{y}) ZDELTA op={op:#04x} is_top={is_top} prev={prev:?} → rgb={rgb:?}"
                );
                wp!(x, y, [rgb[0], rgb[1], rgb[2], current_alpha]);
                cache[hash_rgb(rgb)] = rgb;
                x += 1;
                if x >= width {
                    x = 0;
                    y += 1;
                }
            }
            0xE0 => {
                log!("  [{opcode_n}] @({x},{y}) NEWLINE");
                x = 0;
                y += 1;
            }
            0xE1 => {
                log!("  [{opcode_n}] @({x},{y}) NEWLINE+RESET");
                x = 0;
                y += 1;
                cache = [[0; 3]; 32];
                current_alpha = 255;
            }
            0xF0 => {
                let rgb = [body[i], body[i + 1], body[i + 2]];
                i += 3;
                let sx = u16::from_le_bytes([body[i], body[i + 1]]) as usize;
                i += 2;
                let len = u16::from_le_bytes([body[i], body[i + 1]]) as usize;
                i += 2;
                log!("  [{opcode_n}] @({x},{y}) SURGICAL rgb={rgb:?} start={sx} len={len}");
                for xx in sx..sx + len {
                    wp!(xx, y, [rgb[0], rgb[1], rgb[2], current_alpha]);
                }
                x = sx + len;
                cache[hash_rgb(rgb)] = rgb;
            }
            0xF1 => {
                let count = u16::from_le_bytes([body[i], body[i + 1]]) as usize;
                i += 2;
                log!("  [{opcode_n}] @({x},{y}) CLONE_EXT×{count}");
                let mut rem = count;
                if x > 0 {
                    let row: Vec<[u8; 4]> = (x..width).map(|xx| rp!(xx, y - 1)).collect();
                    for (ii, xx) in (x..width).enumerate() {
                        wp!(xx, y, row[ii]);
                    }
                    x = 0;
                    y += 1;
                    rem = rem.saturating_sub(1);
                }
                for _ in 0..rem {
                    let row: Vec<[u8; 4]> = (0..width).map(|xx| rp!(xx, y - 1)).collect();
                    for (ii, xx) in (0..width).enumerate() {
                        wp!(xx, y, row[ii]);
                    }
                    y += 1;
                }
            }
            0xF2 => {
                let count = u16::from_le_bytes([body[i], body[i + 1]]) as usize;
                i += 2;
                log!("  [{opcode_n}] @({x},{y}) SKIP_EXT×{count}");
                let mut rem = count;
                if x > 0 {
                    for xx in x..width {
                        wp!(xx, y, [0, 0, 0, 0]);
                    }
                    x = 0;
                    y += 1;
                    rem = rem.saturating_sub(1);
                }
                for _ in 0..rem {
                    for xx in 0..width {
                        wp!(xx, y, [0, 0, 0, 0]);
                    }
                    y += 1;
                }
            }
            0xF3 => {
                let dist = u16::from_le_bytes([body[i], body[i + 1]]) as usize;
                i += 2;
                let len = u16::from_le_bytes([body[i], body[i + 1]]) as usize;
                i += 2;
                let cur_pos = y * width + x;
                log!(
                    "  [{opcode_n}] @({x},{y}) LZ77 dist={dist} len={len} src_pos={}",
                    cur_pos - dist
                );
                for _ in 0..len {
                    let pos = y * width + x;
                    let src = pos - dist;
                    let sx = src % width;
                    let sy = src / width;
                    let rgba = rp!(sx, sy);
                    if in_range(y) && len <= 20 {
                        println!("           copy ({sx},{sy})={rgba:?} → ({x},{y})");
                    }
                    wp!(x, y, rgba);
                    cache[hash_rgb([rgba[0], rgba[1], rgba[2]])] = [rgba[0], rgba[1], rgba[2]];
                    x += 1;
                    if x >= width {
                        x = 0;
                        y += 1;
                    }
                }
            }
            0xF4 => {
                let dg = body[i] as i8;
                i += 1;
                let b2 = body[i];
                i += 1;
                let mut dr_rel = ((b2 >> 4) & 0x0F) as i8;
                let mut db_rel = (b2 & 0x0F) as i8;
                if dr_rel >= 8 {
                    dr_rel -= 16;
                }
                if db_rel >= 8 {
                    db_rel -= 16;
                }
                let (px, py) = if x > 0 {
                    (x - 1, y)
                } else {
                    (width - 1, y - 1)
                };
                let prev = rp!(px, py);
                let g = clamp(prev[1] as i16 + dg as i16);
                let r = clamp(prev[0] as i16 + dg as i16 + dr_rel as i16);
                let b = clamp(prev[2] as i16 + dg as i16 + db_rel as i16);
                let rgb = [r, g, b];
                log!(
                    "  [{opcode_n}] @({x},{y}) LUMA prev={prev:?} dg={dg} dr={dr_rel} db={db_rel} → rgb={rgb:?}"
                );
                wp!(x, y, [r, g, b, current_alpha]);
                cache[hash_rgb(rgb)] = rgb;
                x += 1;
                if x >= width {
                    x = 0;
                    y += 1;
                }
            }
            0xF5 => {
                // Ditto — for tracing we'd need to track last opcode; skip for now
                let count = u16::from_le_bytes([body[i], body[i + 1]]) as usize;
                i += 2;
                log!("  [{opcode_n}] @({x},{y}) DITTO×{count} (not traced)");
                // Just advance count positions (approximation — ditto applies last opcode)
            }
            0xFE => {
                let rgba = [body[i], body[i + 1], body[i + 2], body[i + 3]];
                i += 4;
                log!("  [{opcode_n}] @({x},{y}) RGBA_PIXEL {rgba:?}");
                wp!(x, y, rgba);
                cache[hash_rgb([rgba[0], rgba[1], rgba[2]])] = [rgba[0], rgba[1], rgba[2]];
                x += 1;
                if x >= width {
                    x = 0;
                    y += 1;
                }
            }
            0xFF => {
                let a = body[i];
                i += 1;
                log!("  [{opcode_n}] @({x},{y}) SET_ALPHA {a}");
                current_alpha = a;
            }
            _ => {
                eprintln!("INVALID opcode {op:#04x} at stream offset {}", i - 1);
                break;
            }
        }
    }
}
