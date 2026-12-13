//! `cargo xtask notices [--out <file>] [--check]` — writes `THIRD_PARTY_NOTICES.md`.
//!
//! The file covers everything third-party that is compiled into the binaries Waxseal ships —
//! `waxseal`, `waxseal-stt` and `waxseal-llm` — for macOS, Windows and Linux:
//!
//! - **Rust crates.** `cargo metadata --frozen` (Cargo.lock as committed, no network) is run once
//!   per platform with that platform's release features (Metal on macOS, Vulkan on Windows and
//!   Linux). Starting from the three binaries, only normal dependencies are followed. Build and
//!   dev dependencies are skipped, and so are procedural macros and anything only they use: they
//!   run inside the compiler and none of their code is linked.
//! - **Native code** that the engine crates build with CMake: whisper.cpp, llama.cpp, their two
//!   copies of ggml, and what llama.cpp's `common` library vendors.
//! - **Fonts** in `assets/fonts/`, and the assets Rune compiles in (its fonts, cursor images and
//!   the syntax highlighter).
//! - **Models** the app downloads on first run. These are listed for information; they aren't in
//!   the binaries.
//!
//! Licenses come from the license files each package ships (in `~/.cargo/registry/src` and the
//! git checkouts), identified by their text, not only from the `license` field in Cargo.toml.
//! Where a package offers a choice (`MIT OR Apache-2.0`), the first license in [`PREFERENCE`]
//! that the package has a file for is used. Each distinct license text is printed once, and the
//! copyright lines go with each component. What needs a person goes under "Review needed" at the
//! top: MPL-2.0 and copyleft licenses, licenses the metadata doesn't declare, packages without
//! license files, and files the generator couldn't identify.
//!
//! `--check` fails when the committed file is out of date, for release scripts. Run
//! `cargo fetch` first if a dependency isn't in the local cache yet.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::Value;

const OUT: &str = "THIRD_PARTY_NOTICES.md";

struct Platform {
    name: &'static str,
    triples: &'static [&'static str],
    features: &'static str,
}

/// What each release is built for, with the features its build turns on: Metal on macOS
/// (`packaging/macos/build-app.sh`), Vulkan on Windows and Linux.
const PLATFORMS: &[Platform] = &[
    Platform { name: "macOS", triples: &["aarch64-apple-darwin", "x86_64-apple-darwin"], features: "waxseal-stt/metal,waxseal-llm/metal" },
    Platform { name: "Windows", triples: &["x86_64-pc-windows-msvc"], features: "waxseal-stt/vulkan,waxseal-llm/vulkan" },
    Platform { name: "Linux", triples: &["x86_64-unknown-linux-gnu"], features: "waxseal-stt/vulkan,waxseal-llm/vulkan" },
];

/// The shipped binaries, and the short names the tables use for them.
const BINARIES: &[(&str, &str)] = &[("waxseal", "app"), ("waxseal-stt", "stt"), ("waxseal-llm", "llm")];

/// Order of preference when a package offers a choice of licenses.
const PREFERENCE: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "BSD-3-Clause",
    "BSD-2-Clause",
    "ISC",
    "Zlib",
    "Unicode-3.0",
    "Unicode-DFS-2016",
    "BSL-1.0",
    "MIT-0",
    "0BSD",
    "Unlicense",
    "CC0-1.0",
    "Apache-2.0 WITH LLVM-exception",
    "CDLA-Permissive-2.0",
    "OFL-1.1",
    "MPL-2.0",
];

/// Licenses whose terms ask for the copyright notice to be passed on.
const NEEDS_NOTICE: &[&str] = &["MIT", "BSD-3-Clause", "BSD-2-Clause", "BSD-4-Clause", "ISC", "Zlib", "Unicode-3.0", "Unicode-DFS-2016", "MIT-CMU", "OFL-1.1"];

/// License files inside packages that belong to things that aren't compiled into Waxseal.
const NOT_COMPILED: &[(&str, &str, &str)] =
    &[("spellbook", "vendor/", "dictionaries its unit tests load"), ("petgraph", "assets/", "images for its documentation")];

/// License files inside packages that are listed by hand elsewhere in the notices.
const LISTED_ELSEWHERE: &[(&str, &str)] = &[("rune-highlights", "vendor/")];

/// Packages whose vendored native code is described by hand in [`Notices::native`].
const NATIVE_PACKAGES: &[&str] = &["whisper-rs-sys", "llama-cpp-sys-2"];

/// Directories inside packages that hold tests, examples and documentation, not shipped code.
const SKIP_DIRS: &[&str] = &[
    "tests",
    "test",
    "testdata",
    "test-data",
    "benches",
    "bench",
    "examples",
    "example",
    "docs",
    "doc",
    "fuzz",
    "target",
    "ci",
    "scripts",
    ".github",
    ".git",
    ".cargo",
];

/// What some packages are for, for the review notes.
const CONTEXT: &[(&str, &str)] = &[
    ("krilla", "the ICC colour profiles it embeds in exported PDFs are CC0 (public domain)"),
    ("ring", "bundles code from once_cell (MIT or Apache-2.0) and fiat-crypto (Apache-2.0)"),
    ("subsetter", "its NOTICE covers code adapted from ttf-parser and fontTools (MIT) and fonts its tests use (OFL), which aren't compiled in"),
    ("symphonia", "imports audio files (waxseal-audio); also Ogg and WebM audio in Rune's media playback on macOS"),
    ("opuscule", "Opus audio decoding in Rune's media playback (macOS); ported from Xiph.Org's libopus, whose BSD-3-Clause license it ships"),
    ("spellbook", "spell checking in Rune's text fields (Linux)"),
    (
        "wayland-protocols-plasma",
        "Linux only, through Rune's fork of winit. The crate itself is MIT, but at build time it generates Rust bindings from KDE Plasma's Wayland protocol files, several of which are LGPL-2.1-or-later (the file headers say so; the LGPL text is under Additional notices). Waxseal is MIT-licensed open source, and the full LGPL-2.1 text is preserved here for transparency",
    ),
];

// -------------------------------------------------------------------------------------------
// Entry point

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let check = args.iter().any(|a| a == "--check");
    let out = args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)).map(PathBuf::from).unwrap_or_else(|| root.join(OUT));
    let graph = Graph::load(root)?;
    let mut n = Notices::default();
    n.crates(&graph)?;
    n.native(&graph)?;
    n.fonts(root)?;
    n.rune(&graph)?;
    n.standard_library(root)?;
    n.fill_standard_texts()?;
    let text = n.render(&graph);
    if check {
        let current = fs::read_to_string(&out).unwrap_or_default();
        ensure!(current == text, "{} is out of date; run `cargo xtask notices`", out.display());
        println!("{} is up to date", out.display());
        return Ok(());
    }
    fs::write(&out, &text).with_context(|| format!("writing {}", out.display()))?;
    println!(
        "wrote {}: {} crates, {} other components, {} license texts, {} additional notices; {} review item(s)",
        out.display(),
        n.crates.len(),
        n.native.len() + n.rune_assets.len() + n.fonts.len() + n.other.len(),
        n.texts.len(),
        n.extras.len(),
        n.review.count()
    );
    Ok(())
}

// -------------------------------------------------------------------------------------------
// The dependency graph

#[derive(Clone, Debug)]
struct Pkg {
    name: String,
    version: String,
    license: Option<String>,
    license_file: Option<String>,
    dir: PathBuf,
    repository: Option<String>,
    authors: Vec<String>,
    source: Option<String>,
    proc_macro: bool,
}

impl Pkg {
    fn from_json(p: &Value) -> Result<Pkg> {
        let s = |k: &str| p[k].as_str().map(str::to_owned);
        let manifest = PathBuf::from(s("manifest_path").context("manifest_path")?);
        let is_proc_macro = |t: &Value| t["kind"].as_array().is_some_and(|k| k.iter().any(|x| x == "proc-macro"));
        Ok(Pkg {
            name: s("name").context("name")?,
            version: s("version").context("version")?,
            license: s("license"),
            license_file: s("license_file"),
            dir: manifest.parent().context("manifest directory")?.to_owned(),
            repository: s("repository"),
            authors: p["authors"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default(),
            source: s("source"),
            proc_macro: p["targets"].as_array().is_some_and(|ts| ts.iter().any(is_proc_macro)),
        })
    }

    fn label(&self) -> String {
        format!("{} {}", self.name, self.version)
    }

    /// crates.io for registry packages, the repository at the pinned revision for git ones.
    fn url(&self) -> String {
        match self.source.as_deref() {
            Some(s) if s.starts_with("git+") => {
                let repo = s.trim_start_matches("git+").split(['?', '#']).next().unwrap_or_default();
                match s.rsplit_once('#') {
                    Some((_, rev)) => format!("{repo}/tree/{rev}"),
                    None => repo.to_owned(),
                }
            }
            _ => format!("https://crates.io/crates/{}/{}", self.name, self.version),
        }
    }

    fn repo_key(&self) -> Option<String> {
        self.repository.as_deref().map(|r| r.trim_end_matches('/').trim_end_matches(".git").to_lowercase())
    }

    /// Authors from Cargo.toml without their email addresses.
    fn author_names(&self) -> Vec<String> {
        self.authors.iter().map(|a| a.split('<').next().unwrap_or(a).trim().to_owned()).filter(|a| !a.is_empty()).collect()
    }
}

#[derive(Default)]
struct Usage {
    bins: BTreeSet<&'static str>,
    platforms: BTreeSet<&'static str>,
}

#[derive(Default)]
struct Graph {
    pkgs: HashMap<String, Pkg>,
    /// Shipped packages (not the workspace's own), by package id.
    usage: BTreeMap<String, Usage>,
    /// Procedural macros reached from the binaries (compile-time only).
    proc_macros: BTreeSet<String>,
    /// Resolved features by package name, across platforms.
    features: BTreeMap<String, BTreeSet<String>>,
}

impl Graph {
    fn load(root: &Path) -> Result<Graph> {
        // Resolve the three target platform graphs in parallel (3x faster notices generation/check).
        let metas: Vec<(&Platform, Result<Value>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = PLATFORMS.iter().map(|p| scope.spawn(move || (p, cargo_metadata(root, p)))).collect();
            handles.into_iter().map(|h| h.join().expect("metadata thread")).collect()
        });
        let mut g = Graph::default();
        for (platform, meta) in metas {
            let meta = meta?;
            let members: HashSet<&str> = meta["workspace_members"].as_array().context("workspace_members")?.iter().filter_map(Value::as_str).collect();
            for p in meta["packages"].as_array().context("packages")? {
                let id = p["id"].as_str().context("package id")?;
                if !g.pkgs.contains_key(id) {
                    g.pkgs.insert(id.to_owned(), Pkg::from_json(p)?);
                }
            }
            let mut nodes: HashMap<&str, &Value> = HashMap::new();
            for n in meta["resolve"]["nodes"].as_array().context("resolve.nodes")? {
                let id = n["id"].as_str().context("node id")?;
                nodes.insert(id, n);
                let name = g.pkgs[id].name.clone();
                let features = g.features.entry(name).or_default();
                features.extend(n["features"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));
            }
            for (bin, short) in BINARIES {
                let start = members.iter().find(|id| g.pkgs[**id].name == *bin).with_context(|| format!("no workspace member named {bin}"))?;
                let mut stack = vec![start.to_string()];
                let mut seen = HashSet::new();
                while let Some(id) = stack.pop() {
                    if !seen.insert(id.clone()) {
                        continue;
                    }
                    if !members.contains(id.as_str()) {
                        let u = g.usage.entry(id.clone()).or_default();
                        u.bins.insert(*short);
                        u.platforms.insert(platform.name);
                    }
                    let node = nodes.get(id.as_str()).with_context(|| format!("{id} missing from the resolve graph"))?;
                    for dep in node["deps"].as_array().into_iter().flatten() {
                        let normal = dep["dep_kinds"].as_array().is_some_and(|ks| ks.iter().any(|k| k["kind"].is_null()));
                        if !normal {
                            continue;
                        }
                        let dep_id = dep["pkg"].as_str().context("dep pkg")?;
                        let pkg = &g.pkgs[dep_id];
                        if pkg.proc_macro {
                            g.proc_macros.insert(pkg.label());
                            continue;
                        }
                        stack.push(dep_id.to_owned());
                    }
                }
            }
        }
        Ok(g)
    }

    /// Shipped packages, sorted by name and version.
    fn shipped(&self) -> Vec<(&String, &Pkg)> {
        let mut v: Vec<(&String, &Pkg)> = self.usage.keys().map(|id| (id, &self.pkgs[id])).collect();
        v.sort_by(|a, b| (a.1.name.as_str(), version_key(&a.1.version)).cmp(&(b.1.name.as_str(), version_key(&b.1.version))));
        v
    }

    fn find(&self, name: &str) -> Result<&Pkg> {
        let found: Vec<&Pkg> = self.shipped().into_iter().map(|(_, p)| p).filter(|p| p.name == name).collect();
        match found.as_slice() {
            [one] => Ok(one),
            [] => bail!("{name} is no longer a dependency of the shipped binaries; update xtask/src/notices.rs"),
            _ => bail!("several versions of {name} are shipped; update xtask/src/notices.rs"),
        }
    }

    fn used_in(&self, id: &str) -> String {
        let u = &self.usage[id];
        used_in(&u.bins.iter().copied().collect::<Vec<_>>(), &u.platforms.iter().copied().collect::<Vec<_>>())
    }

    fn has_feature(&self, package: &str, feature: &str) -> bool {
        self.features.get(package).is_some_and(|f| f.contains(feature))
    }
}

fn version_key(v: &str) -> Vec<u64> {
    v.split(['.', '-', '+']).map(|p| p.parse().unwrap_or(0)).collect()
}

fn cargo_metadata(root: &Path, p: &Platform) -> Result<Value> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo);
    cmd.current_dir(root).args(["metadata", "--format-version", "1", "--frozen", "--features", p.features]);
    for t in p.triples {
        cmd.args(["--filter-platform", t]);
    }
    let out = cmd.output().context("running cargo metadata")?;
    ensure!(out.status.success(), "cargo metadata for {} failed:\n{}", p.name, String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).context("parsing cargo metadata")
}

/// "all", or the binaries and platforms a component is in.
fn used_in(bins: &[&str], platforms: &[&str]) -> String {
    let all_bins = bins.len() == BINARIES.len();
    let all_platforms = platforms.len() == PLATFORMS.len();
    if all_bins && all_platforms {
        return "all".into();
    }
    let b: Vec<&str> = BINARIES.iter().map(|(_, s)| *s).filter(|s| bins.contains(s)).collect();
    let mut out = b.join(", ");
    if !all_platforms {
        let p: Vec<&str> = PLATFORMS.iter().map(|p| p.name).filter(|n| platforms.contains(n)).collect();
        let _ = write!(out, " · {}", p.join(", "));
    }
    out
}

// -------------------------------------------------------------------------------------------
// License files

#[derive(Clone, Debug)]
struct LicFile {
    /// The path shown in the notices, relative to the package.
    shown: String,
    text: String,
    ids: Vec<&'static str>,
    /// Inside the package's source tree (bundled code), not at its top level.
    nested: bool,
    /// Taken from somewhere else: the package's workspace root or a sibling package.
    borrowed: Option<String>,
}

impl LicFile {
    fn is_copyright_file(&self) -> bool {
        let n = self.shown.rsplit('/').next().unwrap_or(&self.shown).to_ascii_lowercase();
        n.starts_with("copyright") || n.starts_with("authors")
    }
}

fn is_license_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let stem =
        ["license", "licence", "copying", "unlicense", "copyright", "notice", "third-party", "third_party", "thirdparty"].iter().any(|p| n.starts_with(p));
    let ext = Path::new(&n).extension().and_then(|e| e.to_str()).unwrap_or("");
    stem && !matches!(
        ext,
        "rs" | "toml"
            | "json"
            | "yml"
            | "yaml"
            | "lock"
            | "sh"
            | "py"
            | "c"
            | "h"
            | "cc"
            | "cpp"
            | "hpp"
            | "cmake"
            | "png"
            | "jpg"
            | "svg"
            | "html"
            | "htm"
            | "in"
    )
}

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n").replace('\r', "\n");
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}

fn sorted_entries(dir: &Path) -> Vec<fs::DirEntry> {
    let mut v: Vec<fs::DirEntry> = fs::read_dir(dir).into_iter().flatten().flatten().collect();
    v.sort_by_key(|e| e.file_name());
    v
}

fn lic_file(path: &Path, shown: String, nested: bool) -> Result<LicFile> {
    let text = read_text(path)?;
    let ids = classify(&text);
    Ok(LicFile { shown, text, ids, nested, borrowed: None })
}

/// License files in a package: at its top level, in a top-level `LICENSES/`, the file Cargo.toml
/// names, and (unless the package is handled by hand) license files deeper in its source tree.
fn package_files(pkg: &Pkg) -> Result<Vec<LicFile>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for e in sorted_entries(&pkg.dir) {
        let name = e.file_name().to_string_lossy().into_owned();
        let path = e.path();
        if path.is_file() && is_license_name(&name) {
            seen.insert(path.clone());
            out.push(lic_file(&path, name, false)?);
        } else if path.is_dir() && name.eq_ignore_ascii_case("licenses") {
            for f in sorted_entries(&path) {
                if f.path().is_file() {
                    seen.insert(f.path());
                    out.push(lic_file(&f.path(), format!("{name}/{}", f.file_name().to_string_lossy()), false)?);
                }
            }
        }
    }
    if let Some(file) = &pkg.license_file {
        let path = pkg.dir.join(file);
        if !seen.contains(&path) && path.is_file() {
            seen.insert(path.clone());
            out.push(lic_file(&path, file.clone(), false)?);
        }
    }
    if !NATIVE_PACKAGES.contains(&pkg.name.as_str()) {
        let mut nested = Vec::new();
        walk_nested(&pkg.dir, 0, &mut nested);
        for path in nested {
            let rel = path.strip_prefix(&pkg.dir).unwrap_or(&path).to_string_lossy().replace('\\', "/");
            let skip = NOT_COMPILED.iter().any(|(c, prefix, _)| *c == pkg.name && rel.starts_with(prefix))
                || LISTED_ELSEWHERE.iter().any(|(c, prefix)| *c == pkg.name && rel.starts_with(prefix));
            if seen.contains(&path) || skip {
                continue;
            }
            out.push(lic_file(&path, rel, true)?);
        }
    }
    if !out.iter().any(|f| !f.nested)
        && (inherits_license(pkg) || git_workspace_member(pkg))
        && let Some(ws) = workspace_dir(pkg)
    {
        for e in sorted_entries(&ws) {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_file() && is_license_name(&name) && !name.to_ascii_lowercase().starts_with("copyright") {
                let mut f = lic_file(&e.path(), name.clone(), false)?;
                f.borrowed = Some(format!("the repository's {name}"));
                out.push(f);
            }
        }
    }
    Ok(out)
}

fn walk_nested(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 6 {
        return;
    }
    for e in sorted_entries(dir) {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.to_ascii_lowercase().as_str()) {
                continue;
            }
            if depth > 0 && name.eq_ignore_ascii_case("licenses") {
                out.extend(sorted_entries(&path).into_iter().map(|f| f.path()).filter(|p| p.is_file()));
            } else {
                walk_nested(&path, depth + 1, out);
            }
        } else if depth > 0 && is_license_name(&name) {
            out.push(path);
        }
    }
}

/// Whether the package takes its license from its workspace (`license.workspace = true`). Only
/// the manifest Cargo used counts: a published crate's `Cargo.toml.orig` describes its upstream
/// workspace, which isn't on disk.
fn inherits_license(pkg: &Pkg) -> bool {
    let raw = fs::read_to_string(pkg.dir.join("Cargo.toml")).unwrap_or_default();
    raw.lines().any(|l| {
        let l: String = l.chars().filter(|c| !c.is_whitespace()).collect();
        l.starts_with("license.workspace=true") || l.starts_with("license={workspace=true")
    })
}

/// A member of a git checkout's workspace without license files of its own is covered by the
/// repository's (not so the vendored packages the workspace excludes).
fn git_workspace_member(pkg: &Pkg) -> bool {
    if !pkg.source.as_deref().is_some_and(|s| s.starts_with("git+")) {
        return false;
    }
    let Some(ws) = workspace_dir(pkg) else { return false };
    let Ok(manifest) = fs::read_to_string(ws.join("Cargo.toml")) else { return false };
    let rel = pkg.dir.strip_prefix(&ws).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
    !workspace_excludes(&manifest).iter().any(|e| rel == *e || rel.starts_with(&format!("{e}/")))
}

/// The paths in a workspace manifest's `exclude = [...]`.
fn workspace_excludes(manifest: &str) -> Vec<String> {
    let Some(start) = manifest.find("\nexclude") else { return Vec::new() };
    let rest = &manifest[start..];
    let (Some(open), Some(close)) = (rest.find('['), rest.find(']')) else { return Vec::new() };
    rest[open + 1..close].split(',').map(|s| s.trim().trim_matches('"').to_owned()).filter(|s| !s.is_empty()).collect()
}

fn workspace_dir(pkg: &Pkg) -> Option<PathBuf> {
    pkg.dir
        .ancestors()
        .skip(1)
        .find(|d| fs::read_to_string(d.join("Cargo.toml")).is_ok_and(|t| t.lines().any(|l| l.trim() == "[workspace]")))
        .map(Path::to_owned)
}

// -------------------------------------------------------------------------------------------
// Recognising license texts

/// Lowercase, straight quotes and hyphens, comment markers and Markdown emphasis removed,
/// whitespace collapsed. Streams line-by-line directly into `out` with zero intermediate joins.
fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for line in s.lines() {
        let stripped = line.trim_start().trim_start_matches("//").trim_start_matches(['*', ';']);
        for c in stripped.chars() {
            let c = match c {
                '\u{2018}' | '\u{2019}' | '\u{201C}' | '\u{201D}' | '"' | '`' => '\'',
                '\u{2010}' | '\u{2011}' | '\u{2013}' | '\u{2014}' | '\u{2212}' => '-',
                '*' | '#' | '>' => ' ',
                c => c,
            };
            if c.is_whitespace() {
                space = true;
                continue;
            }
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            if c.is_ascii() {
                out.push(c.to_ascii_lowercase());
            } else {
                out.extend(c.to_lowercase());
            }
        }
        space = true;
    }
    out
}

/// The licenses whose full text a file contains (pointers like "licensed under MIT or
/// Apache-2.0" don't count).
fn classify(text: &str) -> Vec<&'static str> {
    let t = norm(text);
    let has = |p: &str| t.contains(p);
    let mut ids = Vec::new();
    if has("apache license") && has("terms and conditions for use, reproduction, and distribution") {
        ids.push(if has("llvm exceptions to the apache 2.0 license") { "Apache-2.0 WITH LLVM-exception" } else { "Apache-2.0" });
    }
    // "… obtaining a copy of this software": the OFL's grant starts the same way, then says "of the Font Software".
    if has("permission is hereby granted, free of charge, to any person obtaining a copy of this software") {
        let condition = has("the above copyright notice and this permission notice shall be included")
            || has("the above copyright notice and this permission notice (including the next paragraph) shall be included");
        ids.push(if condition { "MIT" } else { "MIT-0" });
    }
    if has("permission to use, copy, modify") && has("documentation for any purpose and without fee is hereby granted") {
        ids.push("MIT-CMU");
    }
    if has("permission to use, copy, modify, and/or distribute this software for any purpose with or without fee is hereby granted")
        || has("permission to use, copy, modify, and distribute this software for any purpose with or without fee is hereby granted")
    {
        ids.push(if has("provided that the above copyright notice and this permission notice appear in all copies") { "ISC" } else { "0BSD" });
    }
    if has("redistribution and use in source and binary forms") {
        ids.push(if has("all advertising materials mentioning features") {
            "BSD-4-Clause"
        } else if has("neither the name") || has("may not be used to endorse or promote") || has("may be used to endorse or promote") {
            "BSD-3-Clause"
        } else {
            "BSD-2-Clause"
        });
    }
    if has("this software is provided 'as-is', without any express or implied warranty")
        && has("permission is granted to anyone to use this software for any purpose")
    {
        ids.push("Zlib");
    }
    if has("boost software license - version 1.0") {
        ids.push("BSL-1.0");
    }
    if has("mozilla public license") && has("exhibit a - source code form license notice") {
        ids.push("MPL-2.0");
    }
    if has("this is free and unencumbered software released into the public domain") {
        ids.push("Unlicense");
    }
    if has("cc0 1.0 universal") || (has("creative commons") && has("cc0")) {
        ids.push("CC0-1.0");
    }
    if has("unicode license v3") {
        ids.push("Unicode-3.0");
    } else if has("unicode, inc. license agreement - data files and software") {
        ids.push("Unicode-DFS-2016");
    }
    if has("community data license agreement - permissive - version 2.0") {
        ids.push("CDLA-Permissive-2.0");
    }
    if has("sil open font license") {
        ids.push("OFL-1.1");
    }
    if has("university of illinois/ncsa open source license") {
        ids.push("NCSA");
    }
    // The GNU licenses by title and date, so the MPL's mentions of them don't count.
    if has("gnu affero general public license") && has("version 3, 19 november 2007") {
        ids.push("AGPL-3.0");
    }
    if has("gnu lesser general public license") && has("version 2.1, february 1999") {
        ids.push("LGPL-2.1");
    } else if has("gnu lesser general public license") && has("version 3, 29 june 2007") {
        ids.push("LGPL-3.0");
    } else if has("gnu library general public license") && has("version 2, june 1991") {
        ids.push("LGPL-2.0");
    } else if has("gnu general public license") && (has("version 2, june 1991") || has("version 3, 29 june 2007")) {
        ids.push("GPL");
    }
    ids
}

/// Licenses a short notice refers to without quoting them ("Licensed under the Apache License,
/// Version 2.0 …", "… or the MIT license").
fn references(text: &str) -> Vec<&'static str> {
    let t = norm(text);
    let mut ids = Vec::new();
    if t.contains("apache license, version 2.0") || t.contains("apache license version 2.0") || t.contains("apache-2.0") {
        ids.push("Apache-2.0");
    }
    if t.contains("mit license") || t.contains("licenses/mit") {
        ids.push("MIT");
    }
    ids
}

fn is_copyleft(id: &str) -> bool {
    let b = id.as_bytes();
    (b.len() >= 3 && b[..3].eq_ignore_ascii_case(b"GPL")) || (b.len() >= 4 && (b[..4].eq_ignore_ascii_case(b"LGPL") || b[..4].eq_ignore_ascii_case(b"AGPL")))
}

fn rank(id: &str) -> usize {
    if is_copyleft(id) { 1000 } else { PREFERENCE.iter().position(|p| *p == id).unwrap_or(100) }
}

fn license_name(id: &str) -> &str {
    match id {
        "MIT" => "MIT License",
        "MIT-0" => "MIT No Attribution",
        "MIT-CMU" => "CMU License (MIT-CMU)",
        "Apache-2.0" => "Apache License 2.0",
        "Apache-2.0 WITH LLVM-exception" => "Apache License 2.0 with LLVM Exception",
        "BSD-2-Clause" => "BSD 2-Clause License",
        "BSD-3-Clause" => "BSD 3-Clause License",
        "BSD-4-Clause" => "BSD 4-Clause License",
        "ISC" => "ISC License",
        "0BSD" => "BSD Zero Clause License",
        "Zlib" => "zlib License",
        "BSL-1.0" => "Boost Software License 1.0",
        "MPL-2.0" => "Mozilla Public License 2.0",
        "Unlicense" => "The Unlicense",
        "CC0-1.0" => "Creative Commons Zero 1.0 Universal",
        "Unicode-3.0" => "Unicode License v3",
        "Unicode-DFS-2016" => "Unicode License Agreement (2016)",
        "CDLA-Permissive-2.0" => "Community Data License Agreement – Permissive 2.0",
        "OFL-1.1" => "SIL Open Font License 1.1",
        "NCSA" => "University of Illinois/NCSA Open Source License",
        "LGPL-2.1" => "GNU Lesser General Public License 2.1",
        "LGPL-2.0" => "GNU Library General Public License 2.0",
        "LGPL-3.0" => "GNU Lesser General Public License 3.0",
        "GPL" => "GNU General Public License",
        "AGPL-3.0" => "GNU Affero General Public License 3.0",
        other => other,
    }
}

/// A copyright line: "Copyright (c) 2016 …", "© 2017 …", "(c) 2020 …", an SPDX
/// `FileCopyrightText`. The flag is false for template placeholders ("[yyyy] [name of copyright
/// owner]"). License sentences that start with the word ("copyright notice …") aren't lines.
fn copyright_line(line: &str) -> Option<(String, bool)> {
    let t = line.trim().trim_start_matches(['/', '*', '#', '-', ';', '!', '>']).trim();
    let lower = t.to_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("copyright") {
        // "copyrighted", "copyrights": a sentence, not a notice.
        if r.starts_with(|c: char| c.is_alphabetic()) {
            return None;
        }
        let r = r.trim_start_matches([' ', ':']);
        let next = r.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
        const PHRASES: &[&str] = &[
            "notice",
            "notices",
            "owner",
            "owners",
            "license",
            "licenses",
            "statement",
            "statements",
            "holder",
            "holders",
            "and",
            "law",
            "laws",
            "interest",
            "interests",
            "protection",
            "or",
            "is",
            "to",
            "in",
            "of",
            "permission",
            "on",
            "for",
            "act",
            "infringement",
            "claim",
            "claims",
            "rights",
            "right",
            "that",
            "which",
            "by",
            "under",
            "with",
        ];
        if PHRASES.contains(&next) {
            return None;
        }
        r
    } else if let Some(r) = lower.strip_prefix("(c)") {
        let r2 = r.trim();
        if !(r2.starts_with(|c: char| c.is_ascii_digit()) || r2.starts_with("copyright")) {
            return None;
        }
        r
    } else if let Some(r) = t.strip_prefix('©') {
        if r.trim().is_empty() {
            return None;
        }
        "x"
    } else if let Some(r) = lower.strip_prefix("spdx-filecopyrighttext:") {
        r
    } else {
        lower.strip_prefix("portions copyright")?
    };
    if rest.trim().is_empty() {
        return None;
    }
    const PLACEHOLDERS: &[&str] = &[
        "[yyyy]",
        "<year>",
        "{yyyy}",
        "[year]",
        "<yyyy>",
        "{year}",
        "<copyright holders>",
        "[name of copyright owner]",
        "{name of copyright owner}",
        "<owner>",
        "[owner]",
        "[fullname]",
        "<name of author>",
        "<author>",
        "<copyright holder>",
        "[copyright holder]",
    ];
    let real = !PLACEHOLDERS.iter().any(|p| lower.contains(p));
    Some((t.split_whitespace().collect::<Vec<_>>().join(" "), real))
}

/// Splits a license file into its copyright statements — a copyright line with the lines that
/// continue it (indented further, after a trailing comma, or "All rights reserved.") — and the
/// rest of the text.
fn split_copyright(text: &str) -> (Vec<String>, Vec<&str>) {
    let lines: Vec<&str> = text.lines().collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut statements = Vec::new();
    let mut body = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some((mut statement, real)) = copyright_line(lines[i]) else {
            body.push(lines[i]);
            i += 1;
            continue;
        };
        let first_indent = indent(lines[i]);
        let mut j = i + 1;
        while let Some(next) = lines.get(j) {
            let t = next.trim().trim_start_matches(['/', '*', '#']).trim();
            if t.is_empty() || copyright_line(next).is_some() {
                break;
            }
            let continues = indent(next) > first_indent || statement.ends_with(',') || t.to_lowercase().starts_with("all rights reserved");
            if !continues {
                break;
            }
            statement.push(' ');
            statement.push_str(t);
            j += 1;
        }
        if real {
            statements.push(statement);
        }
        i = j;
    }
    (statements, body)
}

fn copyright_lines(text: &str) -> Vec<String> {
    split_copyright(text).0
}

/// The text without its copyright statements, blank runs collapsed, trimmed.
fn license_body(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in split_copyright(text).1 {
        let line = line.trim_end();
        if line.is_empty() && out.last().is_some_and(|l| l.is_empty()) {
            continue;
        }
        out.push(line);
    }
    let start = out.iter().position(|l| !l.is_empty()).unwrap_or(out.len());
    let end = out.iter().rposition(|l| !l.is_empty()).map_or(start, |i| i + 1);
    out[start..end].join("\n")
}

/// URLs without their scheme and trailing slash, so `<https://unlicense.org>` and
/// `<http://unlicense.org/>` compare equal.
fn plain_urls(t: &str) -> String {
    if !t.contains("://") {
        return t.to_owned();
    }
    let mut out = String::with_capacity(t.len());
    for (idx, tok) in t.split(' ').enumerate() {
        if idx > 0 {
            out.push(' ');
        }
        match tok.find("://") {
            Some(i) => {
                let pre = tok[..i].trim_end_matches("https").trim_end_matches("http");
                let rest = &tok[i + 3..];
                let end = rest.trim_end_matches(['/', '.', '>', ')', ',', ';']);
                out.push_str(pre);
                out.push_str(end);
                for c in rest[end.len()..].chars() {
                    if c != '/' {
                        out.push(c);
                    }
                }
            }
            None => out.push_str(tok),
        }
    }
    out
}

/// What decides whether two texts of one license are the same: the license's own words,
/// without titles, copyright lines, layout, URL schemes and (for Apache-2.0) the appendix.
fn body_key(id: &str, body: &str) -> String {
    let mut t = plain_urls(&norm(body));
    let start = match id {
        "MIT" | "MIT-0" => t.find("permission is hereby granted"),
        "ISC" | "0BSD" => t.find("permission to use"),
        "Zlib" => t.find("this software is provided"),
        id if id.starts_with("BSD") => t.find("redistribution and use"),
        id if id.starts_with("Apache-2.0") => t.find("apache license"),
        _ => None,
    };
    if let Some(s) = start {
        t.replace_range(..s, "");
    }
    if id == "Apache-2.0" {
        let end = "end of terms and conditions";
        if let Some(e) = t.find(end) {
            t.truncate(e + end.len());
        }
    }
    t
}

// -------------------------------------------------------------------------------------------
// SPDX expressions

enum Expr {
    Id(String),
    And(Vec<Expr>),
    Or(Vec<Expr>),
}

fn parse_spdx(s: &str) -> Result<Expr> {
    // `MIT/Apache-2.0` is the pre-SPDX way crates wrote `MIT OR Apache-2.0`.
    let s2 = s.replace('/', " OR ");
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for c in s2.chars() {
        if c == '(' || c == ')' || c.is_whitespace() {
            if !cur.is_empty() {
                toks.push(std::mem::take(&mut cur));
            }
            if !c.is_whitespace() {
                toks.push(c.to_string());
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        toks.push(cur);
    }
    let mut pos = 0;
    let e = parse_or(&toks, &mut pos)?;
    ensure!(pos == toks.len(), "unexpected `{}` in `{s}`", toks[pos]);
    Ok(e)
}

fn keyword(t: &str) -> bool {
    ["and", "or", "with"].iter().any(|k| t.eq_ignore_ascii_case(k))
}

fn parse_or(t: &[String], pos: &mut usize) -> Result<Expr> {
    let mut items = vec![parse_and(t, pos)?];
    while t.get(*pos).is_some_and(|x| x.eq_ignore_ascii_case("or")) {
        *pos += 1;
        items.push(parse_and(t, pos)?);
    }
    Ok(if items.len() == 1 { items.remove(0) } else { Expr::Or(items) })
}

fn parse_and(t: &[String], pos: &mut usize) -> Result<Expr> {
    let mut items = vec![parse_atom(t, pos)?];
    while t.get(*pos).is_some_and(|x| x.eq_ignore_ascii_case("and")) {
        *pos += 1;
        items.push(parse_atom(t, pos)?);
    }
    Ok(if items.len() == 1 { items.remove(0) } else { Expr::And(items) })
}

fn parse_atom(t: &[String], pos: &mut usize) -> Result<Expr> {
    let tok = t.get(*pos).context("the license expression ends early")?.clone();
    *pos += 1;
    let e = if tok == "(" {
        let e = parse_or(t, pos)?;
        ensure!(t.get(*pos).map(String::as_str) == Some(")"), "missing `)`");
        *pos += 1;
        e
    } else {
        ensure!(tok != ")" && !keyword(&tok), "unexpected `{tok}`");
        Expr::Id(tok)
    };
    if t.get(*pos).is_some_and(|x| x.eq_ignore_ascii_case("with")) {
        *pos += 1;
        let exception = t.get(*pos).context("WITH needs an exception")?.clone();
        *pos += 1;
        return match e {
            Expr::Id(id) => Ok(Expr::Id(format!("{id} WITH {exception}"))),
            _ => Err(anyhow!("WITH after a parenthesised group")),
        };
    }
    Ok(e)
}

/// Every way to satisfy the expression: a list of choices, each a set of licenses that all apply.
fn choices(e: &Expr) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = match e {
        Expr::Id(id) => vec![vec![id.clone()]],
        Expr::Or(items) => items.iter().flat_map(choices).collect(),
        Expr::And(items) => items.iter().map(choices).fold(vec![Vec::new()], |acc, next| {
            let mut out = Vec::new();
            for a in &acc {
                for b in &next {
                    let mut c = a.clone();
                    c.extend(b.iter().cloned());
                    c.sort();
                    c.dedup();
                    out.push(c);
                }
            }
            out
        }),
    };
    out.sort();
    out.dedup();
    out
}

/// The choice to comply with: no copyleft if avoidable, then one the package ships every text
/// for, then the most preferred licenses.
fn elect(options: &[Vec<String>], files: &[LicFile]) -> Vec<String> {
    let has_file = |id: &str| files.iter().any(|f| !f.nested && f.ids.contains(&id));
    let mut best = options.to_vec();
    best.sort_by_key(|opt| {
        let missing = opt.iter().filter(|id| !has_file(id)).count();
        let mut ranks: Vec<usize> = opt.iter().map(|id| rank(id)).collect();
        ranks.sort();
        (opt.iter().any(|id| is_copyleft(id)), missing, ranks.iter().sum::<usize>(), ranks, opt.clone())
    });
    let mut elected = best.into_iter().next().unwrap_or_default();
    elected.sort_by_key(|id| (rank(id), id.clone()));
    elected
}

// -------------------------------------------------------------------------------------------
// The notices

#[derive(Clone, Debug)]
struct Component {
    name: String,
    version: String,
    url: Option<String>,
    /// The license as the component declares it.
    offered: String,
    /// The licenses Waxseal complies with.
    elected: Vec<String>,
    copyright: Vec<String>,
    used_in: String,
    note: Option<String>,
}

struct Text {
    id: String,
    body: String,
    source: String,
    users: BTreeSet<String>,
}

struct Extra {
    title: String,
    text: String,
    users: BTreeSet<String>,
}

#[derive(Default)]
struct Review {
    /// (what the crates do, where they're used) → links to the crates.
    mpl: BTreeMap<(String, String), Vec<String>>,
    /// Package → (what is copyleft in it, where it's used, what it does).
    copyleft: BTreeMap<String, (Vec<String>, String, Option<&'static str>)>,
    /// Package → (license files for licenses it doesn't declare, what it does).
    undeclared: BTreeMap<String, (Vec<String>, Option<&'static str>)>,
    unidentified: Vec<String>,
    /// Repository → packages without license files.
    no_file: BTreeMap<String, Vec<String>>,
    no_declared: Vec<String>,
}

impl Review {
    fn count(&self) -> usize {
        self.mpl.values().map(Vec::len).sum::<usize>()
            + self.copyleft.len()
            + self.undeclared.len()
            + self.unidentified.len()
            + self.no_file.values().map(Vec::len).sum::<usize>()
            + self.no_declared.len()
    }
}

#[derive(Default)]
struct Notices {
    texts: Vec<Text>,
    text_index: HashMap<String, usize>,
    extras: Vec<Extra>,
    extra_index: HashMap<String, usize>,
    crates: Vec<Component>,
    native: Vec<Component>,
    rune_assets: Vec<Component>,
    fonts: Vec<Component>,
    other: Vec<Component>,
    /// (component label, license) pairs that need the most common text of that license.
    pending: Vec<(String, String)>,
    review: Review,
    rune_note: String,
}

fn context_for(name: &str) -> Option<&'static str> {
    CONTEXT.iter().find(|(prefix, _)| name == *prefix || name.starts_with(&format!("{prefix}-"))).map(|(_, c)| *c)
}

impl Notices {
    fn add_text(&mut self, id: &str, text: &str, source: &str, user: &str) {
        let body = license_body(text);
        let key = format!("{id}\u{0}{}", body_key(id, &body));
        let i = match self.text_index.get(&key) {
            Some(i) => *i,
            None => {
                self.texts.push(Text { id: id.to_owned(), body, source: source.to_owned(), users: BTreeSet::new() });
                self.text_index.insert(key, self.texts.len() - 1);
                self.texts.len() - 1
            }
        };
        self.texts[i].users.insert(user.to_owned());
    }

    fn add_extra(&mut self, title: &str, text: &str, user: &str) {
        let key = plain_urls(&norm(text));
        let i = match self.extra_index.get(&key) {
            Some(i) => *i,
            None => {
                self.extras.push(Extra { title: title.to_owned(), text: text.trim_end().to_owned(), users: BTreeSet::new() });
                self.extra_index.insert(key, self.extras.len() - 1);
                self.extras.len() - 1
            }
        };
        self.extras[i].users.insert(user.to_owned());
    }

    // ---------------------------------------------------------------------------------------
    // Crates

    fn crates(&mut self, g: &Graph) -> Result<()> {
        let shipped = g.shipped();
        let mut files: HashMap<String, Vec<LicFile>> = HashMap::new();
        for (id, pkg) in &shipped {
            files.insert((*id).clone(), package_files(pkg)?);
        }
        // A package without license files borrows them from a package of the same repository.
        let mut by_repo: BTreeMap<String, (String, Vec<LicFile>)> = BTreeMap::new();
        for (id, pkg) in &shipped {
            let own: Vec<LicFile> = files[*id].iter().filter(|f| !f.nested && f.borrowed.is_none()).cloned().collect();
            if let Some(repo) = pkg.repo_key()
                && !own.is_empty()
            {
                by_repo.entry(repo).or_insert((pkg.label(), own));
            }
        }
        for (id, pkg) in &shipped {
            if files[*id].iter().any(|f| !f.nested) {
                continue;
            }
            if let Some((sibling, sibling_files)) = pkg.repo_key().and_then(|r| by_repo.get(&r)) {
                let list = files.get_mut(*id).expect("listed");
                for f in sibling_files {
                    let mut f = f.clone();
                    f.borrowed = Some(format!("{} from {sibling}, same repository", f.shown));
                    list.push(f);
                }
            }
        }
        for (id, pkg) in shipped {
            let c = self.analyze(pkg, &files[id], g.used_in(id))?;
            self.crates.push(c);
        }
        Ok(())
    }

    fn analyze(&mut self, pkg: &Pkg, files: &[LicFile], used_in: String) -> Result<Component> {
        let label = pkg.label();
        let (options, offered) = match &pkg.license {
            Some(expr) => match parse_spdx(expr) {
                Ok(e) => (choices(&e), expr.clone()),
                Err(err) => {
                    self.review.unidentified.push(format!("{label}: its license expression `{expr}` couldn't be read ({err})"));
                    (Vec::new(), expr.clone())
                }
            },
            None => {
                self.review.no_declared.push(match &pkg.license_file {
                    Some(f) => format!("{label} declares no SPDX license, only the file `{f}`"),
                    None => format!("{label} declares no license at all"),
                });
                (Vec::new(), pkg.license_file.as_ref().map(|f| format!("see `{f}`")).unwrap_or_else(|| "not declared".into()))
            }
        };
        let declared: BTreeSet<String> = options.iter().flatten().cloned().collect();
        let elected: Vec<String> = if options.is_empty() {
            let mut ids: Vec<String> = files.iter().filter(|f| !f.nested).flat_map(|f| f.ids.iter().map(|s| s.to_string())).collect();
            ids.sort_by_key(|id| (rank(id), id.clone()));
            ids.dedup();
            ids
        } else {
            elect(&options, files)
        };

        let mut used: Vec<usize> = Vec::new();
        let mut copyright: Vec<String> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        for id in &elected {
            let best = files
                .iter()
                .enumerate()
                .filter(|(_, f)| !f.nested && f.ids.iter().any(|x| x == id))
                .min_by_key(|(_, f)| (f.ids.len() != 1, f.borrowed.is_some(), f.shown.len(), f.shown.clone()));
            match best {
                Some((i, f)) => {
                    if !used.contains(&i) {
                        used.push(i);
                        let text_id = if f.ids.len() == 1 { id.clone() } else { f.ids.join(" + ") };
                        let source = match &f.borrowed {
                            Some(b) => format!("{label} ({b})"),
                            None => format!("{label}, {}", f.shown),
                        };
                        self.add_text(&text_id, &f.text, &source, &label);
                        copyright.extend(copyright_lines(&f.text));
                    }
                }
                None => {
                    missing.push(id.clone());
                    self.pending.push((label.clone(), id.clone()));
                }
            }
        }
        // A pointer file ("licensed under …, at your option") only matters for its copyright lines.
        let is_pointer = |f: &LicFile| !f.nested && f.ids.is_empty() && f.text.len() < 1500 && !is_notice_name(&f.shown);
        if copyright.is_empty() {
            for f in files.iter().filter(|f| !f.nested && (f.is_copyright_file() || is_pointer(f))) {
                copyright.extend(copyright_lines(&f.text));
            }
        }
        dedup_keep_order(&mut copyright);

        // Everything else that isn't an unchosen alternative, a duplicate or a pointer: a file
        // with one license joins the license texts (its copyright lines go with this package);
        // anything else is reproduced as it is.
        let used_keys: Vec<String> = used.iter().map(|i| norm(&files[*i].text)).collect();
        let mut reproduced: HashSet<Vec<&str>> = used.iter().map(|i| files[*i].ids.clone()).collect();
        let mut flagged: Vec<(String, Vec<&str>)> = Vec::new();
        for (i, f) in files.iter().enumerate() {
            if used.contains(&i) || f.borrowed.is_some() || (!f.nested && f.is_copyright_file()) || is_pointer(f) {
                continue;
            }
            let alternative =
                !f.nested && !f.ids.is_empty() && f.ids.iter().all(|x| declared.contains(*x)) && !f.ids.iter().any(|x| elected.iter().any(|e| e == x));
            if alternative || used_keys.contains(&norm(&f.text)) {
                continue;
            }
            let found: Vec<&str> = if f.ids.is_empty() { references(&f.text) } else { f.ids.clone() };
            if found.is_empty() && !is_notice_name(&f.shown) {
                self.review.unidentified.push(format!("{label}: `{}` (reproduced under Additional notices)", f.shown));
            }
            let odd: Vec<&str> = found.iter().copied().filter(|x| is_copyleft(x) || (!declared.is_empty() && !declared.contains(*x))).collect();
            if !odd.is_empty() {
                flagged.push((f.shown.clone(), odd));
            }
            // REUSE-style `LICENSES/` folders repeat texts a package already ships.
            if f.shown.contains("LICENSES/") && f.ids.len() == 1 && reproduced.contains(&f.ids) {
                continue;
            }
            reproduced.insert(f.ids.clone());
            if f.ids.len() == 1 && !is_copyleft(f.ids[0]) {
                self.add_text(f.ids[0], &f.text, &format!("{label}, {}", f.shown), &label);
                copyright.extend(copyright_lines(&f.text).into_iter().map(|c| format!("{c} (`{}`)", f.shown)));
            } else {
                self.add_extra(&format!("{label} — {}", f.shown), &f.text, &label);
            }
        }
        dedup_keep_order(&mut copyright);
        if elected.iter().any(|x| is_copyleft(x)) {
            flagged.push((format!("licensed {offered}"), Vec::new()));
        }
        let describe = |list: &[(String, Vec<&str>)]| -> Vec<String> {
            list.iter().map(|(file, ids)| if ids.is_empty() { file.clone() } else { format!("`{file}` ({})", ids.join(", ")) }).collect()
        };
        if flagged.iter().any(|(file, ids)| ids.iter().any(|x| is_copyleft(x)) || file.starts_with("licensed ")) {
            self.review.copyleft.insert(label.clone(), (describe(&flagged), used_in.clone(), context_for(&pkg.name)));
        } else if !flagged.is_empty() {
            self.review.undeclared.insert(label.clone(), (describe(&flagged), context_for(&pkg.name)));
        }
        if elected.iter().any(|x| x == "MPL-2.0") {
            let what = context_for(&pkg.name).unwrap_or_default().to_owned();
            self.review.mpl.entry((what, used_in.clone())).or_default().push(format!("[{label}]({})", pkg.url()));
        }

        let mut notes: Vec<String> = Vec::new();
        if files.iter().all(|f| f.nested) {
            let repo = pkg.repository.clone().unwrap_or_else(|| "(no repository listed)".into());
            self.review.no_file.entry(repo).or_default().push(label.clone());
            notes.push("no license file in the package".to_owned());
        } else {
            for i in &used {
                if let Some(b) = &files[*i].borrowed {
                    notes.push(format!("license file: {b}"));
                }
            }
            if !missing.is_empty() {
                notes.push(format!("no {} text in the package", missing.join(" or ")));
            }
        }
        if copyright.is_empty() && elected.iter().any(|x| NEEDS_NOTICE.contains(&x.as_str())) {
            let authors = pkg.author_names();
            if notes.is_empty() {
                notes.push("no copyright line in its license file".to_owned());
            }
            if !authors.is_empty() {
                notes.push(format!("authors: {}", authors.join(", ")));
            }
        }
        let note = (!notes.is_empty()).then(|| notes.join("; "));
        Ok(Component { name: pkg.name.clone(), version: pkg.version.clone(), url: Some(pkg.url()), offered, elected, copyright, used_in, note })
    }

    // ---------------------------------------------------------------------------------------
    // Native code the engine crates build

    fn native(&mut self, g: &Graph) -> Result<()> {
        let w = g.find("whisper-rs-sys")?;
        let l = g.find("llama-cpp-sys-2")?;
        let wdir = w.dir.join("whisper.cpp");
        let ldir = l.dir.join("llama.cpp");

        let version = cmake_project_version(&wdir.join("CMakeLists.txt"), "whisper.cpp").unwrap_or_default();
        self.native_file(
            "whisper.cpp, with its copy of ggml",
            &version,
            "https://github.com/ggml-org/whisper.cpp",
            &wdir.join("LICENSE"),
            "MIT",
            "stt",
            Some(format!("vendored in whisper-rs-sys {}", w.version)),
        )?;
        self.native_file(
            "llama.cpp, with its copy of ggml and its `common` library",
            "",
            "https://github.com/ggml-org/llama.cpp",
            &ldir.join("LICENSE"),
            "MIT",
            "llm",
            Some(format!("vendored in llama-cpp-sys-2 {}", l.version)),
        )?;

        // ggml-cpu's tinyBLAS matrix kernels, when the CMake build turns them on.
        for (dir, short, who) in [(&wdir, "stt", "whisper.cpp"), (&ldir, "llm", "llama.cpp")] {
            let root_cmake = read_text(&dir.join("CMakeLists.txt"))?;
            if !root_cmake.contains("set(GGML_LLAMAFILE_DEFAULT ON)") {
                continue;
            }
            let src = read_text(&dir.join("ggml/src/ggml-cpu/llamafile/sgemm.cpp"))?;
            let block: Vec<String> = src
                .lines()
                .take_while(|l| l.starts_with("//"))
                .map(|l| {
                    let r = l.trim_start_matches("//");
                    r.strip_prefix(' ').unwrap_or(r).to_owned()
                })
                .collect();
            let end = block.iter().position(|l| l.trim_end().ends_with("SOFTWARE.")).context("sgemm.cpp's license header changed; update notices.rs")?;
            let text = block[..=end].join("\n");
            ensure!(classify(&text) == ["MIT"], "sgemm.cpp's license changed; update notices.rs");
            let label = format!("tinyBLAS (ggml-cpu/llamafile/sgemm.cpp, in {who}'s ggml)");
            self.add_text("MIT", &text, &format!("{who}/ggml/src/ggml-cpu/llamafile/sgemm.cpp"), &label);
            self.native.push(Component {
                name: label,
                version: String::new(),
                url: Some("https://github.com/Mozilla-Ocho/llamafile".into()),
                offered: "MIT".into(),
                elected: vec!["MIT".into()],
                copyright: copyright_lines(&text),
                used_in: short.into(),
                note: None,
            });
        }

        // YaRN RoPE scaling, credited in a comment in each copy of ggml.
        let mut yarn_bins = Vec::new();
        let mut yarn_line = String::new();
        for (dir, short) in [(&wdir, "stt"), (&ldir, "llm")] {
            let ops = read_text(&dir.join("ggml/src/ggml-cpu/ops.cpp"))?;
            if let Some(line) = ops.lines().find(|l| l.contains("MIT licensed. Copyright")) {
                yarn_line = line[line.find("Copyright").expect("found")..].trim().to_owned();
                yarn_bins.push(short);
            }
        }
        if !yarn_bins.is_empty() {
            let label = "YaRN RoPE scaling (in ggml)".to_owned();
            self.pending.push((label.clone(), "MIT".into()));
            self.native.push(Component {
                name: label,
                version: String::new(),
                url: Some("https://github.com/jquesnelle/yarn".into()),
                offered: "MIT".into(),
                elected: vec!["MIT".into()],
                copyright: vec![yarn_line],
                used_in: yarn_bins.join(", "),
                note: Some("credited in a source comment".into()),
            });
        }

        // What llama.cpp's `common` library compiles in.
        if g.has_feature("llama-cpp-sys-2", "common") {
            let json = read_text(&ldir.join("vendor/nlohmann/json.hpp"))?;
            let version = json.lines().find_map(|l| l.split("version ").nth(1)).map(|v| v.trim().to_owned()).unwrap_or_default();
            let holder = json.lines().find_map(|l| l.split("SPDX-FileCopyrightText:").nth(1)).context("json.hpp copyright")?.trim().to_owned();
            ensure!(json.contains("SPDX-License-Identifier: MIT"), "json.hpp's license changed; update notices.rs");
            let label = format!("JSON for Modern C++ {version}");
            self.pending.push((label.clone(), "MIT".into()));
            self.native.push(Component {
                name: "JSON for Modern C++".into(),
                version,
                url: Some("https://github.com/nlohmann/json".into()),
                offered: "MIT".into(),
                elected: vec!["MIT".into()],
                copyright: vec![format!("Copyright {holder}")],
                used_in: "llm".into(),
                note: Some("llama.cpp/vendor/nlohmann; the license is given by SPDX tags in the header".into()),
            });

            let httplib = read_text(&ldir.join("vendor/cpp-httplib/httplib.h"))?;
            let version =
                httplib.lines().find_map(|l| l.strip_prefix("#define CPPHTTPLIB_VERSION ")).map(|v| v.trim().trim_matches('"').to_owned()).unwrap_or_default();
            self.native_file(
                "cpp-httplib",
                &version,
                "https://github.com/yhirose/cpp-httplib",
                &ldir.join("vendor/cpp-httplib/LICENSE"),
                "MIT",
                "llm",
                Some("llama.cpp/vendor/cpp-httplib, linked into `common`".into()),
            )?;

            let sub = read_text(&ldir.join("vendor/sheredom/subprocess.h"))?;
            let start = sub.find("This is free and unencumbered").context("subprocess.h's license changed; update notices.rs")?;
            let end = sub[start..].find("*/").map(|e| start + e).context("subprocess.h comment")?;
            let text: String = sub[start..end].lines().map(str::trim).collect::<Vec<_>>().join("\n");
            ensure!(classify(&text) == ["Unlicense"], "subprocess.h's license changed; update notices.rs");
            let label = "subprocess.h".to_owned();
            self.add_text("Unlicense", &text, "llama.cpp/vendor/sheredom/subprocess.h", &label);
            self.native.push(Component {
                name: label,
                version: String::new(),
                url: Some("https://github.com/sheredom/subprocess.h".into()),
                offered: "Unlicense".into(),
                elected: vec!["Unlicense".into()],
                copyright: Vec::new(),
                used_in: "llm".into(),
                note: Some("llama.cpp/vendor/sheredom; public domain".into()),
            });
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn native_file(&mut self, name: &str, version: &str, url: &str, path: &Path, expect: &str, used_in: &str, note: Option<String>) -> Result<()> {
        let text = read_text(path)?;
        ensure!(classify(&text) == [expect], "{} is no longer {expect}; update notices.rs", path.display());
        let label = if version.is_empty() { name.to_owned() } else { format!("{name} {version}") };
        self.add_text(expect, &text, &format!("{name}, LICENSE"), &label);
        self.native.push(Component {
            name: name.into(),
            version: version.into(),
            url: Some(url.into()),
            offered: expect.into(),
            elected: vec![expect.into()],
            copyright: copyright_lines(&text),
            used_in: used_in.into(),
            note,
        });
        Ok(())
    }

    // ---------------------------------------------------------------------------------------
    // Rune and the assets it compiles in

    fn rune(&mut self, g: &Graph) -> Result<()> {
        let rune = g.find("rune")?;
        let ws = workspace_dir(rune).context("Rune's workspace root")?;
        let rev = rune.source.as_deref().and_then(|s| s.rsplit_once('#')).map(|(_, r)| r.chars().take(12).collect::<String>()).unwrap_or_default();
        let license = read_text(&ws.join("LICENSE"))?;
        ensure!(classify(&license) == ["MIT"], "Rune's license changed; update notices.rs");
        self.rune_note = format!(
            "Waxseal's user interface is built with [Rune]({}) (revision `{rev}`), MIT License, {}. Its crates are listed under Rust crates. These are the other things Rune compiles into the app:",
            rune.url(),
            copyright_lines(&license).join("; ")
        );
        ensure!(
            !g.has_feature("rune-kit", "math"),
            "rune-kit's `math` feature is on: add the KaTeX fonts and RaTeX notices from Rune's THIRD_PARTY_NOTICES.md"
        );

        if g.has_feature("rune", "embedded-fonts") || g.has_feature("rune-text", "embedded-fonts") {
            for (family, file) in [("Inter", "Inter-LICENSE.txt"), ("IBM Plex Mono", "IBMPlexMono-LICENSE.txt")] {
                let path = rune.dir.join("assets").join(file);
                let text = read_text(&path)?;
                ensure!(classify(&text) == ["OFL-1.1"], "{} is no longer OFL-1.1; update notices.rs", path.display());
                let label = format!("{family} (Rune's built-in copy)");
                self.add_text("OFL-1.1", &text, &format!("rune, assets/{file}"), &label);
                self.rune_assets.push(Component {
                    name: label,
                    version: String::new(),
                    url: None,
                    offered: "OFL-1.1".into(),
                    elected: vec!["OFL-1.1".into()],
                    copyright: copyright_lines(&text),
                    used_in: "app".into(),
                    note: Some("the same font Waxseal bundles; see Fonts".into()),
                });
            }
        }

        // Chromium's cursor bitmaps: the license text is quoted in Rune's own notices.
        let rune_notices = read_text(&ws.join("THIRD_PARTY_NOTICES.md"))?;
        let section =
            rune_notices.split("\n## ").find(|s| s.contains("Chromium")).context("Rune's notices no longer mention Chromium's cursors; update notices.rs")?;
        let fence = section.find("```text").context("Chromium license block")?;
        let body = &section[fence + "```text".len()..];
        let text = body[..body.find("```").context("Chromium license block end")?].trim().to_owned();
        ensure!(classify(&text) == ["BSD-3-Clause"], "Chromium's cursor license changed; update notices.rs");
        let label = "Chromium cursor images".to_owned();
        self.add_text("BSD-3-Clause", &text, "Rune's THIRD_PARTY_NOTICES.md (Chromium's LICENSE)", &label);
        self.rune_assets.push(Component {
            name: label,
            version: String::new(),
            url: Some("https://chromium.googlesource.com/chromium/src".into()),
            offered: "BSD-3-Clause".into(),
            elected: vec!["BSD-3-Clause".into()],
            copyright: copyright_lines(&text),
            used_in: "app · Windows, Linux".into(),
            note: Some("cursor shapes Windows and Linux don't provide".into()),
        });

        // The syntax highlighter, translated from WebAssembly to Rust at build time.
        if let Ok(hl) = g.find("rune-highlights") {
            let readme = read_text(&hl.dir.join("vendor/README.md"))?;
            let version = readme
                .split("`@pierre/highlights` ")
                .nth(1)
                .map(|r| r.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().trim_end_matches('.').to_owned())
                .unwrap_or_default();
            let text = read_text(&hl.dir.join("vendor/LICENSE.md"))?;
            ensure!(classify(&text) == ["Apache-2.0"], "@pierre/highlights' license changed; update notices.rs");
            let label = format!("@pierre/highlights {version}");
            self.add_text("Apache-2.0", &text, "rune-highlights, vendor/LICENSE.md", &label);
            self.rune_assets.push(Component {
                name: "@pierre/highlights".into(),
                version,
                url: Some("https://www.npmjs.com/package/@pierre/highlights".into()),
                offered: "Apache-2.0".into(),
                elected: vec!["Apache-2.0".into()],
                copyright: copyright_lines(&text),
                used_in: "app".into(),
                note: Some("code highlighting, via rune-highlights".into()),
            });
        }
        Ok(())
    }

    // ---------------------------------------------------------------------------------------
    // Fonts

    fn fonts(&mut self, root: &Path) -> Result<()> {
        let dir = root.join("assets/fonts");
        for e in sorted_entries(&dir) {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(family_key) = name.strip_prefix("OFL-").and_then(|n| n.strip_suffix(".txt")) else { continue };
            let text = read_text(&e.path())?;
            ensure!(classify(&text) == ["OFL-1.1"], "{name} isn't the OFL; update notices.rs");
            let files: Vec<String> = sorted_entries(&dir)
                .into_iter()
                .map(|f| f.file_name().to_string_lossy().into_owned())
                .filter(|f| f.starts_with(family_key) && (f.ends_with(".ttf") || f.ends_with(".otf")))
                .collect();
            ensure!(!files.is_empty(), "no font files for {name}");
            let family = match family_key {
                "IBMPlexMono" => "IBM Plex Mono",
                other => other,
            };
            self.add_text("OFL-1.1", &text, &format!("assets/fonts/{name}"), family);
            self.fonts.push(Component {
                name: family.into(),
                version: String::new(),
                url: None,
                offered: "OFL-1.1".into(),
                elected: vec!["OFL-1.1".into()],
                copyright: copyright_lines(&text),
                used_in: "app".into(),
                note: Some(files.join(", ")),
            });
        }
        ensure!(!self.fonts.is_empty(), "no fonts found in assets/fonts");
        Ok(())
    }

    // ---------------------------------------------------------------------------------------
    // The Rust standard library

    fn standard_library(&mut self, root: &Path) -> Result<()> {
        let toolchain = read_text(&root.join("rust-toolchain.toml"))?;
        let version = toolchain
            .lines()
            .find_map(|l| l.trim().strip_prefix("channel"))
            .map(|v| v.trim_start_matches([' ', '=']).trim().trim_matches('"').to_owned())
            .unwrap_or_default();
        let label = format!("Rust standard library {version}");
        self.pending.push((label, "MIT".into()));
        self.other.push(Component {
            name: "Rust standard library".into(),
            version,
            url: Some("https://github.com/rust-lang/rust".into()),
            offered: "MIT OR Apache-2.0".into(),
            elected: vec!["MIT".into()],
            copyright: vec!["Copyright: The Rust Project Developers (see https://thanks.rust-lang.org)".into()],
            used_in: "all".into(),
            note: Some(
                "`std`, `core`, `alloc` and the crates they use; their full notices are in the toolchain's `share/doc/rust/COPYRIGHT-library.html`".into(),
            ),
        });
        Ok(())
    }

    /// Components without a license file get the text most packages ship for that license.
    fn fill_standard_texts(&mut self) -> Result<()> {
        let pending = std::mem::take(&mut self.pending);
        for (user, id) in pending {
            let best = self.texts.iter().enumerate().filter(|(_, t)| t.id == id).max_by_key(|(i, t)| (t.users.len(), std::cmp::Reverse(*i))).map(|(i, _)| i);
            match best {
                Some(i) => {
                    self.texts[i].users.insert(user);
                }
                None => self.review.unidentified.push(format!("{user}: no {id} text found in any package to quote; add it by hand")),
            }
        }
        Ok(())
    }

    // ---------------------------------------------------------------------------------------
    // Rendering

    fn render(&self, g: &Graph) -> String {
        let mut o = String::new();
        let version = env!("CARGO_PKG_VERSION");
        let _ = writeln!(o, "# Third-party notices\n");
        let _ = writeln!(
            o,
            "Waxseal includes open-source software and fonts. This file lists every third-party component compiled into the Waxseal app (`waxseal`) and its two engine processes (`waxseal-stt` for speech recognition, `waxseal-llm` for notes) on macOS, Windows and Linux, with its copyright notices and license. The license texts are at the end. Waxseal itself is proprietary; see `LICENSE` and `EULA.md`.\n"
        );
        let _ = writeln!(
            o,
            "Generated by `cargo xtask notices` from `Cargo.lock` for Waxseal {version}. Don't edit this file by hand: change `xtask/src/notices.rs` and run the command again.\n"
        );
        let _ = writeln!(
            o,
            "In the *Used in* columns, **app** is `waxseal`, **stt** is `waxseal-stt` and **llm** is `waxseal-llm`; **all** means all three, on every platform.\n"
        );
        let _ = writeln!(o, "## Contents\n");
        for (i, (title, anchor)) in [
            ("Review needed", "review-needed"),
            ("Summary", "summary"),
            ("Native libraries", "native-libraries"),
            ("Rune", "rune"),
            ("Fonts", "fonts"),
            ("Rust standard library", "rust-standard-library"),
            ("Rust crates", "rust-crates"),
            ("Models (downloaded, not bundled)", "models-downloaded-not-bundled"),
            ("License texts", "license-texts"),
            ("Additional notices", "additional-notices"),
            ("How this list was made", "how-this-list-was-made"),
        ]
        .iter()
        .enumerate()
        {
            let _ = writeln!(o, "{}. [{title}](#{anchor})", i + 1);
        }
        o.push('\n');
        self.render_review(&mut o);
        self.render_summary(&mut o);

        let _ = writeln!(o, "## Native libraries\n");
        let _ = writeln!(
            o,
            "C and C++ code that `whisper-rs-sys` and `llama-cpp-sys-2` build with CMake and link into the engine processes. Each engine has its own copy of ggml.\n"
        );
        component_table(&mut o, &self.native, false);

        let _ = writeln!(o, "## Rune\n");
        let _ = writeln!(o, "{}\n", self.rune_note);
        component_table(&mut o, &self.rune_assets, false);

        let _ = writeln!(o, "## Fonts\n");
        let _ = writeln!(o, "Compiled into the app for its interface and embedded, as subsets, in the PDFs it exports. The fonts are used unmodified.\n");
        component_table(&mut o, &self.fonts, false);

        let _ = writeln!(o, "## Rust standard library\n");
        let _ = writeln!(o, "Compiled into every Rust program.\n");
        component_table(&mut o, &self.other, false);

        let _ = writeln!(o, "## Rust crates\n");
        let _ = writeln!(
            o,
            "{} crates, grouped by the license Waxseal uses them under. *Offered under* is the license each crate declares; where it offers a choice, the license used is the first in this order that the crate ships a text for: {}.\n",
            self.crates.len(),
            PREFERENCE.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", ")
        );
        let mut groups: BTreeMap<String, Vec<&Component>> = BTreeMap::new();
        for c in &self.crates {
            groups.entry(c.elected.join(" AND ")).or_default().push(c);
        }
        let mut order: Vec<(&String, &Vec<&Component>)> = groups.iter().collect();
        order.sort_by_key(|(k, v)| (std::cmp::Reverse(v.len()), (*k).clone()));
        for (license, members) in order {
            let title = if license.is_empty() {
                "No license identified".to_owned()
            } else {
                license.split(" AND ").map(license_name).collect::<Vec<_>>().join(" and ")
            };
            let _ = writeln!(o, "### {title} ({})\n", members.len());
            let owned: Vec<Component> = members.iter().map(|c| (*c).clone()).collect();
            component_table(&mut o, &owned, true);
        }

        render_models(&mut o);
        self.render_texts(&mut o);
        self.render_extras(&mut o);
        self.render_method(&mut o, g);
        while o.ends_with("\n\n") {
            o.pop();
        }
        o
    }

    fn render_review(&self, o: &mut String) {
        let r = &self.review;
        let _ = writeln!(o, "## Review needed\n");
        let _ = writeln!(
            o,
            "For the maintainers, before each release. This section is generated: an item disappears when its list is empty. None of these stops Waxseal from being sold as a closed-source app, but the MPL-2.0 and copyleft items need the steps described.\n"
        );
        if !r.mpl.is_empty() {
            let _ = writeln!(o, "### MPL-2.0 components ({})\n", r.mpl.values().map(Vec::len).sum::<usize>());
            let _ = writeln!(
                o,
                "The Mozilla Public License is copyleft per file. These crates are used unmodified, and shipping them in a closed-source app is allowed if: (1) this file includes the MPL-2.0 text (it does, under License texts); (2) people who get the app are told where to get the source code of these files — each is published on crates.io, linked below; (3) Waxseal's own terms don't restrict their rights to those files — `EULA.md` says open-source components are licensed under their own terms; and (4) any change made to these files is published under the MPL-2.0 (there are none).\n"
            );
            for ((what, used_in), links) in &r.mpl {
                let what = if what.is_empty() { String::new() } else { format!(" — {what}") };
                let _ = writeln!(o, "- {} (used in {used_in}){what}", links.join(", "));
            }
            o.push('\n');
        }
        if !r.copyleft.is_empty() {
            let _ = writeln!(o, "### Copyleft licenses ({})\n", r.copyleft.len());
            for (label, (files, used_in, what)) in &r.copyleft {
                let what = what.map(|w| format!(" {w}.")).unwrap_or_default();
                let _ = writeln!(o, "- **{label}** (used in {used_in}): {}.{what}", files.join("; "));
            }
            o.push('\n');
        }
        if !r.no_declared.is_empty() {
            let _ = writeln!(o, "### Packages that declare no license ({})\n", r.no_declared.len());
            for m in &r.no_declared {
                let _ = writeln!(o, "- {m}");
            }
            o.push('\n');
        }
        if !r.undeclared.is_empty() {
            let _ = writeln!(o, "### License texts the package metadata doesn't declare ({})\n", r.undeclared.len());
            let _ = writeln!(
                o,
                "Usually code a package bundles from elsewhere. Each file is reproduced under Additional notices; check that nothing more than attribution is needed.\n"
            );
            for (label, (files, what)) in &r.undeclared {
                let what = what.map(|w| format!(" — {w}")).unwrap_or_default();
                let _ = writeln!(o, "- {label}: {}{what}", files.join("; "));
            }
            o.push('\n');
        }
        if !r.no_file.is_empty() {
            let total: usize = r.no_file.values().map(Vec::len).sum();
            let _ = writeln!(o, "### Packages that publish no license file ({total})\n");
            let _ = writeln!(
                o,
                "These packages contain no license text. This file uses the standard text of the license they declare and, where a copyright line is needed, credits the authors named in Cargo.toml. Confirm the copyright lines against each project's repository.\n"
            );
            for (repo, crates) in &r.no_file {
                let _ = writeln!(o, "- {repo}: {}", crates.join(", "));
            }
            o.push('\n');
        }
        if !r.unidentified.is_empty() {
            let _ = writeln!(o, "### Files the generator couldn't identify ({})\n", r.unidentified.len());
            for m in &r.unidentified {
                let _ = writeln!(o, "- {m}");
            }
            o.push('\n');
        }
        let _ = writeln!(o, "### Also check (not generated)\n");
        let _ = writeln!(
            o,
            "- **Rust standard library.** Every Rust binary contains parts of `std` and the crates it uses. They are permissively licensed; their notices are in the toolchain's `share/doc/rust/COPYRIGHT-library.html`. Consider shipping that file next to this one.\n\
             - **Vulkan headers (Windows and Linux).** With the `vulkan` feature, ggml's Vulkan backend is compiled against the Vulkan SDK on the build machine, and some header code ends up in the engines. Add the notices of the SDK version the release builds use.\n\
             - **System libraries.** The binaries use libraries that come with the operating system and are not shipped with Waxseal: system frameworks on macOS; system DLLs and the Visual C++ runtime on Windows; glibc, libstdc++, ALSA (`libasound`), fontconfig, the Wayland and X11 client libraries and the Vulkan loader on Linux. If a package bundles any of them (an AppImage, or the Visual C++ redistributable in the Windows installer), add their license notices — `libasound` is LGPL-2.1-or-later.\n\
             - **Where users see this file.** The app's *Third-party notices* link opens `notices/` on the website. Publish this file there, and ship it inside each package (`packaging/macos/build-app.sh` copies it into `Waxseal.app`).\n"
        );
    }

    fn render_summary(&self, o: &mut String) {
        let _ = writeln!(o, "## Summary\n");
        let mut counts: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for c in &self.crates {
            counts.entry(c.elected.join(" AND ")).or_default().0 += 1;
        }
        for c in self.native.iter().chain(&self.rune_assets).chain(&self.fonts).chain(&self.other) {
            counts.entry(c.elected.join(" AND ")).or_default().1 += 1;
        }
        let mut rows: Vec<(&String, &(usize, usize))> = counts.iter().collect();
        rows.sort_by_key(|(k, (a, b))| (std::cmp::Reverse(a + b), (*k).clone()));
        let _ = writeln!(o, "| License used | Rust crates | Other components |");
        let _ = writeln!(o, "| --- | ---: | ---: |");
        for (k, (a, b)) in rows {
            let name = if k.is_empty() { "No license identified".to_owned() } else { format!("`{k}`") };
            let _ = writeln!(o, "| {name} | {a} | {b} |");
        }
        let others = self.native.len() + self.rune_assets.len() + self.fonts.len() + self.other.len();
        let _ = writeln!(o, "| **Total** | **{}** | **{others}** |\n", self.crates.len());
    }

    fn render_texts(&self, o: &mut String) {
        let _ = writeln!(o, "## License texts\n");
        let _ = writeln!(
            o,
            "Each distinct license text appears once, reproduced from a component's own license file with its copyright lines removed (they are listed with each component above). *Used by* lists the components it applies to.\n"
        );
        let mut order: Vec<usize> = (0..self.texts.len()).collect();
        order.sort_by_key(|i| {
            let t = &self.texts[*i];
            (rank(t.id.split(" + ").next().unwrap_or(&t.id)), t.id.clone(), std::cmp::Reverse(t.users.len()), t.source.clone())
        });
        let mut variants: HashMap<&str, usize> = HashMap::new();
        for t in &self.texts {
            *variants.entry(t.id.as_str()).or_default() += 1;
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for i in order {
            let t = &self.texts[i];
            let n = seen.entry(t.id.as_str()).or_default();
            *n += 1;
            let names = t.id.split(" + ").map(license_name).collect::<Vec<_>>().join(" + ");
            let total = variants[t.id.as_str()];
            if total > 1 {
                let _ = writeln!(o, "### {names} (`{}`), text {} of {total}\n", t.id, n);
            } else {
                let _ = writeln!(o, "### {names} (`{}`)\n", t.id);
            }
            let users: Vec<&str> = t.users.iter().map(String::as_str).collect();
            let _ = writeln!(o, "Used by ({}): {}\n", users.len(), users.join(", "));
            let _ = writeln!(o, "Text from: {}\n", t.source);
            let _ = writeln!(o, "````text\n{}\n````\n", t.body);
        }
    }

    fn render_extras(&self, o: &mut String) {
        let _ = writeln!(o, "## Additional notices\n");
        let _ = writeln!(
            o,
            "Notice files, and license files that cover several licenses or that the generator couldn't match to one, reproduced as they are, copyright lines included. License files for a single license are under License texts, and their copyright lines are listed with the package they come from.\n"
        );
        if self.extras.is_empty() {
            let _ = writeln!(o, "None.\n");
        }
        let mut order: Vec<&Extra> = self.extras.iter().collect();
        order.sort_by(|a, b| a.title.cmp(&b.title));
        for e in order {
            let _ = writeln!(o, "### {}\n", e.title);
            if e.users.len() > 1 {
                let _ = writeln!(o, "Also in: {}\n", e.users.iter().skip(1).cloned().collect::<Vec<_>>().join(", "));
            }
            let _ = writeln!(o, "````text\n{}\n````\n", e.text);
        }
    }

    fn render_method(&self, o: &mut String, g: &Graph) {
        let _ = writeln!(o, "## How this list was made\n");
        let platforms: Vec<String> = PLATFORMS.iter().map(|p| format!("{} (`{}`, features `{}`)", p.name, p.triples.join("`, `"), p.features)).collect();
        let _ = writeln!(
            o,
            "- **What is included.** `cargo metadata --frozen` resolves the dependency graph from `Cargo.lock`, once per platform: {}. From the three binaries, only normal dependencies are followed. Build dependencies, dev dependencies and procedural macros are left out, with anything only they use: they run inside the compiler, and none of their code is linked into the binaries. Every crate reached through a normal dependency is listed, even where the linker may drop all of its code.",
            platforms.join("; ")
        );
        let _ = writeln!(
            o,
            "- **Left out as compile-time only** ({} procedural macros): {}.",
            g.proc_macros.len(),
            g.proc_macros.iter().cloned().collect::<Vec<_>>().join(", ")
        );
        let _ = writeln!(
            o,
            "- **Which license.** Each package's license files are read from the local Cargo cache and identified by their text. Where a package offers a choice, the first license in the preference order that it ships a text for is used. A package without license files uses the files of a package from the same repository, or of its workspace root if its Cargo.toml inherits the license from there; failing that, the standard text is used and the gap is listed under Review needed."
        );
        let _ = writeln!(
            o,
            "- **Bundled code.** License files deeper in a package's source tree belong to code it bundles. Their texts are included like any other, and their copyright lines are listed with the package, marked with the file they come from. Tests, examples, benchmarks and documentation are skipped, and so are these, which aren't compiled in: {}.",
            NOT_COMPILED.iter().map(|(c, p, why)| format!("`{c}/{p}` ({why})")).collect::<Vec<_>>().join(", ")
        );
        let _ = writeln!(
            o,
            "- **Native code** is described by the generator from the vendored sources: the license files of whisper.cpp, llama.cpp and cpp-httplib, the license comments in tinyBLAS and subprocess.h, and the copyright credits in ggml and JSON for Modern C++. llama.cpp's `vendor/` also holds code for features Waxseal doesn't build (the hashing library, miniaudio and stb, which only its multimodal library uses).\n"
        );
    }
}

fn render_models(o: &mut String) {
    use waxseal_core::engines::{LLM_MODELS, STT_MODELS};
    let _ = writeln!(o, "## Models (downloaded, not bundled)\n");
    let _ = writeln!(
        o,
        "The model files are not part of the download or the installed app. On first run, and when a model is added in Settings, Waxseal downloads the ones chosen from Hugging Face at pinned revisions and checks each against its SHA-256 before use. They are published by third parties under these licenses:\n"
    );
    let _ = writeln!(o, "| Model | File | Size | License | Downloaded from |");
    let _ = writeln!(o, "| --- | --- | ---: | --- | --- |");
    for m in STT_MODELS.iter().chain(LLM_MODELS.iter()) {
        let _ = writeln!(o, "| {} | `{}` | {} | {} | <{}> |", m.name, m.file, m.size_label(), cell(m.license), m.url);
    }
    o.push('\n');
}

fn component_table(o: &mut String, items: &[Component], crates: bool) {
    if crates {
        let _ = writeln!(o, "| Crate | Version | Offered under | Copyright | Used in |");
        let _ = writeln!(o, "| --- | --- | --- | --- | --- |");
    } else {
        let _ = writeln!(o, "| Component | Version | License | Copyright | Used in |");
        let _ = writeln!(o, "| --- | --- | --- | --- | --- |");
    }
    for c in items {
        let name = match &c.url {
            Some(u) => format!("[{}]({u})", cell(&c.name)),
            None => cell(&c.name),
        };
        let license = if crates { format!("`{}`", c.offered) } else { format!("`{}`", c.elected.join(" AND ")) };
        let mut copyright: Vec<String> = c.copyright.iter().map(|l| cell(l)).collect();
        if let Some(n) = &c.note {
            copyright.push(format!("*{}*", cell(n)));
        }
        let copyright = if copyright.is_empty() { "—".to_owned() } else { copyright.join("<br>") };
        let version = if c.version.is_empty() { "—".to_owned() } else { cell(&c.version) };
        let _ = writeln!(o, "| {name} | {version} | {license} | {copyright} | {} |", c.used_in);
    }
    o.push('\n');
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace('<', "&lt;").replace('>', "&gt;").replace('\n', " ")
}

fn is_notice_name(shown: &str) -> bool {
    let n = shown.rsplit('/').next().unwrap_or(shown).to_ascii_lowercase();
    n.starts_with("notice") || n.contains("third")
}

fn dedup_keep_order(v: &mut Vec<String>) {
    let mut seen = HashSet::new();
    v.retain(|x| seen.insert(x.clone()));
}

/// `project("whisper.cpp" VERSION 1.8.3)` → `1.8.3`.
fn cmake_project_version(path: &Path, project: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    text.lines().find_map(|l| {
        let l = l.trim();
        let rest = l.strip_prefix("project(")?;
        if !rest.contains(&format!("\"{project}\"")) {
            return None;
        }
        let v = rest.split("VERSION").nth(1)?;
        Some(v.trim().trim_end_matches(')').trim().to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIT: &str = "MIT License\n\nCopyright (c) 2020 Someone\n\nPermission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the \"Software\"), to deal in the Software without restriction.\n\nThe above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.\n\nTHE SOFTWARE IS PROVIDED \"AS IS\".";

    #[test]
    fn parses_spdx_choices() {
        let c = |s: &str| choices(&parse_spdx(s).unwrap());
        assert_eq!(c("MIT OR Apache-2.0"), vec![vec!["Apache-2.0".to_string()], vec!["MIT".to_string()]]);
        assert_eq!(c("MIT/Apache-2.0"), vec![vec!["Apache-2.0".to_string()], vec!["MIT".to_string()]]);
        assert_eq!(c("(MIT OR Apache-2.0) AND Unicode-3.0").len(), 2);
        assert!(c("(MIT OR Apache-2.0) AND Unicode-3.0").iter().all(|o| o.contains(&"Unicode-3.0".to_string())));
        assert_eq!(c("Apache-2.0 WITH LLVM-exception OR MIT")[0], vec!["Apache-2.0 WITH LLVM-exception".to_string()]);
        assert!(parse_spdx("MIT OR").is_err());
    }

    #[test]
    fn recognises_texts_not_pointers() {
        assert_eq!(classify(MIT), ["MIT"]);
        assert!(classify("Licensed under either of Apache License, Version 2.0 or MIT license at your option.").is_empty());
    }

    #[test]
    fn finds_copyright_lines_but_not_license_sentences() {
        assert_eq!(copyright_lines(MIT), ["Copyright (c) 2020 Someone"]);
        assert!(copyright_line("copyright notice that is included in or attached to the work").is_none());
        assert!(copyright_line("(c) You must retain, in the Source form").is_none());
        assert_eq!(copyright_line("Copyright [yyyy] [name of copyright owner]").map(|(_, real)| real), Some(false));
        assert_eq!(copyright_line("// Copyright 2024 Mozilla Foundation").map(|(l, _)| l).as_deref(), Some("Copyright 2024 Mozilla Foundation"));
    }

    #[test]
    fn keeps_multi_line_copyright_statements_together() {
        let xiph = "Copyright 2001-2023 Xiph.Org, Skype Limited,\n                    Jean-Marc Valin\n\nRedistribution and use in source and binary forms, with or without modification.";
        assert_eq!(copyright_lines(xiph), ["Copyright 2001-2023 Xiph.Org, Skype Limited, Jean-Marc Valin"]);
        assert!(license_body(xiph).starts_with("Redistribution"));
        let bsd = "Copyright (c) 2010, Someone\nAll rights reserved.\n\nRedistribution and use";
        assert_eq!(copyright_lines(bsd), ["Copyright (c) 2010, Someone All rights reserved."]);
    }

    #[test]
    fn groups_texts_that_differ_only_in_copyright_and_layout() {
        let other =
            MIT.replace("Copyright (c) 2020 Someone", "Copyright (c) 1999 Someone Else").replace("MIT License", "The MIT License (MIT)").replace(". ", ".\n");
        assert_eq!(body_key("MIT", &license_body(MIT)), body_key("MIT", &license_body(&other)));
        assert_eq!(plain_urls("see <https://unlicense.org> now"), plain_urls("see <http://unlicense.org/> now"));
        assert_eq!(plain_urls("at https://mozilla.org/mpl/2.0/."), plain_urls("at http://mozilla.org/mpl/2.0/."));
    }

    #[test]
    fn prefers_a_license_with_a_file() {
        let options = vec![vec!["Apache-2.0".to_string()], vec!["MIT".to_string()]];
        let apache = LicFile { shown: "LICENSE-APACHE".into(), text: String::new(), ids: vec!["Apache-2.0"], nested: false, borrowed: None };
        let mit = LicFile { shown: "LICENSE-MIT".into(), text: String::new(), ids: vec!["MIT"], nested: false, borrowed: None };
        assert_eq!(elect(&options, std::slice::from_ref(&apache)), ["Apache-2.0"]);
        assert_eq!(elect(&options, &[apache, mit]), ["MIT"]);
        assert_eq!(elect(&options, &[]), ["MIT"]);
    }
}
