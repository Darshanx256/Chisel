use chisel::codec::CslImage;
use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PipelineStep {
    Lz77,
    Cache,
    SolidRun,
    Paeth,
    LiteralRun,
    PackedLiteral,
    MultiPredictor,
}

pub struct Config {
    pub steps: Vec<PipelineStep>,
    pub min_lz_len: usize,
    pub min_solid_len: usize,
    pub max_lz_depth: usize,
    pub use_ycocg: bool,
    pub use_scanline: bool,
    pub use_delta_lit: bool,
    pub mode: PrefixMode,
    pub improved_paeth: bool,
    pub use_grayscale: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixMode {
    V20,
    V21,
    V22,
}

fn op_prefix_bits(op: u8, mode: PrefixMode) -> usize {
    if mode == PrefixMode::V21 || mode == PrefixMode::V22 {
        return (match op {
            0xED => 1,
            0xC0 => 2,
            0xC1..=0xCF => 7,
            0x80..=0x9F => 9,
            0xA0..=0xBF => 10,
            0xF8 => 5,
            0xFF => 5, // Plan A: 5-bit AlphaUpdate
            _ => 13,
        }) as usize;
    }
    (match op {
        0xED => 1,
        0xD0..=0xDF => 6,
        0x80..=0x9F => 8,
        0xA0..=0xBF => 9,
        _ => 12,
    }) as usize
}

fn transform_ycocg_r(pixels: &mut [[u8; 4]]) {
    for p in pixels.iter_mut() {
        let r = p[0] as i16;
        let g = p[1] as i16;
        let b = p[2] as i16;
        let co = r - b;
        let t = b + (co >> 1);
        let cg = g - t;
        let y = t + (cg >> 1);
        p[0] = cg as u8;
        p[1] = y as u8;
        p[2] = co as u8;
    }
}

fn elias_gamma_bits(v: u32) -> usize {
    let n = v + 1;
    let l = 31 - n.leading_zeros();
    (l * 2 + 1) as usize
}

fn signed_to_unsigned(v: i16) -> u32 {
    if v >= 0 {
        (v as u32) * 2
    } else {
        (v.abs() as u32) * 2 - 1
    }
}

fn literal_payload_bits(rgb: [u8; 3], _mode: PrefixMode, use_grayscale: bool) -> usize {
    if use_grayscale && rgb[0] == rgb[1] && rgb[1] == rgb[2] {
        8
    } else {
        24
    }
}

fn is_grayscale(pixels: &[[u8; 4]]) -> bool {
    pixels.iter().all(|p| p[0] == p[1] && p[1] == p[2])
}

fn literal_single_bits(rgb: [u8; 3], mode: PrefixMode, use_grayscale: bool) -> usize {
    let op = if mode == PrefixMode::V21 { 0xC0 } else { 0xD0 };
    op_prefix_bits(op, mode) + literal_payload_bits(rgb, mode, use_grayscale)
}

struct Stats {
    counts: HashMap<String, usize>,
    bits: HashMap<String, usize>,
}

impl Stats {
    fn new() -> Self {
        Self {
            counts: HashMap::new(),
            bits: HashMap::new(),
        }
    }
    fn record(&mut self, op: &str, bits: usize) {
        *self.counts.entry(op.to_string()).or_default() += 1;
        *self.bits.entry(op.to_string()).or_default() += bits;
    }
}

fn experimental_encode(
    image: &CslImage,
    config: &Config,
    use_grayscale: bool,
    is_grayscale_image: bool,
) -> (Vec<u8>, Stats) {
    let width = image.width as usize;
    let height = image.height as usize;
    let total = width * height;
    let mut stats = Stats::new();
    let mut order = Vec::with_capacity(total);
    if config.use_scanline {
        for y in 0..height {
            for x in 0..width {
                order.push((x, y));
            }
        }
    } else {
        let mut mi = 0;
        while order.len() < total {
            let mut x = 0;
            let mut y = 0;
            for i in 0..16 {
                x |= ((mi >> (2 * i)) & 1) << i;
                y |= ((mi >> (2 * i + 1)) & 1) << i;
            }
            if x < width && y < height {
                order.push((x, y));
            }
            mi += 1;
        }
    }
    let mut flat = Vec::with_capacity(total);
    for &(tx, ty) in &order {
        let idx = (ty * width + tx) * 4;
        flat.push([
            image.pixels[idx],
            image.pixels[idx + 1],
            image.pixels[idx + 2],
            image.pixels[idx + 3],
        ]);
    }
    if config.use_ycocg {
        transform_ycocg_r(&mut flat);
    }
    let mut rank = vec![0usize; total];
    for (idx, &(tx, ty)) in order.iter().enumerate() {
        rank[ty * width + tx] = idx;
    }
    let mut current_alpha = 255u8;
    let mut cache: [[u8; 4]; 32] = [[0, 0, 0, 0]; 32];
    let mut window: HashMap<u32, Vec<usize>> = HashMap::with_capacity(65536);
    let mut count = 0usize;
    let mut total_bits = 0;

    while count < total {
        let pos = count;
        let p = flat[pos];
        let rgb = [p[0], p[1], p[2]];

        let mut step_done = false;
        for step in &config.steps {
            match step {
                PipelineStep::Lz77 => {
                    let mut match_found = None;
                    if pos + 4 <= total {
                        let mut h = 0u32;
                        for i in 0..4 {
                            h = h
                                .wrapping_mul(31)
                                .wrapping_add(u32::from_le_bytes(flat[pos + i]));
                        }
                        if let Some(bucket) = window.get(&h) {
                            let mut sc = 0;
                            for &mpos in bucket.iter().rev() {
                                if sc >= config.max_lz_depth {
                                    break;
                                }
                                sc += 1;
                                let dist = pos - mpos;
                                if dist > 65535 {
                                    continue;
                                }
                                let mut len = 4;
                                while pos + len < total
                                    && len < dist
                                    && flat[pos + len] == flat[mpos + len]
                                    && len < 65535
                                {
                                    len += 1;
                                }
                                if len >= config.min_lz_len {
                                    let lz_bits = op_prefix_bits(0xF3, config.mode)
                                        + elias_gamma_bits(dist as u32)
                                        + elias_gamma_bits(len as u32);
                                    let mut fallback_bits = 0;
                                    for i in 0..len {
                                        let lp = flat[pos + i];
                                        let mut fb = literal_single_bits(
                                            [lp[0], lp[1], lp[2]],
                                            config.mode,
                                            use_grayscale,
                                        );
                                        if lp[3] != current_alpha {
                                            fb += op_prefix_bits(0xFF, config.mode) + 8;
                                        }
                                        fallback_bits += fb;
                                    }
                                    if (fallback_bits as i64) - (lz_bits as i64) > 0 {
                                        match_found = Some((dist, len));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    if let Some((dist, len)) = match_found {
                        let b = op_prefix_bits(0xF3, config.mode)
                            + elias_gamma_bits(dist as u32)
                            + elias_gamma_bits(len as u32);
                        stats.record("LZ77", b);
                        total_bits += b;
                        for i in 0..len {
                            let lp = flat[pos + i];
                            let h = ((lp[0] as u32).wrapping_mul(3)
                                ^ (lp[1] as u32).wrapping_mul(5)
                                ^ (lp[2] as u32).wrapping_mul(7)
                                ^ (lp[3] as u32).wrapping_mul(11))
                                & 31;
                            cache[h as usize] = lp;
                            current_alpha = lp[3];
                        }
                        count += len;
                        step_done = true;
                        break;
                    }
                }
                PipelineStep::SolidRun => {
                    let mut sl = 1usize;
                    while pos + sl < total && flat[pos + sl] == p && sl < 32 {
                        sl += 1;
                    }
                    if sl >= 2 {
                        // Hybrid Solid: 24 bits if alpha matches, 32 bits if not.
                        let payload_bits = if p[3] == current_alpha { 24 } else { 32 };
                        let b = op_prefix_bits(0xA0, config.mode) + payload_bits;
                        stats.record("SolidShort", b);
                        total_bits += b;
                        for _ in 0..sl {
                            let h = ((p[0] as u32).wrapping_mul(3)
                                ^ (p[1] as u32).wrapping_mul(5)
                                ^ (p[2] as u32).wrapping_mul(7)
                                ^ (p[3] as u32).wrapping_mul(11))
                                & 31;
                            cache[h as usize] = p;
                        }
                        current_alpha = p[3];
                        count += sl;
                        step_done = true;
                        break;
                    }
                }
                PipelineStep::Cache => {
                    let h = ((p[0] as u32).wrapping_mul(3)
                        ^ (p[1] as u32).wrapping_mul(5)
                        ^ (p[2] as u32).wrapping_mul(7)
                        ^ (p[3] as u32).wrapping_mul(11))
                        & 31;
                    if cache[h as usize] == p {
                        let b = op_prefix_bits(0x80, config.mode);
                        stats.record("CacheHit", b);
                        total_bits += b;
                        current_alpha = p[3];
                        count += 1;
                        step_done = true;
                        break;
                    }
                }
                PipelineStep::Paeth => {
                    let (tx, ty) = order[pos];
                    if tx > 0 || ty > 0 {
                        let left = if tx > 0 && rank[ty * width + (tx - 1)] < pos {
                            flat[rank[ty * width + (tx - 1)]]
                        } else {
                            [0, 0, 0, 0]
                        };
                        let top = if ty > 0 && rank[(ty - 1) * width + tx] < pos {
                            flat[rank[(ty - 1) * width + tx]]
                        } else {
                            [0, 0, 0, 0]
                        };
                        let topleft = if tx > 0 && ty > 0 && rank[(ty - 1) * width + (tx - 1)] < pos
                        {
                            flat[rank[(ty - 1) * width + (tx - 1)]]
                        } else {
                            [0, 0, 0, 0]
                        };
                        let mut pr = [0u8; 4];
                        for i in 0..4 {
                            let pa = (top[i] as i16 - topleft[i] as i16).abs();
                            let pb = (left[i] as i16 - topleft[i] as i16).abs();
                            let pc = (left[i] as i16 + top[i] as i16 - 2 * topleft[i] as i16).abs();
                            pr[i] = if pa <= pb && pa <= pc {
                                left[i]
                            } else if pb <= pc {
                                top[i]
                            } else {
                                topleft[i]
                            };
                        }
                        let dg = rgb[1] as i16 - pr[1] as i16;
                        let (dr, db) = if config.improved_paeth {
                            (
                                (rgb[0] as i16 - rgb[1] as i16) - (pr[0] as i16 - pr[1] as i16),
                                (rgb[2] as i16 - rgb[1] as i16) - (pr[2] as i16 - pr[1] as i16),
                            )
                        } else {
                            (rgb[0] as i16 - rgb[1] as i16, rgb[2] as i16 - rgb[1] as i16)
                        };
                        let da = p[3] as i16 - pr[3] as i16;
                        let mut eb = op_prefix_bits(0xED, config.mode)
                            + elias_gamma_bits(signed_to_unsigned(dg))
                            + elias_gamma_bits(signed_to_unsigned(dr))
                            + elias_gamma_bits(signed_to_unsigned(db));
                        if config.mode == PrefixMode::V22 {
                            eb += elias_gamma_bits(signed_to_unsigned(da));
                        }

                        let mut literal_bits = literal_single_bits(rgb, config.mode, use_grayscale);
                        if p[3] != current_alpha && config.mode != PrefixMode::V22 {
                            literal_bits += op_prefix_bits(0xFF, config.mode) + 8;
                        }

                        if eb < literal_bits {
                            stats.record("Paeth", eb);
                            total_bits += eb;
                            let h = ((p[0] as u32).wrapping_mul(3)
                                ^ (p[1] as u32).wrapping_mul(5)
                                ^ (p[2] as u32).wrapping_mul(7)
                                ^ (p[3] as u32).wrapping_mul(11))
                                & 31;
                            cache[h as usize] = p;
                            current_alpha = p[3];
                            count += 1;
                            step_done = true;
                            break;
                        }
                    }
                }
                PipelineStep::LiteralRun => {
                    if p[3] != current_alpha {
                        let ab = op_prefix_bits(0xFF, config.mode) + 8;
                        stats.record("AlphaUpdate", ab);
                        total_bits += ab;
                        current_alpha = p[3];
                    }
                    let mut run = 0usize;
                    let mut temp_pos = pos;
                    while temp_pos < total && run < 15 && flat[temp_pos][3] == current_alpha {
                        run += 1;
                        temp_pos += 1;
                    }
                    if run >= 4 {
                        let op_base = if config.mode == PrefixMode::V21 {
                            0xC0
                        } else {
                            0xD0
                        };
                        let mut b = op_prefix_bits(op_base + (run as u8 - 1), config.mode);
                        for i in 0..run {
                            let lp = flat[pos + i];
                            b += literal_payload_bits(
                                [lp[0], lp[1], lp[2]],
                                config.mode,
                                use_grayscale,
                            );
                        }
                        stats.record("LiteralRun", b);
                        total_bits += b;
                        for i in 0..run {
                            let lp = flat[pos + i];
                            let h = ((lp[0] as u32).wrapping_mul(3)
                                ^ (lp[1] as u32).wrapping_mul(5)
                                ^ (lp[2] as u32).wrapping_mul(7)
                                ^ (lp[3] as u32).wrapping_mul(11))
                                & 31;
                            cache[h as usize] = lp;
                        }
                        count += run;
                        step_done = true;
                        break;
                    }
                }
                _ => {}
            }
        }

        if !step_done {
            if p[3] != current_alpha {
                let ab = op_prefix_bits(0xFF, config.mode) + 8;
                stats.record("AlphaUpdate", ab);
                total_bits += ab;
                current_alpha = p[3];
            }
            let b = literal_single_bits(rgb, config.mode, use_grayscale);
            stats.record("LiteralSingle", b);
            total_bits += b;
            let h = ((p[0] as u32).wrapping_mul(3)
                ^ (p[1] as u32).wrapping_mul(5)
                ^ (p[2] as u32).wrapping_mul(7)
                ^ (p[3] as u32).wrapping_mul(11))
                & 31;
            cache[h as usize] = p;
            count += 1;
        }
        if pos + 4 <= total {
            let mut wh = 0u32;
            for j in 0..4 {
                wh = wh
                    .wrapping_mul(31)
                    .wrapping_add(u32::from_le_bytes(flat[pos + j]));
            }
            window.entry(wh).or_default().push(pos);
        }
    }
    if is_grayscale_image {
        total_bits += op_prefix_bits(0xF8, config.mode) + 1;
    }
    (vec![0; (total_bits + 7) / 8], stats)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let input = if args.len() > 1 { &args[1] } else { "z.png" };
    let dyn_img = image::open(input).expect("failed to open input image");
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();

    let mut constant_alpha = true;
    let first_alpha = rgba.get_pixel(0, 0)[3];
    for p in rgba.pixels() {
        if p[3] != first_alpha {
            constant_alpha = false;
            break;
        }
    }
    println!("Image dimensions: {}x{}", w, h);
    println!(
        "Constant alpha: {} (value: {})",
        constant_alpha, first_alpha
    );

    let image = CslImage::new(w as u16, h as u16, rgba.clone().into_raw()).unwrap();

    let flat_pixels: Vec<[u8; 4]> = rgba.pixels().map(|p| [p[0], p[1], p[2], p[3]]).collect();
    let is_grayscale_image = is_grayscale(&flat_pixels);
    println!("Grayscale: {}", is_grayscale_image);
    if is_grayscale_image {
        println!("(Grayscale mode will use 8-bit Y instead of 24-bit RGB for grayscale pixels)");
    }

    let configs = vec![
        (
            "V21 Baseline (Morton)",
            Config {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::Paeth,
                    PipelineStep::LiteralRun,
                ],
                min_lz_len: 12,
                min_solid_len: 8,
                max_lz_depth: 2048,
                use_ycocg: false,
                use_scanline: false,
                use_delta_lit: false,
                mode: PrefixMode::V21,
                improved_paeth: false,
                use_grayscale: false,
            },
        ),
        (
            "V21 Baseline + Grayscale",
            Config {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::Paeth,
                    PipelineStep::LiteralRun,
                ],
                min_lz_len: 12,
                min_solid_len: 8,
                max_lz_depth: 2048,
                use_ycocg: false,
                use_scanline: false,
                use_delta_lit: false,
                mode: PrefixMode::V21,
                improved_paeth: false,
                use_grayscale: true,
            },
        ),
        (
            "V21 Improved Paeth (Morton)",
            Config {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::Paeth,
                    PipelineStep::LiteralRun,
                ],
                min_lz_len: 12,
                min_solid_len: 8,
                max_lz_depth: 2048,
                use_ycocg: false,
                use_scanline: false,
                use_delta_lit: false,
                mode: PrefixMode::V21,
                improved_paeth: true,
                use_grayscale: false,
            },
        ),
        (
            "V21 Improved Paeth + Grayscale",
            Config {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::Paeth,
                    PipelineStep::LiteralRun,
                ],
                min_lz_len: 12,
                min_solid_len: 8,
                max_lz_depth: 2048,
                use_ycocg: false,
                use_scanline: false,
                use_delta_lit: false,
                mode: PrefixMode::V21,
                improved_paeth: true,
                use_grayscale: true,
            },
        ),
        (
            "V21 YCoCg (Morton)",
            Config {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::Paeth,
                    PipelineStep::LiteralRun,
                ],
                min_lz_len: 12,
                min_solid_len: 8,
                max_lz_depth: 2048,
                use_ycocg: true,
                use_scanline: false,
                use_delta_lit: false,
                mode: PrefixMode::V21,
                improved_paeth: false,
                use_grayscale: false,
            },
        ),
        (
            "V21 Improved Paeth YCoCg (Morton)",
            Config {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::Paeth,
                    PipelineStep::LiteralRun,
                ],
                min_lz_len: 12,
                min_solid_len: 8,
                max_lz_depth: 2048,
                use_ycocg: true,
                use_scanline: false,
                use_delta_lit: false,
                mode: PrefixMode::V21,
                improved_paeth: true,
                use_grayscale: false,
            },
        ),
        (
            "V22 Predictive Alpha (Morton)",
            Config {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::Paeth,
                    PipelineStep::LiteralRun,
                ],
                min_lz_len: 12,
                min_solid_len: 8,
                max_lz_depth: 2048,
                use_ycocg: false,
                use_scanline: false,
                use_delta_lit: false,
                mode: PrefixMode::V22,
                improved_paeth: false,
                use_grayscale: false,
            },
        ),
        (
            "V22 Predictive Alpha YCoCg (Morton)",
            Config {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::Paeth,
                    PipelineStep::LiteralRun,
                ],
                min_lz_len: 12,
                min_solid_len: 8,
                max_lz_depth: 2048,
                use_ycocg: true,
                use_scanline: false,
                use_delta_lit: false,
                mode: PrefixMode::V22,
                improved_paeth: true,
                use_grayscale: false,
            },
        ),
    ];

    println!(
        "{:<30} | {:>12} | {:>10}",
        "Configuration", "Size (bits)", "Time (ms)"
    );
    println!("{:-<30}-|-{:-<12}-|-{:-<10}", "", "", "");

    let mut best_bits = usize::MAX;
    let mut best_name = "";
    let mut best_stats = Stats::new();

    for (name, config) in &configs {
        let start = Instant::now();
        let use_grayscale = config.use_grayscale && is_grayscale_image;
        let (_, stats) = experimental_encode(&image, &config, use_grayscale, is_grayscale_image);
        let duration = start.elapsed();
        let mut total_bits: usize = stats.bits.values().sum();
        if is_grayscale_image {
            total_bits += op_prefix_bits(0xF8, config.mode) + 1;
        }
        println!(
            "{:<30} | {:>12} | {:>10}",
            name,
            total_bits,
            duration.as_millis()
        );

        if total_bits < best_bits {
            best_bits = total_bits;
            best_name = name;
            best_stats = stats;
        }
    }

    println!("\nOpcode Statistics for Winner ({}):", best_name);
    let mut sorted: Vec<_> = best_stats.counts.iter().collect();
    sorted.sort_by_key(|&(_, c)| std::cmp::Reverse(*c));
    for (op, count) in sorted {
        let b = best_stats.bits[op];
        println!(
            "  {:<15}: {:>8} occurrences, {:>10} bits ({:>5.2}%)",
            op,
            count,
            b,
            (b as f64 / best_bits as f64) * 100.0
        );
    }

    println!("\nWinner: {} with {} bits", best_name, best_bits);
}
