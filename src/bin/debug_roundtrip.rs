/// debug_roundtrip — Encode a PNG → CSL → PNG, then:
///   • Print opcode telemetry (counts per opcode class)
///   • Print first N pixel mismatches
///   • Save a diff image (red = mismatch, green = match, black = transparent)
///
/// Usage:  cargo run --bin debug_roundtrip -- path/to/input.png [diff_out.png]
use std::path::PathBuf;

use chisel::codec::{CslImage, decode_csl, encode_csl};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: {} <input.png> [diff_out.png]", args[0]);
        std::process::exit(1);
    }
    let input_path = PathBuf::from(&args[1]);
    let diff_path = if args.len() >= 3 {
        PathBuf::from(&args[2])
    } else {
        PathBuf::from("diff_out.png")
    };

    // ── Load ────────────────────────────────────────────────────────────────
    let dyn_img = image::open(&input_path)
        .unwrap_or_else(|e| panic!("failed to open {}: {e}", input_path.display()));
    let rgba_img = dyn_img.to_rgba8();
    let (w, h) = rgba_img.dimensions();
    let orig_pixels = rgba_img.into_raw();

    println!("Input: {} ({}×{})", input_path.display(), w, h);
    println!("Raw RGBA size: {} bytes", orig_pixels.len());

    // ── Encode ──────────────────────────────────────────────────────────────
    let src_image = CslImage::new(w as u16, h as u16, orig_pixels.clone()).unwrap();
    let csl_bytes = encode_csl(&src_image, |_| {}).unwrap();
    println!(
        "Encoded CSL size: {} bytes  (PNG baseline {:.1}%)",
        csl_bytes.len(),
        csl_bytes.len() as f64 / orig_pixels.len() as f64 * 100.0
    );

    // ── Telemetry ───────────────────────────────────────────────────────────
    print_telemetry(&csl_bytes, w as usize, h as usize);

    // ── Decode ──────────────────────────────────────────────────────────────
    let decoded = decode_csl(&csl_bytes).unwrap();
    let dec_pixels = &decoded.pixels;

    // ── Pixel diff ──────────────────────────────────────────────────────────
    let mut mismatches = 0usize;
    let mut diff_rgba = vec![0u8; w as usize * h as usize * 4];

    for i in 0..(w as usize * h as usize) {
        let o = i * 4;
        let orig = &orig_pixels[o..o + 4];
        let dec = &dec_pixels[o..o + 4];
        if orig != dec {
            mismatches += 1;
            // Red pixel in diff image
            diff_rgba[o] = 255;
            diff_rgba[o + 1] = 0;
            diff_rgba[o + 2] = 0;
            diff_rgba[o + 3] = 255;
            if mismatches <= 20 {
                let px = i % w as usize;
                let py = i / w as usize;
                println!("  MISMATCH @ ({px},{py}): orig={orig:?} dec={dec:?}");
            }
        } else if orig[3] > 0 {
            // Green = visible, correct
            diff_rgba[o] = 0;
            diff_rgba[o + 1] = 200;
            diff_rgba[o + 2] = 0;
            diff_rgba[o + 3] = 100;
        }
        // transparent correct → stays black transparent (already 0)
    }

    println!(
        "\nTotal mismatched pixels: {mismatches} / {} ({:.4}%)",
        w as usize * h as usize,
        mismatches as f64 / (w as usize * h as usize) as f64 * 100.0
    );

    // ── Save diff image ──────────────────────────────────────────────────────
    image::save_buffer_with_format(
        &diff_path,
        &diff_rgba,
        w,
        h,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .unwrap();
    println!("Diff image saved to: {}", diff_path.display());

    if mismatches > 0 {
        std::process::exit(1);
    }
}

// ── Opcode telemetry ─────────────────────────────────────────────────────────

fn print_telemetry(stream: &[u8], _w: usize, _h: usize) {
    // Skip 8-byte header
    if stream.len() < 8 {
        println!("Stream too short for header");
        return;
    }
    let body = &stream[8..];

    let mut i = 0;
    let mut tel = Telemetry::default();

    while i < body.len() {
        let op = body[i];
        i += 1;
        match op {
            0x00..=0x3F => {
                tel.clone_rows += 1;
            }
            0x40..=0x7F => {
                tel.skip_rows += 1;
            }
            0x80..=0x9F => {
                tel.cache_hits += 1;
            }
            0xA0..=0xBF => {
                tel.segment_runs += 1;
                let _len = (op - 0xA0) as usize + 1;
                i += 3; // RGB
            }
            0xC0..=0xCF => {
                tel.raw_runs += 1;
                let _len = (op - 0xC0) as usize + 1;
                i += 3; // RGB
            }
            0xD0..=0xDF => {
                tel.z_deltas += 1;
            }
            0xE0 => {
                tel.newlines += 1;
            }
            0xE1 => {
                tel.newline_resets += 1;
            }
            0xE2..=0xEF => {
                tel.reserved += 1;
            }
            0xF0 => {
                tel.surgical += 1;
                i += 3 + 2 + 2; // RGB + x + len
            }
            0xF1 => {
                tel.clone_rows_ext += 1;
                i += 2; // count
            }
            0xF2 => {
                tel.skip_rows_ext += 1;
                i += 2; // count
            }
            0xF3 => {
                tel.lz77 += 1;
                i += 4; // dist + len
            }
            0xF4 => {
                tel.luma_shifts += 1;
                i += 2; // dg + b2
            }
            0xF5 => {
                tel.dittos += 1;
                i += 2; // count
            }
            0xFE => {
                tel.rgba_pixels += 1;
                i += 4; // RGBA
            }
            0xFF => {
                tel.alpha_changes += 1;
                i += 1; // new alpha
            }
            _ => {
                tel.invalid += 1;
            }
        }
    }

    let total = tel.total();
    println!("\n── Opcode Telemetry ──────────────────────────────────────────");
    println!(
        "  Clone rows     (00-3F/F1): {:>8} ({:.2}%)",
        tel.clone_rows + tel.clone_rows_ext,
        (tel.clone_rows + tel.clone_rows_ext) as f64 / total as f64 * 100.0
    );
    println!(
        "  Skip rows      (40-7F/F2): {:>8} ({:.2}%)",
        tel.skip_rows + tel.skip_rows_ext,
        (tel.skip_rows + tel.skip_rows_ext) as f64 / total as f64 * 100.0
    );
    println!(
        "  Cache hits     (80-9F)   : {:>8} ({:.2}%)",
        tel.cache_hits,
        tel.cache_hits as f64 / total as f64 * 100.0
    );
    println!(
        "  Segment runs   (A0-BF)   : {:>8} ({:.2}%)",
        tel.segment_runs,
        tel.segment_runs as f64 / total as f64 * 100.0
    );
    println!(
        "  Raw runs       (C0-CF)   : {:>8} ({:.2}%)",
        tel.raw_runs,
        tel.raw_runs as f64 / total as f64 * 100.0
    );
    println!(
        "  Z-deltas       (D0-DF)   : {:>8} ({:.2}%)",
        tel.z_deltas,
        tel.z_deltas as f64 / total as f64 * 100.0
    );
    println!(
        "  Newline        (E0)      : {:>8} ({:.2}%)",
        tel.newlines,
        tel.newlines as f64 / total as f64 * 100.0
    );
    println!(
        "  Newline+reset  (E1)      : {:>8} ({:.2}%)",
        tel.newline_resets,
        tel.newline_resets as f64 / total as f64 * 100.0
    );
    println!(
        "  Surgical fill  (F0)      : {:>8} ({:.2}%)",
        tel.surgical,
        tel.surgical as f64 / total as f64 * 100.0
    );
    println!(
        "  LZ77           (F3)      : {:>8} ({:.2}%)",
        tel.lz77,
        tel.lz77 as f64 / total as f64 * 100.0
    );
    println!(
        "  Luma shift     (F4)      : {:>8} ({:.2}%)",
        tel.luma_shifts,
        tel.luma_shifts as f64 / total as f64 * 100.0
    );
    println!(
        "  Ditto          (F5)      : {:>8} ({:.2}%)",
        tel.dittos,
        tel.dittos as f64 / total as f64 * 100.0
    );
    println!(
        "  RGBA pixel     (FE)      : {:>8} ({:.2}%)",
        tel.rgba_pixels,
        tel.rgba_pixels as f64 / total as f64 * 100.0
    );
    println!(
        "  Alpha set      (FF)      : {:>8} ({:.2}%)",
        tel.alpha_changes,
        tel.alpha_changes as f64 / total as f64 * 100.0
    );
    if tel.invalid > 0 {
        println!("  ⚠ INVALID opcodes       : {:>8}", tel.invalid);
    }
    println!("  ─────────────────────────────────────────────────────────");
    println!("  Total opcodes            : {:>8}", total);
    println!();
}

#[derive(Default)]
struct Telemetry {
    clone_rows: usize,
    clone_rows_ext: usize,
    skip_rows: usize,
    skip_rows_ext: usize,
    cache_hits: usize,
    segment_runs: usize,
    raw_runs: usize,
    z_deltas: usize,
    newlines: usize,
    newline_resets: usize,
    surgical: usize,
    lz77: usize,
    luma_shifts: usize,
    dittos: usize,
    rgba_pixels: usize,
    alpha_changes: usize,
    reserved: usize,
    invalid: usize,
}

impl Telemetry {
    fn total(&self) -> usize {
        self.clone_rows
            + self.clone_rows_ext
            + self.skip_rows
            + self.skip_rows_ext
            + self.cache_hits
            + self.segment_runs
            + self.raw_runs
            + self.z_deltas
            + self.newlines
            + self.newline_resets
            + self.surgical
            + self.lz77
            + self.luma_shifts
            + self.dittos
            + self.rgba_pixels
            + self.alpha_changes
            + self.reserved
            + self.invalid
    }
}
