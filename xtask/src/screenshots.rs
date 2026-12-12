//! `cargo xtask screenshots [--bin <waxseal>] [--out docs/images] [--ci-platform <macos|windows|linux>] [--skip-gif]`
//!
//! Single documented command that regenerates every documentation and website screenshot from
//! Waxseal's deterministic fictional sample scenes (`crates/waxseal/src/scenes.rs`).
//!
//! - Renders light and dark variants at 980×680 @ 2× (1960×1360) and optimises PNGs with
//!   `ffmpeg` when available so every image stays well under 300 KB.
//! - Generates `workflow.gif` (a short animated walkthrough of the main workflow) when `ffmpeg`
//!   is available and `--ci-platform` is not set.
//! - Generates the 1280×640 GitHub social preview `social-preview.png` embedding the real
//!   `library-light.png` capture via `resvg`.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64_STD;

/// Full documentation + website scene set (each rendered in light and dark).
const DOC_SCENES: &[&str] = &[
    "library",
    "consent",
    "consent-confirmed",
    "recording",
    "transcript",
    "search",
    "templates",
    "export-menu",
    "details",
    "settings",
    "therapy",
    "consulting",
    "interview",
    "advisor",
    "lecture",
    "dap",
    "sales",
    "general",
    "onboarding-welcome",
    "onboarding-privacy",
    "onboarding-permissions",
    "onboarding-models",
    "onboarding-consent",
    "locked",
    "detected",
    "consent-guide",
    "confirm-delete",
];

/// Focused cross-platform verification set for CI runners (Windows, Linux, macOS).
const CI_SCENES: &[&str] = &["library", "recording", "consent", "settings", "templates"];

/// Ordered frames for the short workflow GIF (scene, hold seconds).
const WORKFLOW_FRAMES: &[(&str, f32)] =
    &[("consent", 1.8), ("consent-confirmed", 1.2), ("recording", 2.4), ("transcript", 1.8), ("library", 2.2), ("export-menu", 2.0)];

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let ci_platform = flag(args, "--ci-platform");
    let skip_gif = args.iter().any(|a| a == "--skip-gif");
    let social_only = args.iter().any(|a| a == "--social-only");
    let out_dir = flag(args, "--out").map(PathBuf::from).unwrap_or_else(|| root.join("docs/images"));
    fs::create_dir_all(&out_dir).with_context(|| format!("creating {}", out_dir.display()))?;

    let has_ffmpeg = Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success());

    if !social_only {
        let bin = match flag(args, "--bin") {
            Some(p) => PathBuf::from(p),
            None => ensure_waxseal_binary(root)?,
        };
        let scenes = if ci_platform.is_some() { CI_SCENES } else { DOC_SCENES };
        let prefix = ci_platform.map(|p| format!("{p}-")).unwrap_or_default();

        for scene in scenes {
            for theme in ["light", "dark"] {
                let name = format!("{prefix}{scene}-{theme}.png");
                let dest = out_dir.join(&name);
                snap(&bin, scene, theme, "980x680", "2", &dest)?;
                if has_ffmpeg {
                    optimize_png(&dest)?;
                }
                let kb = fs::metadata(&dest)?.len() / 1024;
                println!("  {name:44} {kb:>4} KB");
            }
        }
    }

    if ci_platform.is_none() {
        if !social_only {
            if !skip_gif && has_ffmpeg {
                let gif = out_dir.join("workflow.gif");
                build_workflow_gif(&out_dir, &gif)?;
                let kb = fs::metadata(&gif)?.len() / 1024;
                println!("  {:44} {:>4} KB", "workflow.gif", kb);
            } else if !skip_gif {
                eprintln!("note: ffmpeg not found on PATH; skipping workflow.gif generation");
            }
        }

        let social = out_dir.join("social-preview.png");
        build_social_preview(root, &out_dir.join("library-light.png"), &social)?;
        if has_ffmpeg {
            optimize_png(&social)?;
        }
        let kb = fs::metadata(&social)?.len() / 1024;
        println!("  {:44} {:>4} KB", "social-preview.png", kb);
    }

    println!("wrote screenshots to {}", out_dir.display());
    Ok(())
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn ensure_waxseal_binary(root: &Path) -> Result<PathBuf> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let status = Command::new(cargo).current_dir(root).args(["build", "-p", "waxseal"]).status().context("running `cargo build -p waxseal`")?;
    ensure!(status.success(), "`cargo build -p waxseal` failed");
    Ok(root.join("target/debug").join(format!("waxseal{}", std::env::consts::EXE_SUFFIX)))
}

fn snap(bin: &Path, scene: &str, theme: &str, size: &str, scale: &str, dest: &Path) -> Result<()> {
    let out = Command::new(bin)
        .args(["--scene", scene, "--size", size, "--scale", scale, "--theme", theme, "--snap"])
        .arg(dest)
        .output()
        .with_context(|| format!("running {} --scene {scene}", bin.display()))?;
    ensure!(out.status.success(), "waxseal --scene {scene} --theme {theme} failed:\n{}", String::from_utf8_lossy(&out.stderr));
    Ok(())
}

/// Quantises a UI screenshot to an exact 256-colour PNG palette with light dithering so flat
/// editorial surfaces and crisp text stay visually indistinguishable while dropping file size
/// ~2.5× (well below 300 KB at full 1960×1360 Retina resolution).
fn optimize_png(path: &Path) -> Result<()> {
    let tmp = path.with_extension("opt.png");
    let out = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y", "-i"])
        .arg(path)
        .args([
            "-filter_complex",
            "[0:v]split[a][b];[a]palettegen=max_colors=256:reserve_transparent=0[p];[b][p]paletteuse=dither=sierra2_4a",
            "-compression_level",
            "9",
        ])
        .arg(&tmp)
        .output()
        .context("running ffmpeg to optimise PNG")?;
    if out.status.success() && tmp.exists() {
        let orig = fs::metadata(path)?.len();
        let opt = fs::metadata(&tmp)?.len();
        if opt < orig {
            fs::rename(&tmp, path)?;
        } else {
            let _ = fs::remove_file(&tmp);
        }
    } else {
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

fn build_workflow_gif(images_dir: &Path, dest: &Path) -> Result<()> {
    let list_path = dest.with_extension("ffconcat");
    let mut script = String::from("ffconcat version 1.0\n");
    for &(scene, secs) in WORKFLOW_FRAMES {
        let frame = images_dir.join(format!("{scene}-light.png"));
        ensure!(frame.exists(), "missing {} for workflow.gif", frame.display());
        let _ = writeln!(script, "file '{}'\nduration {secs:.2}", frame.display().to_string().replace('\'', "'\\''"));
    }
    // Concat demuxer needs the final file repeated once so its duration is honoured.
    let last = images_dir.join(format!("{}-light.png", WORKFLOW_FRAMES.last().unwrap().0));
    let _ = writeln!(script, "file '{}'", last.display().to_string().replace('\'', "'\\''"));
    fs::write(&list_path, &script)?;

    let out = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"])
        .arg(&list_path)
        .args([
            "-filter_complex",
            "[0:v]fps=4,scale=980:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=192:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=3",
        ])
        .arg(dest)
        .output()
        .context("running ffmpeg to build workflow.gif")?;
    let _ = fs::remove_file(&list_path);
    ensure!(out.status.success(), "ffmpeg workflow.gif failed:\n{}", String::from_utf8_lossy(&out.stderr));
    Ok(())
}

/// Renders the 1280×640 GitHub repository social preview card combining Waxseal's seal mark,
/// Newsreader typography, and the real current app window (`library-light.png`).
fn build_social_preview(root: &Path, screenshot_path: &Path, dest: &Path) -> Result<()> {
    let shot_b64 = B64_STD.encode(fs::read(screenshot_path).with_context(|| format!("reading {}", screenshot_path.display()))?);
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="1280" height="640" viewBox="0 0 1280 640">
  <defs>
    <clipPath id="win">
      <rect x="572" y="54" width="664" height="532" rx="12"/>
    </clipPath>
    <filter id="shadow" x="-10%" y="-10%" width="125%" height="125%">
      <feDropShadow dx="0" dy="14" stdDeviation="20" flood-color="#1D1A16" flood-opacity="0.16"/>
    </filter>
  </defs>
  <rect width="1280" height="640" fill="#F6F1E7"/>
  <rect x="0" y="0" width="1280" height="6" fill="#8B2A22"/>
  <line x1="64" y1="540" x2="520" y2="540" stroke="#D8CCB6" stroke-width="1"/>

  <!-- Seal mark -->
  <circle cx="96" cy="112" r="32" fill="#8B2A22"/>
  <circle cx="96" cy="112" r="22" fill="none" stroke="#FFF8F2" stroke-width="2.5"/>
  <path d="M84 108V116M90 103V121M96 98V126M102 103V121M108 108V116" stroke="#FFF8F2" stroke-width="2.6" stroke-linecap="round"/>

  <text x="146" y="125" font-family="'Newsreader 72pt', serif" font-size="38" fill="#1D1A16">Waxseal</text>

  <text x="64" y="218" font-family="'Newsreader 72pt', serif" font-size="54" fill="#1D1A16">Meeting notes,</text>
  <text x="64" y="280" font-family="'Newsreader 72pt', serif" font-style="italic" font-size="54" fill="#8B2A22">sealed.</text>

  <text x="64" y="346" font-family="Inter, sans-serif" font-size="21" fill="#4A433B">Private, on-device meeting recorder,</text>
  <text x="64" y="376" font-family="Inter, sans-serif" font-size="21" fill="#4A433B">transcriber and note-taker.</text>

  <text x="64" y="440" font-family="Inter, sans-serif" font-size="16" font-weight="500" fill="#6F665A">• Records both sides — no meeting bot</text>
  <text x="64" y="470" font-family="Inter, sans-serif" font-size="16" font-weight="500" fill="#6F665A">• Local Whisper + Qwen3 · encrypted at rest</text>
  <text x="64" y="500" font-family="Inter, sans-serif" font-size="16" font-weight="500" fill="#6F665A">• macOS · Windows · Linux</text>

  <rect x="64" y="560" width="182" height="32" rx="16" fill="#F2E2DC" stroke="#8B2A22" stroke-opacity="0.35"/>
  <text x="155" y="581" text-anchor="middle" font-family="Inter, sans-serif" font-size="13.5" font-weight="600" fill="#8B2A22">Free · Open source · MIT</text>
  <text x="260" y="581" font-family="'IBM Plex Mono', monospace" font-size="13.5" fill="#6F665A">nearbycoder/waxseal</text>

  <!-- Real current app window -->
  <g filter="url(#shadow)">
    <rect x="572" y="54" width="664" height="532" rx="12" fill="#EFE7D8" stroke="#D8CCB6" stroke-width="1.5"/>
  </g>
  <image x="572" y="54" width="664" height="461" preserveAspectRatio="xMidYMin slice" clip-path="url(#win)" href="data:image/png;base64,{shot_b64}"/>
  <rect x="572" y="514" width="664" height="72" clip-path="url(#win)" fill="#EFE7D8"/>
  <line x1="572" y1="514" x2="1236" y2="514" stroke="#D8CCB6" stroke-width="1"/>
  <text x="600" y="556" font-family="'IBM Plex Mono', monospace" font-size="14" fill="#6F665A">XChaCha20-Poly1305 · Whisper + Qwen3 · Zero cloud</text>
  <rect x="572" y="54" width="664" height="532" rx="12" fill="none" stroke="#D8CCB6" stroke-width="1.5"/>
</svg>"##
    );

    let mut opt = resvg::usvg::Options::default();
    let fonts_dir = root.join("assets/fonts");
    if fonts_dir.is_dir() {
        opt.fontdb_mut().load_fonts_dir(&fonts_dir);
    }
    let tree = resvg::usvg::Tree::from_str(&svg, &opt).context("parsing social-preview SVG")?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(1280, 640).context("allocating social-preview pixmap")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::default(), &mut pixmap.as_mut());
    pixmap.save_png(dest).with_context(|| format!("writing {}", dest.display()))?;
    Ok(())
}
