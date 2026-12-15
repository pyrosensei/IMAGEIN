//! Exercise the production pipeline. Never overwrite an earlier run.
//! Additional switches: --keep --fresh --white --resize-png --q=80 --width=600 --height=800
use imagein::{
    Exact, Format, Geometry, Padding, Photo, Recipe, Region, Request, Source, Unit, metrics,
    parse_limit,
};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Instant,
};

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).expect("absolute path")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 2 {
        return Err("evaluate NEW-DIR (--suite | FILE) [auto,jpg,webp,png] [50,100,137,200,500|none] [--keep] [--fresh] [--white] [--resize-png] [--q=80] [--lossless] [--crop=X,Y,W,H] [--exact=WxH] [--pad=white|transparent|RRGGBB]".into());
    }
    let dir = absolute(args[0].as_ref());
    let suite = args[1] == "--suite";
    let flags = &args[2..];
    let flag = |s: &str| flags.iter().any(|arg| arg == s);
    let value = |prefix: &str| {
        flags
            .iter()
            .find_map(|s| s.strip_prefix(prefix))
            .map(str::parse::<u32>)
            .transpose()
    };
    let max_width = value("--width=")?;
    let max_height = value("--height=")?;
    for option in flags.iter().filter(|s| s.starts_with("--")) {
        if !matches!(
            option.as_str(),
            "--keep" | "--white" | "--fresh" | "--resize-png" | "--lossless"
        ) && ![
            "--q=",
            "--width=",
            "--height=",
            "--crop=",
            "--exact=",
            "--pad=",
        ]
        .iter()
        .any(|key| option.starts_with(key))
        {
            return Err(format!("Unknown option {option}").into());
        }
    }
    let item = |prefix: &str| flags.iter().find_map(|v| v.strip_prefix(prefix));
    let crop = if let Some(spec) = item("--crop=") {
        let values = spec
            .split(',')
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()?;
        let [x, y, width, height]: [u32; 4] =
            values.try_into().map_err(|_| "Expected --crop=X,Y,W,H")?;
        Some(Region {
            x,
            y,
            width,
            height,
        })
    } else {
        None
    };
    let padding = match item("--pad=") {
        None => None,
        Some("white") => Some(Padding::Solid([255; 3])),
        Some("transparent") => Some(Padding::Transparent),
        Some(hex) if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) => {
            let [_, r, g, b] = u32::from_str_radix(hex, 16)?.to_be_bytes();
            Some(Padding::Solid([r, g, b]))
        }
        _ => return Err("Use --pad=white, --pad=transparent or a six-digit RGB value.".into()),
    };
    let exact = if let Some(spec) = item("--exact=") {
        let (w, h) = spec.split_once('x').ok_or("Expected --exact=WxH")?;
        Some(Exact {
            width: w.parse()?,
            height: h.parse()?,
            padding,
        })
    } else {
        if padding.is_some() {
            return Err("Padding needs exact dimensions.".into());
        }
        None
    };
    let geometry = Geometry { crop, exact };
    let positional = flags
        .iter()
        .filter(|s| !s.starts_with("--"))
        .map(String::as_str)
        .collect::<Vec<_>>();
    if positional.len() > 2 {
        return Err("Supply just one format list and one ceiling list.".into());
    }
    let formats = positional
        .first()
        .copied()
        .unwrap_or("auto")
        .split(',')
        .collect::<Vec<_>>();
    let limits = positional
        .get(1)
        .copied()
        .unwrap_or(if suite { "50,100,137,200,500" } else { "200" })
        .split(',')
        .map(|s| {
            if s.eq_ignore_ascii_case("none") {
                Ok(None)
            } else {
                parse_limit(s, Unit::Kb).map(Some)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let quality = flags
        .iter()
        .find_map(|s| s.strip_prefix("--q="))
        .map(str::parse::<u8>)
        .transpose()?;
    let files = if suite {
        vec![
            ("photo", ".lab/Flowers.jpg"),
            ("pass", ".lab/Field School.png"),
            ("screen", ".lab/dawn.png"),
            ("alpha", ".lab/Signature.png"),
        ]
    } else {
        vec![("custom", args[1].as_str())]
    };
    fs::create_dir(&dir)?;
    let mut results = fs::File::create_new(dir.join("results.csv"))?;
    let mut errors = fs::File::create_new(dir.join("errors.csv"))?;
    writeln!(
        results,
        "sample,kb,path,format,bytes,width,height,setting,requested,reuse,open_ms,fit_ms,save_ms,sha256,source_sha256"
    )?;
    writeln!(errors, "sample,kb,requested,error")?;
    let mut phases = fs::File::create_new(dir.join("phases.csv"))?;
    writeln!(
        phases,
        "sample,kb,requested,header_ms,read_ms,decode_ms,sample_ms,samples,resize_ms,trials,encode_ms,compare_ms,proof_ms,preview_ms,verify_ms,release_ms,retained_pixels,profile_removed,depth_reduced,flattened,padded,crop,exceeds_input_limit"
    )?;
    let cancel = AtomicBool::new(false);
    let mut failed = 0;
    for (sample, name) in files {
        let path = absolute(name.as_ref());
        metrics::reset();
        let start = Instant::now();
        let source = Source::inspect(&path, &cancel)?;
        let before = source.digest();
        let opened = ms(start);
        println!(
            "{sample} {} B  {}x{}  open {:.1} ms",
            source.size, source.header.width, source.header.height, opened
        );
        for &requested in &formats {
            let format = match requested {
                "auto" => None,
                "jpg" | "jpeg" => Some(Format::Jpg),
                "png" => Some(Format::Png),
                "webp" => Some(Format::WebP),
                _ => return Err("unknown format".into()),
            };
            for &target in &limits {
                let request = Request {
                    ceiling: target.unwrap_or_default(),
                    uncapped: target.is_none(),
                    format,
                    quality,
                    max_width,
                    max_height,
                    white: flag("--white"),
                    keep: flag("--keep"),
                    fresh: flag("--fresh"),
                    shrink_png: flag("--resize-png"),
                };
                metrics::reset();
                let start = Instant::now();
                let kb =
                    target.map_or_else(|| "none".to_owned(), |n| (n as f64 / 1000.).to_string());
                let recipe = Recipe {
                    request,
                    geometry,
                    lossless: flag("--lossless"),
                };
                let pair = match source.prepare(recipe, &cancel) {
                    Ok(p) => p,
                    Err(message) => {
                        failed += 1;
                        writeln!(errors, "{sample},{kb},{requested},\"{message}\"")?;
                        println!(" {kb:>5} {requested:>5}   {message}");
                        continue;
                    }
                };
                let photo = pair.photo;
                let proof = pair.proof;
                let fit = ms(start);
                let t = Instant::now();
                let out = if proof.original {
                    imagein::ensure_original(&photo)?;
                    path.clone()
                } else {
                    let dest =
                        dir.join(format!("{sample}-{kb}-{requested}.{}", proof.format.ext()));
                    proof.save(&photo, Some(&dest))?
                };
                let save = if proof.original { 0. } else { ms(t) };
                let m = metrics::current();
                let px = photo.pixels.retained_pixel_bytes()
                    + if proof.original {
                        0
                    } else {
                        proof.pixels.retained_pixel_bytes()
                    };
                let c = proof.changes;
                writeln!(
                    phases,
                    "{sample},{kb},{requested},{opened:.3},{:.3},{:.3},{:.3},{},{:.3},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{px},{},{},{},{},{},{}",
                    m.open_ms,
                    m.decode_ms,
                    m.sample_ms,
                    m.samples,
                    m.resize_ms,
                    m.trials,
                    m.encode_ms,
                    m.compare_ms,
                    m.proof_ms,
                    m.preview_ms,
                    m.verify_ms,
                    m.release_ms,
                    c.profile_removed,
                    c.reduced_depth,
                    c.flattened,
                    c.padded,
                    c.selected_crop,
                    proof.exceeds_input_limit()
                )?;
                let hash: [u8; 32] = if let Some(bytes) = proof.bytes() {
                    proof.verify_saved(&out, &cancel)?;
                    Sha256::digest(bytes).into()
                } else {
                    let copy = Photo::open(&out)?;
                    assert_eq!(copy.pixels.digest(), proof.decoded_digest());
                    assert_eq!(copy.pixels.dims(), proof.pixels.dims());
                    assert_eq!(copy.format, proof.format);
                    assert_eq!(copy.identity().digest(), before);
                    before
                };
                assert_eq!(proof.request.byte_target(), target);
                assert!(target.is_none_or(|n| proof.size < n));
                assert_eq!(fs::metadata(&out)?.len(), proof.size as u64);
                assert!(proof.format.matches(&out));
                assert!(photo.unchanged());
                let fmt = match proof.format {
                    Format::Jpg => "JPEG",
                    Format::Png => "PNG",
                    Format::WebP => "WEBP",
                };
                let (w, h) = proof.pixels.dims();
                let setting = proof.setting();
                if proof.exceeds_input_limit() {
                    println!(
                        "  Verified export exceeds 64 MiB. IMAGEIN cannot reopen it as a new input."
                    );
                }
                println!(
                    " {kb:>5} {requested:>5} → {fmt:>4} {:>8} B {w:>4}x{h:<4}  {setting:>15}  fit {fit:>7.1}  save {save:>6.1} ms",
                    proof.size
                );
                writeln!(
                    results,
                    "{sample},{kb},\"{}\",{fmt},{},{w},{h},{setting},{requested},{},{opened:.2},{fit:.2},{save:.2},{},{}",
                    out.display(),
                    proof.size,
                    proof.original,
                    hash.iter().map(|b| format!("{b:02x}")).collect::<String>(),
                    before
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                )?;
            }
        }
        assert!(source.unchanged());
    }
    if !suite && failed > 0 {
        return Err("Some requests did not fit. See errors.csv.".into());
    }
    Ok(())
}
