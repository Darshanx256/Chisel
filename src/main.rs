mod cli;

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use chisel::codec::{CslImage, decode_csl, encode_csl_v23};
use chisel::viewer;
use clap::Parser;
use image::{ColorType, ImageFormat};

use crate::cli::{Cli, Commands};

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Encode { input, output } => {
            validate_encode_input(&input)?;
            validate_output_extension(&output)?;

            let dyn_img = image::open(&input)
                .with_context(|| format!("failed to open input image {}", input.display()))?;
            let rgba = dyn_img.to_rgba8();
            let (w, h) = rgba.dimensions();
            if w == 0 || h == 0 || w > u16::MAX as u32 || h > u16::MAX as u32 {
                bail!("input dimensions must be in 1..=65535 (got {}x{})", w, h);
            }

            let image = CslImage::new(w as u16, h as u16, rgba.into_raw())
                .context("failed to build internal image buffer")?;

            println!("Encoding {} into {}...", input.display(), output.display());
            let pb = indicatif::ProgressBar::new(u64::from(w) * u64::from(h));
            pb.set_style(indicatif::ProgressStyle::default_bar()
                .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} ({eta})")
                .unwrap()
                .progress_chars("#>-"));

            let start = std::time::Instant::now();
            let csl = encode_csl_v23(&image, |pos| {
                pb.set_position(pos as u64);
            })
            .context("failed to encode CSL")?;
            pb.finish_and_clear();

            let duration = start.elapsed();
            fs::write(&output, &csl)
                .with_context(|| format!("failed writing output {}", output.display()))?;

            println!(
                "✅ Successfully encoded in {:.2?}. Result: {} bytes",
                duration,
                csl.len()
            );
        }
        Commands::Decode { input, output } => {
            let raw = fs::read(&input)
                .with_context(|| format!("failed reading input {}", input.display()))?;
            let decoded = decode_csl(&raw).context("failed to decode CSL stream")?;

            image::save_buffer_with_format(
                &output,
                &decoded.pixels,
                decoded.width.into(),
                decoded.height.into(),
                ColorType::Rgba8,
                ImageFormat::Png,
            )
            .with_context(|| format!("failed writing png {}", output.display()))?;
        }
        Commands::View { input } => {
            let raw = fs::read(&input)
                .with_context(|| format!("failed reading input {}", input.display()))?;
            let decoded = decode_csl(&raw).context("failed to decode CSL stream")?;
            viewer::view_image(&format!("Chisel Viewer - {}", input.display()), &decoded)?;
        }
    }

    Ok(())
}

fn validate_output_extension(path: &Path) -> Result<()> {
    if path.extension().and_then(|v| v.to_str()) == Some("csl") {
        return Ok(());
    }
    bail!("output path must end with .csl (got {})", path.display())
}

fn validate_encode_input(path: &Path) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .map(|v| v.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "jpg" || ext == "jpeg" || ext == "png" {
        return Ok(());
    }

    bail!(
        "encode input must be .jpg, .jpeg, or .png (got {})",
        path.display()
    )
}
