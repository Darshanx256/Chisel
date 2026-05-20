use anyhow::{Context, Result};
use minifb::{Key, Scale, Window, WindowOptions};

use crate::codec::CslImage;

pub fn view_image(title: &str, image: &CslImage) -> Result<()> {
    let width = image.width as usize;
    let height = image.height as usize;

    let scale = if width > 1600 || height > 900 {
        Scale::FitScreen
    } else {
        Scale::X1
    };

    let mut window = Window::new(
        title,
        width,
        height,
        WindowOptions {
            resize: true,
            scale,
            ..WindowOptions::default()
        },
    )
    .context("failed to create viewer window")?;

    window.set_target_fps(60);

    let frame = rgba_to_display_u32(&image.pixels, width, height);

    while window.is_open() && !window.is_key_down(Key::Escape) {
        window
            .update_with_buffer(&frame, width, height)
            .context("failed to update window framebuffer")?;
    }

    Ok(())
}

fn rgba_to_display_u32(rgba: &[u8], width: usize, height: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(width * height);

    for y in 0..height {
        for x in 0..width {
            let offset = ((y * width) + x) * 4;
            let sr = rgba[offset];
            let sg = rgba[offset + 1];
            let sb = rgba[offset + 2];
            let sa = rgba[offset + 3];

            let checker = if ((x / 8) + (y / 8)) % 2 == 0 {
                [210u8, 210u8, 210u8]
            } else {
                [160u8, 160u8, 160u8]
            };

            let r = alpha_blend(sr, checker[0], sa);
            let g = alpha_blend(sg, checker[1], sa);
            let b = alpha_blend(sb, checker[2], sa);

            out.push((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b));
        }
    }

    out
}

fn alpha_blend(src: u8, bg: u8, alpha: u8) -> u8 {
    let a = u16::from(alpha);
    let inv = 255u16.saturating_sub(a);
    (((u16::from(src) * a) + (u16::from(bg) * inv) + 127) / 255) as u8
}
