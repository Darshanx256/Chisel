use chisel::codec::{CslImage, encode_csl_v23};
use image::{ImageEncoder, RgbaImage};

fn main() {
    println!("| Image Type | Dimensions | PNG Size | QOI Size | CSL v23 Size | CSL vs PNG | CSL vs QOI |");
    println!("|---|---|---|---|---|---|---|");

    run_bench("Flat Color", 1024, 1024, |_x, _y| {
        [255, 128, 64, 255]
    });

    run_bench("Alpha Gradient", 512, 512, |x, _y| {
        let a = (x as f32 / 511.0 * 255.0) as u8;
        [100, 150, 200, a]
    });

    run_bench("Checkerboard", 512, 512, |x, y| {
        let c = if ((x / 32) + (y / 32)) % 2 == 0 { 255 } else { 0 };
        [c, c, c, 255]
    });

    // Simple pseudo-random white noise without needing the `rand` crate
    let mut state = 0x12345678u32;
    let mut next_rand = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state & 0xFF) as u8
    };

    run_bench("White Noise", 256, 256, |_x, _y| {
        [next_rand(), next_rand(), next_rand(), 255]
    });

    run_bench("Horizontal Stripes", 512, 512, |_x, y| {
        let c = if (y / 8) % 2 == 0 { 200 } else { 50 };
        [c, c, 255, 255]
    });
}

fn run_bench<F>(name: &str, w: u32, h: u32, mut f: F)
where
    F: FnMut(u32, u32) -> [u8; 4],
{
    let mut rgba = RgbaImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            rgba.put_pixel(x, y, image::Rgba(f(x, y)));
        }
    }

    // Encode PNG
    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
    encoder.write_image(&rgba, w, h, image::ColorType::Rgba8.into()).unwrap();
    let png_size = png_bytes.len();

    // Encode QOI
    let mut qoi_bytes = Vec::new();
    let encoder = image::codecs::qoi::QoiEncoder::new(&mut qoi_bytes);
    encoder.write_image(&rgba, w, h, image::ColorType::Rgba8.into()).unwrap();
    let qoi_size = qoi_bytes.len();

    // Encode CSL
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for p in rgba.pixels() {
        pixels.extend_from_slice(&p.0);
    }
    let csl_img = CslImage::new(w as u16, h as u16, pixels).unwrap();
    let csl_bytes = encode_csl_v23(&csl_img, |_| {}).unwrap();
    let csl_size = csl_bytes.len();

    let vs_png = (csl_size as f64 / png_size as f64) * 100.0;
    let vs_qoi = (csl_size as f64 / qoi_size as f64) * 100.0;

    println!(
        "| {} | {}x{} | {} bytes | {} bytes | {} bytes | {:.1}% | {:.1}% |",
        name, w, h, png_size, qoi_size, csl_size, vs_png, vs_qoi
    );
}
