//! Exercise the production pipeline. Never overwrite an earlier run.
//! Additional switches: --keep --fresh --white --resize-png --q=80 --width=600 --height=800
use fits::{Format, Photo, Request, Unit, parse_limit};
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
        return Err("evaluate NEW-DIR (--suite | FILE) [auto,jpg,webp,png] [50,100,137,200,500] [--keep] [--fresh] [--white] [--resize-png] [--q=80]".into());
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
            "--keep" | "--white" | "--fresh" | "--resize-png"
        ) && !["--q=", "--width=", "--height="]
            .iter()
            .any(|key| option.starts_with(key))
        {
            return Err(format!("Unknown option {option}").into());
        }
    }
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
        .map(|s| parse_limit(s, Unit::Kb))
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
    let mut failed = 0;
    for (sample, name) in files {
        let path = absolute(name.as_ref());
        let before = Sha256::digest(fs::read(&path)?);
        let start = Instant::now();
        let photo = Photo::open(&path)?;
        let opened = ms(start);
        println!(
            "{sample} {} B  {}x{}  open {:.1} ms",
            photo.size, photo.pixels.width, photo.pixels.height, opened
        );
        for &requested in &formats {
            let format = match requested {
                "auto" => None,
                "jpg" | "jpeg" => Some(Format::Jpg),
                "png" => Some(Format::Png),
                "webp" => Some(Format::WebP),
                _ => return Err("unknown format".into()),
            };
            for &ceiling in &limits {
                let request = Request {
                    ceiling,
                    format,
                    quality,
                    max_width,
                    max_height,
                    white: flag("--white"),
                    keep: flag("--keep"),
                    fresh: flag("--fresh"),
                    shrink_png: flag("--resize-png"),
                };
                let start = Instant::now();
                let kb = ceiling as f64 / 1000.;
                let proof = match photo.fit(request, &AtomicBool::new(false)) {
                    Ok(p) => p,
                    Err(message) => {
                        failed += 1;
                        writeln!(errors, "{sample},{kb},{requested},\"{message}\"")?;
                        println!(" {kb:>5} {requested:>5}   {message}");
                        continue;
                    }
                };
                let fit = ms(start);
                let t = Instant::now();
                let out = if proof.original {
                    path.clone()
                } else {
                    let dest =
                        dir.join(format!("{sample}-{kb}-{requested}.{}", proof.format.ext()));
                    proof.save(&photo, Some(&dest))?
                };
                let save = if proof.original { 0. } else { ms(t) };
                let copy = Photo::open(&out)?;
                let data = fs::read(&out)?;
                assert!(data.len() < ceiling);
                assert_eq!(data.len(), proof.size);
                assert!(proof.bytes().is_none_or(|b| b == data));
                assert!(copy.pixels == proof.pixels);
                assert_eq!(copy.format, proof.format);
                assert!(copy.format.matches(&out));
                assert!(photo.unchanged());
                let fmt = match proof.format {
                    Format::Jpg => "JPEG",
                    Format::Png => "PNG",
                    Format::WebP => "WEBP",
                };
                let (w, h) = copy.pixels.dims();
                let setting = proof.setting();
                println!(
                    " {kb:>5} {requested:>5} → {fmt:>4} {:>8} B {w:>4}x{h:<4}  {setting:>15}  fit {fit:>7.1}  save {save:>6.1} ms",
                    proof.size
                );
                writeln!(
                    results,
                    "{sample},{kb},\"{}\",{fmt},{},{w},{h},{setting},{requested},{},{opened:.2},{fit:.2},{save:.2},{:x},{before:x}",
                    out.display(),
                    proof.size,
                    proof.original,
                    Sha256::digest(data)
                )?;
            }
        }
        assert_eq!(before, Sha256::digest(fs::read(&path)?));
    }
    if !suite && failed > 0 {
        return Err("Some requests did not fit. See errors.csv.".into());
    }
    Ok(())
}
