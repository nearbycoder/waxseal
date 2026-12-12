//! Rasterises the brand SVGs into the icons each package format wants:
//! `packaging/icons/` gets PNGs (16–1024), `waxseal.icns` (macOS, via `iconutil`),
//! `waxseal.ico` (Windows, PNG-compressed entries), and the tray glyphs the app embeds
//! (`crates/waxseal/assets/tray-*.png`).

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};
use resvg::{tiny_skia, usvg};

fn load_svg(svg: &Path) -> Result<usvg::Tree> {
    let data = fs::read(svg).with_context(|| format!("reading {}", svg.display()))?;
    Ok(usvg::Tree::from_data(&data, &usvg::Options::default())?)
}

fn render_tree(tree: &usvg::Tree, size: u32) -> Result<Vec<u8>> {
    let mut pixmap = tiny_skia::Pixmap::new(size, size).context("pixmap")?;
    let scale = size as f32 / tree.size().width();
    resvg::render(tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(pixmap.encode_png()?)
}

/// Like `render_tree`, but tints every opaque pixel with `rgb` (for coloured tray variants).
fn render_tinted_tree(tree: &usvg::Tree, size: u32, rgb: [u8; 3]) -> Result<Vec<u8>> {
    let mut pixmap = tiny_skia::Pixmap::new(size, size).context("pixmap")?;
    let scale = size as f32 / tree.size().width();
    resvg::render(tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    for px in pixmap.pixels_mut() {
        let a = px.alpha();
        let c = |v: u8| ((v as u16 * a as u16) / 255) as u8;
        *px = tiny_skia::PremultipliedColorU8::from_rgba(c(rgb[0]), c(rgb[1]), c(rgb[2]), a).expect("premultiplied");
    }
    Ok(pixmap.encode_png()?)
}

fn write_ico(path: &Path, images: &[(u32, &[u8])]) -> Result<()> {
    let total: usize = 6 + 16 * images.len() + images.iter().map(|(_, p)| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in images {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in images {
        out.extend_from_slice(png);
    }
    fs::write(path, out)?;
    Ok(())
}

pub fn run(root: &Path) -> Result<()> {
    let brand = root.join("assets/brand");
    let icon_tree = load_svg(&brand.join("waxseal-icon.svg"))?;
    let tray_tree = load_svg(&brand.join("waxseal-tray.svg"))?;
    let mark_tree = load_svg(&brand.join("waxseal-mark.svg"))?;
    let out = root.join("packaging/icons");
    fs::create_dir_all(&out)?;
    // Rasterise each icon size once and reuse across PNGs, Windows .ico, and macOS .icns.
    let mut rendered: HashMap<u32, Vec<u8>> = HashMap::new();
    for size in [16, 24, 32, 48, 64, 128, 256, 512, 1024] {
        let png = render_tree(&icon_tree, size)?;
        fs::write(out.join(format!("icon-{size}.png")), &png)?;
        rendered.insert(size, png);
    }
    fs::write(out.join("mark-512.png"), render_tree(&mark_tree, 512)?)?;
    // Windows .ico
    let ico: Vec<(u32, &[u8])> = [16, 24, 32, 48, 64, 128, 256].iter().map(|&s| (s, rendered[&s].as_slice())).collect();
    write_ico(&out.join("waxseal.ico"), &ico)?;
    // macOS .icns through iconutil.
    if cfg!(target_os = "macos") {
        let set = out.join("waxseal.iconset");
        fs::create_dir_all(&set)?;
        for (name, size) in [
            ("icon_16x16", 16),
            ("icon_16x16@2x", 32),
            ("icon_32x32", 32),
            ("icon_32x32@2x", 64),
            ("icon_128x128", 128),
            ("icon_128x128@2x", 256),
            ("icon_256x256", 256),
            ("icon_256x256@2x", 512),
            ("icon_512x512", 512),
            ("icon_512x512@2x", 1024),
        ] {
            fs::write(set.join(format!("{name}.png")), &rendered[&size])?;
        }
        let status = Command::new("iconutil").args(["-c", "icns", "-o"]).arg(out.join("waxseal.icns")).arg(&set).status()?;
        anyhow::ensure!(status.success(), "iconutil failed");
        fs::remove_dir_all(&set)?;
    }
    // Tray glyphs the app embeds: a template (tinted by the OS on macOS), a light and a dark
    // variant for Windows/Linux trays, and a wax-red "recording" variant.
    let app_assets = root.join("crates/waxseal/assets");
    fs::create_dir_all(&app_assets)?;
    fs::write(app_assets.join("tray-template.png"), render_tree(&tray_tree, 44)?)?;
    fs::write(app_assets.join("tray-light.png"), render_tinted_tree(&tray_tree, 64, [0x1D, 0x1A, 0x16])?)?;
    fs::write(app_assets.join("tray-dark.png"), render_tinted_tree(&tray_tree, 64, [0xEF, 0xE8, 0xDC])?)?;
    fs::write(app_assets.join("tray-recording.png"), render_tinted_tree(&tray_tree, 64, [0xC4, 0x3B, 0x30])?)?;
    fs::write(app_assets.join("mark-256.png"), render_tree(&mark_tree, 256)?)?;
    println!("icons written to {} and {}", out.display(), app_assets.display());
    Ok(())
}
