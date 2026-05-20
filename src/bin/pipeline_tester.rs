use chisel::codec::{CslImage, PipelineConfig, PipelineStep, encode_csl_custom};
use std::time::Instant;

fn main() {
    let input = "test.png";
    let dyn_img = image::open(input).expect("failed to open input image");
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let image = CslImage::new(w as u16, h as u16, rgba.into_raw())
        .expect("failed to build internal image buffer");

    let configs = vec![
        (
            "Winner: S -> L -> C -> Lit -> P",
            PipelineConfig {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::LiteralRun,
                    PipelineStep::Paeth,
                ],
            },
        ),
        (
            "S -> L -> C -> P -> Lit",
            PipelineConfig {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Cache,
                    PipelineStep::Paeth,
                    PipelineStep::LiteralRun,
                ],
            },
        ),
        (
            "S -> L -> P -> C -> Lit",
            PipelineConfig {
                steps: vec![
                    PipelineStep::SolidRun,
                    PipelineStep::Lz77,
                    PipelineStep::Paeth,
                    PipelineStep::Cache,
                    PipelineStep::LiteralRun,
                ],
            },
        ),
        (
            "L -> S -> C -> Lit -> P",
            PipelineConfig {
                steps: vec![
                    PipelineStep::Lz77,
                    PipelineStep::SolidRun,
                    PipelineStep::Cache,
                    PipelineStep::LiteralRun,
                    PipelineStep::Paeth,
                ],
            },
        ),
    ];

    println!(
        "{:<40} | {:>10} | {:>10}",
        "Configuration", "Size (bytes)", "Time (ms)"
    );
    println!("{:-<40}-|-{:-<10}-|-{:-<10}", "", "", "");

    for (name, config) in configs {
        let start = Instant::now();
        let result = encode_csl_custom(&image, |_| {}, &config).expect("failed to encode");
        let duration = start.elapsed();
        println!(
            "{:<40} | {:>10} | {:>10}",
            name,
            result.len(),
            duration.as_millis()
        );
    }
}
