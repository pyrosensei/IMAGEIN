use super::*;
use jobs::{Session, Stage};
use std::{fs, sync::mpsc, time::Duration};
fn source(dir: &Path) -> Photo {
    let p = dir.join("परीक्षा 01 & A (1) 測試.png");
    fs::copy("docs/Field School.png", &p).unwrap();
    Photo::open(&p).unwrap()
}
fn fit(photo: &Photo, r: Request) -> Proof {
    photo.fit(r, &AtomicBool::new(false)).unwrap()
}
fn alpha(dir: &Path) -> Photo {
    let img = image::RgbaImage::from_fn(337, 100, |x, y| {
        image::Rgba([x as u8, 32, 17, if x > y { 0 } else { (x + y) as u8 }])
    });
    let path = dir.join("signature.png");
    img.save(&path).unwrap();
    Photo::open(&path).unwrap()
}
#[test]
fn reject_bad_inputs_and_early_stop() {
    let dir = test_dir("reject");
    assert!(Photo::open(&dir.join("none")).is_err());
    assert!(Pixels::decode(b"junk").is_err());
    assert!(Pixels::decode(b"\x89PNG\r\n\x1a\n").is_err());
    let mut wide = Vec::new();
    {
        let mut e = png::Encoder::new(&mut wide, 8193, 1);
        e.set_color(png::ColorType::Rgb);
        e.write_header()
            .unwrap()
            .write_image_data(&vec![55; 8193 * 3])
            .unwrap();
    }
    assert!(Pixels::decode(&wide).is_err());
    let mut animated = Vec::new();
    {
        let mut e = png::Encoder::new(&mut animated, 2, 2);
        e.set_color(png::ColorType::Rgb);
        e.set_animated(2, 1).unwrap();
        let mut w = e.write_header().unwrap();
        w.write_image_data(&[30; 12]).unwrap();
        w.write_image_data(&[50; 12]).unwrap();
    }
    assert!(Pixels::decode(&animated).is_err());
    let input = source(&dir);
    assert!(
        input
            .fit(Request::default(), &AtomicBool::new(true))
            .is_err()
    );
    assert!(jobs::one_path(vec![]).is_err());
    assert!(jobs::one_path(vec!["one".into(), "two".into()]).is_err());
    assert_eq!(
        jobs::one_path(vec![input.path.clone()]).unwrap(),
        input.path
    );
}
#[test]
fn exact_reuse_fresh_and_strict_maximum() {
    let dir = test_dir("already fits");
    let p = source(&dir);
    let proof = fit(
        &p,
        Request {
            format: Some(Format::Jpg),
            ceiling: 137000,
            ..Default::default()
        },
    );
    let path = proof.save(&p, None).unwrap();
    let jpg = Photo::open(&path).unwrap();
    assert!(jpg.size < 137000);
    let reused = fit(&jpg, Request::default());
    assert!(reused.original && reused.bytes().is_none());
    assert_eq!(reused.size, jpg.size);
    assert!(Arc::ptr_eq(&jpg.pixels, &reused.pixels));
    assert!(reused.save(&jpg, None).is_err());
    let fresh = fit(
        &jpg,
        Request {
            fresh: true,
            format: Some(Format::Jpg),
            ..Default::default()
        },
    );
    assert!(!fresh.original);
    let strict = fit(
        &jpg,
        Request {
            ceiling: jpg.size,
            ..Default::default()
        },
    );
    assert!(!strict.original && strict.size < jpg.size);
    assert!(jpg.unchanged());
}
#[test]
fn no_replacement_no_partial_commit() {
    let dir = test_dir("collision");
    let p = source(&dir);
    let proof = fit(
        &p,
        Request {
            ceiling: 137000,
            format: Some(Format::Png),
            ..Default::default()
        },
    );
    let other = dir.join(proof.suggested(&p.path, 1));
    fs::write(&other, b"never overwrite").unwrap();
    assert!(proof.save(&p, Some(&other)).is_err());
    assert!(proof.save(&p, Some(&p.path)).is_err());
    assert!(proof.save(&p, Some(&dir.join("wrong.jpg"))).is_err());
    assert!(proof.save(&p, Some(&dir.join("missing/copy.png"))).is_err());
    for i in 2..=3 {
        let out = proof.save(&p, None).unwrap();
        assert_eq!(out, dir.join(proof.suggested(&p.path, i)));
        assert_eq!(fs::read(&out).unwrap(), proof.bytes().unwrap());
        assert_eq!(Photo::open(&out).unwrap().pixels, proof.pixels);
    }
    assert!(p.unchanged());
    assert_eq!(fs::read(&other).unwrap(), b"never overwrite");
    assert!(
        fs::read_dir(&dir).unwrap().all(|x| !x
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tmp"))
    );
    fs::write(&p.path, b"external change").unwrap();
    assert!(proof.save(&p, None).is_err());
    assert!(ensure_original(&p).is_err());
}
#[test]
fn alpha_policy() {
    let dir = test_dir("alpha");
    let p = alpha(&dir);
    assert!(p.pixels.alpha);
    assert!(fit(&p, Request::default()).original);
    let mut r = Request {
        format: Some(Format::Jpg),
        ..Default::default()
    };
    assert!(p.fit(r, &AtomicBool::new(false)).is_err());
    r.white = true;
    let flat = fit(&p, r);
    assert!(!flat.pixels.alpha);
    assert!(flat.pixels.data[750..753].iter().all(|v| *v >= 248));
    for f in [Format::Png, Format::WebP] {
        let proof = fit(
            &p,
            Request {
                format: Some(f),
                fresh: true,
                ..Default::default()
            },
        );
        assert!(proof.pixels.alpha);
        assert_eq!(proof.pixels, p.pixels);
        let out = proof.save(&p, None).unwrap();
        assert_eq!(Photo::open(&out).unwrap().pixels, proof.pixels);
    }
    let a = fit(
        &p,
        Request {
            format: Some(Format::WebP),
            quality: Some(85),
            ..Default::default()
        },
    );
    assert!(a.pixels.alpha);
    assert!(
        p.pixels
            .data
            .iter()
            .skip(3)
            .step_by(4)
            .eq(a.pixels.data.iter().skip(3).step_by(4))
    );
    assert!(p.unchanged());
}
#[test]
fn choices_keep_dimensions_and_impossible() {
    let dir = test_dir("fixed settings");
    let p = source(&dir);
    let low = Request {
        ceiling: 1000,
        ..Default::default()
    };
    for fmt in [
        None,
        Some(Format::Jpg),
        Some(Format::Png),
        Some(Format::WebP),
    ] {
        assert!(
            p.fit(Request { format: fmt, ..low }, &AtomicBool::new(false))
                .is_err(),
            "{fmt:?}"
        );
    }
    let png = Request {
        format: Some(Format::Png),
        ceiling: 12000,
        ..Default::default()
    };
    assert!(p.fit(png, &AtomicBool::new(false)).is_err());
    let bounded = fit(
        &p,
        Request {
            max_width: Some(512),
            max_height: Some(500),
            ..Default::default()
        },
    );
    assert_eq!(bounded.pixels.dims(), (512, 328));
    for (format, q) in [(Format::Jpg, 90), (Format::WebP, 80)] {
        let r = Request {
            format: Some(format),
            quality: Some(q),
            ceiling: 50000,
            ..Default::default()
        };
        let copy = fit(&p, r);
        assert_eq!(copy.encoding, Encoding::Quality(q));
        assert!(copy.size < r.ceiling);
        if copy.pixels.width < p.pixels.width {
            assert!(
                p.fit(Request { keep: true, ..r }, &AtomicBool::new(false))
                    .is_err()
            );
        }
    }
}
fn wait(s: &mut Session, events: &mpsc::Receiver<()>) {
    while matches!(s.stage, Stage::Reading | Stage::Preparing | Stage::Saving) {
        events.recv_timeout(Duration::from_secs(30)).unwrap();
        s.poll();
    }
}
#[test]
fn edits_drops_and_save_intent() {
    let dir = test_dir("rapid");
    let p = source(&dir);
    let transparent = alpha(&dir);
    let (tx, rx) = mpsc::channel();
    let mut s = Session::new(move || tx.send(()).unwrap());
    s.open(Ok(p.path.clone()));
    s.save(None);
    assert!(s.queued());
    let r = Request {
        ceiling: 137000,
        ..Default::default()
    };
    s.edit(Ok(r));
    assert!(!s.queued());
    wait(&mut s, &rx);
    assert_eq!(s.stage, Stage::Ready);
    assert_eq!(s.proof.as_ref().unwrap().request, r);
    let decoded = s.photo.clone().unwrap();
    for i in 1..=30 {
        s.edit(Ok(Request {
            ceiling: i * 10000,
            ..r
        }));
        assert!(s.proof.is_none());
        s.begin();
        s.save(None);
    }
    s.edit(Err("incomplete edit".into()));
    assert!(!s.queued());
    assert_eq!(s.stage, Stage::Error);
    assert!(Arc::ptr_eq(&decoded, s.photo.as_ref().unwrap()));
    for _ in 0..40 {
        s.open(Ok(p.path.clone()));
    }
    s.open(Ok(transparent.path.clone()));
    let r = Request {
        format: Some(Format::Jpg),
        white: false,
        ..r
    };
    s.edit(Ok(r));
    s.save(None);
    wait(&mut s, &rx);
    assert_eq!(s.stage, Stage::Error);
    assert!(s.saved.is_none());
    assert!(s.photo.as_ref().unwrap().pixels.alpha);
    s.edit(Ok(Request { white: true, ..r }));
    s.save(None);
    s.cancel_intent();
    wait(&mut s, &rx);
    assert_eq!(s.stage, Stage::Ready);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    s.edit(Ok(Request {
        white: true,
        ceiling: 100000,
        max_width: Some(200),
        ..r
    }));
    s.save(None);
    wait(&mut s, &rx);
    assert_eq!(s.stage, Stage::Saved);
    let path = s.saved.as_ref().unwrap();
    assert_eq!(path.file_name().unwrap(), "signature-under-100KB.jpg");
    assert_eq!(Photo::open(path).unwrap().pixels.width, 200);
    assert!(transparent.unchanged() && p.unchanged());
}

#[test]
fn exif_rotation_applied_once_in_every_format() {
    let dir = test_dir("orientation");
    let raw = image::RgbImage::from_fn(128, 64, |x, _| {
        if x < 64 {
            image::Rgb([238, 10, 10])
        } else {
            image::Rgb([8, 8, 235])
        }
    });
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
        .encode_image(&raw)
        .unwrap();
    // Minimal little-endian TIFF, one IFD entry. Orientation 8 is 90° CCW.
    let metadata = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x08\0\0\0\0\0\0\0";
    let mut phone = vec![0xff, 0xd8, 0xff, 0xe1];
    phone.extend(((metadata.len() + 2) as u16).to_be_bytes());
    phone.extend(metadata);
    phone.extend(&jpeg[2..]);
    let path = dir.join("rotated.JPG");
    fs::write(&path, &phone).unwrap();
    let p = Photo::open(&path).unwrap();
    assert_eq!(p.pixels.dims(), (64, 128));
    assert!(p.pixels.data[2] > 200);
    for fmt in [Format::Jpg, Format::Png, Format::WebP] {
        let proof = fit(
            &p,
            Request {
                fresh: true,
                format: Some(fmt),
                max_width: Some(48),
                ..Default::default()
            },
        );
        let out = proof.save(&p, None).unwrap();
        let saved = Photo::open(&out).unwrap();
        assert_eq!(saved.pixels.dims(), (48, 96));
        let data = &saved.pixels.data;
        assert!(data[2] > 185 && data[data.len() - 3] > 185);
        assert!(p.unchanged());
    }
}
#[test]
fn staging_validation_failure_only_cleans_our_file() {
    let dir = test_dir("staging");
    let source = source(&dir);
    let mut bad = fit(&source, Request::default());
    bad.bytes.truncate(30);
    let unrelated = dir.join(".fits-999-1.tmp");
    fs::write(&unrelated, b"belongs to someone else").unwrap();
    assert!(bad.save(&source, None).is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    assert_eq!(fs::read(&unrelated).unwrap(), b"belongs to someone else");
    assert!(source.unchanged());
}
#[test]
fn two_windows_compete_for_a_sibling_safely() {
    let dir = test_dir("concurrent");
    let p = source(&dir);
    let proof = fit(&p, Request::default());
    let results = std::thread::scope(|scope| {
        let a = scope.spawn(|| proof.save(&p, None).unwrap());
        let b = scope.spawn(|| proof.save(&p, None).unwrap());
        [a.join().unwrap(), b.join().unwrap()]
    });
    assert_ne!(results[0], results[1]);
    for result in results {
        assert_eq!(fs::read(result).unwrap(), proof.bytes().unwrap());
    }
    assert!(p.unchanged());
}
#[test]
fn downscale_alpha_cannot_add_a_black_fringe() {
    let src = Pixels {
        width: 4,
        height: 1,
        alpha: true,
        data: vec![
            255, 255, 255, 255, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0,
        ],
    };
    let scaled = src.resized(1, 1, None).unwrap();
    assert!((120..=135).contains(&scaled.data[3]));
    assert!(scaled.data[..3].iter().all(|c| *c >= 250));
}
#[test]
fn png_stream_success_and_exclusive_limit() {
    let p = Pixels {
        width: 1800,
        height: 1400,
        data: vec![92; 1800 * 1400 * 3],
        alpha: false,
    };
    let cancel = AtomicBool::new(false);
    let bytes = codecs::png_full(&p, 200000, &cancel).unwrap().unwrap();
    assert!(
        codecs::png_full(&p, bytes.len(), &cancel)
            .unwrap()
            .is_none()
    );
    assert!(Pixels::decode(&bytes).unwrap().0 == p);
}

#[test]
fn identical_files_at_separate_paths_are_distinct_jobs() {
    let dir = test_dir("identical");
    let original = source(&dir);
    let proof = fit(&original, Request::default());
    let other = dir.join("copy of original.png");
    fs::copy(&original.path, &other).unwrap();
    let other = Photo::open(&other).unwrap();
    assert!(proof.save(&other, None).is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    assert!(other.unchanged() && original.unchanged())
}
#[test]
fn never_change_a_fixed_quality_or_a_locked_dimension() {
    let dir = test_dir("locked");
    let original = source(&dir);
    for format in [Some(Format::Jpg), Some(Format::WebP)] {
        let request = Request {
            format,
            quality: Some(90),
            ceiling: 18000,
            keep: true,
            ..Default::default()
        };
        assert!(original.fit(request, &AtomicBool::new(false)).is_err());
        let fixed = fit(
            &original,
            Request {
                keep: false,
                ..request
            },
        );
        assert_eq!(fixed.encoding, Encoding::Quality(90));
        assert!(fixed.size < 18000 && fixed.pixels.width < original.pixels.width);
        let locked = fit(
            &original,
            Request {
                keep: true,
                ceiling: 200000,
                quality: None,
                ..request
            },
        );
        assert_eq!(locked.pixels.dims(), original.pixels.dims());
    }
}
