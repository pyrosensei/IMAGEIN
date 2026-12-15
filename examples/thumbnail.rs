//! Optional thumbnail workload. No saving or export decisions here.
use imagein::{Photo, Source};
use std::{path::Path, sync::atomic::AtomicBool, time::Instant};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let path = Path::new(args.first().ok_or("thumbnail FILE [EDGE] [--full]")?);
    let edge = args
        .get(1)
        .map(|v| v.parse::<u32>())
        .transpose()?
        .unwrap_or(384);
    if !(1..=1024).contains(&edge) {
        return Err("Choose an edge in 1..=1024".into());
    }
    let cancel = AtomicBool::new(false);
    let t = Instant::now();
    let src = Source::inspect(path, &cancel)?;
    let header = t.elapsed().as_secs_f64() * 1000.;
    let (method, size, pixels) = if args.iter().any(|v| v == "--full") {
        let full = Photo::open(path)?;
        let size = full.pixels.dims();
        let (w, h) = full.pixels.aspect(edge.min(full.pixels.edge()));
        (
            "FullReference".to_string(),
            size,
            full.pixels.resized(w, h, None)?,
        )
    } else {
        let t = src.thumbnail(edge, &cancel)?;
        (format!("{:?}", t.method), t.decoder_size, t.pixels)
    };
    assert!(pixels.edge() <= edge);
    assert_eq!(
        pixels.width > pixels.height,
        src.header.width > src.header.height
    );
    println!(
        "{method},{},{},{},{},{header:.3},{:.3}",
        size.0,
        size.1,
        pixels.width,
        pixels.height,
        t.elapsed().as_secs_f64() * 1000.
    );
    Ok(())
}
