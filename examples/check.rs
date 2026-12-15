//! Run on local QA inputs, writing into a new directory.
use fits::Photo;
use std::{fs, path::Path, time::Instant};
fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("choose a new results directory");
    fs::create_dir(&dir).unwrap();
    for name in [
        "Flowers.jpg",
        "Field School.png",
        "Signature.png",
        "dawn.png",
    ] {
        let path = Path::new(".lab").join(name);
        let before = fs::read(&path).unwrap();
        let t = Instant::now();
        let original = Photo::open(&path).unwrap();
        let load = t.elapsed();
        if name == "Flowers.jpg" {
            assert_eq!(original.pixels.dimensions(), (1970, 4160))
        }
        if name == "Signature.png" {
            assert!(original.transparent);
            assert!(original.fit(200000, false, || false).is_err());
            assert_eq!(original.pixels.get_pixel(0, 0).0, [255; 3]);
        }
        let p = original.fit(200000, true, || false).unwrap();
        let ready = t.elapsed();
        let to = Path::new(&dir).join(format!("{name}.jpg"));
        p.save(&to).unwrap();
        let saved = Photo::open(&to).unwrap();
        assert!(saved.size < 200000);
        assert_eq!(saved.pixels, p.pixels);
        println!(
            "{name} {} {:?} -> {} {:?} Q{} decode {load:?} ready {ready:?} reopened {:?}",
            before.len(),
            original.pixels.dimensions(),
            saved.size,
            saved.pixels.dimensions(),
            p.quality,
            t.elapsed()
        );
        if name == "Flowers.jpg" {
            assert!(original.fit(1000, false, || false).is_err())
        }
        assert_eq!(before, fs::read(&path).unwrap());
    }
}
