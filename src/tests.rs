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
fn proof_checks_the_resized_alpha_for_both_lossy_and_lossless_exports() {
    let dir = test_dir("downscaled-alpha");
    let p = alpha(&dir);
    let input = p.identity();
    let cancel = AtomicBool::new(false);
    for format in [Format::Png, Format::WebP] {
        let r = Request {
            format: Some(format),
            quality: (format == Format::WebP).then_some(80),
            max_width: Some(117),
            fresh: true,
            ..Default::default()
        };
        let recipe: Recipe = r.into();
        let plan = recipe.plan(p.pixels.width, p.pixels.height).unwrap();
        let out = fit(&p, r);
        let (w, h) = out.pixels.dims();
        assert_eq!(w, 117);
        let resized = p.pixels.resized(w, h, None).unwrap();
        let expected: Vec<_> = resized
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| px[3])
            .collect();
        assert!(out.pixels.alpha);
        assert!(
            out.pixels
                .data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|px| px[3])
                .eq(expected)
        );
        // Simulate a bad encoder returning an opaque frame instead of
        // preserving the alpha from the exact scaled input.
        let mut bad = search::Candidate::new(
            &resized,
            format,
            out.encoding,
            out.bytes().unwrap().to_vec(),
        );
        bad.expected_alpha = None;
        assert!(
            input
                .finish(recipe, plan, bad, Some(&p.pixels), false, &cancel)
                .err()
                .unwrap()
                .contains("Transparency")
        );
    }
    assert!(p.unchanged());
}

#[test]
fn simple_color_text_can_use_a_verified_exact_palette() {
    let path = test_dir("exact-index").join("colored.png");
    let color = [
        [250u8, 249, 248],
        [25, 38, 76],
        [159, 0, 121],
        [31, 81, 255],
        [0, 114, 79],
    ];
    let image = image::RgbImage::from_fn(345, 185, |x, y| {
        let ink = x % 13 < 2 && y % 17 > 7;
        image::Rgb(
            color[if ink {
                1 + ((y / 17 + x / 13) % 4) as usize
            } else {
                0
            }],
        )
    });
    image.save(&path).unwrap();
    let src = Photo::open(&path).unwrap();
    assert_eq!(score::artwork(&src.pixels), score::Artwork::FewColors);
    for format in [None, Some(Format::Png), Some(Format::WebP)] {
        let proof = fit(
            &src,
            Request {
                ceiling: 3_500,
                fresh: true,
                format,
                ..Default::default()
            },
        );
        assert_eq!(proof.pixels, src.pixels);
        assert_eq!(proof.encoding, Encoding::Lossless);
        assert_eq!(proof.format, format.unwrap_or(Format::Png));
        if format.is_none() {
            assert_eq!(proof.bytes().unwrap()[25], 3);
        }
        assert!(proof.size < 3_500);
        assert_eq!(
            Photo::open(&proof.save(&src, None).unwrap())
                .unwrap()
                .pixels,
            src.pixels
        );
    }
    assert!(src.unchanged());
}

#[test]
fn indexed_webp_is_a_measured_lossy_candidate_never_a_lossless_claim() {
    let pixels = Pixels::packed(
        320,
        200,
        false,
        (0..64_000)
            .flat_map(|i| {
                if (i * 37 % 79) < 15 {
                    [i as u8, (i / 17) as u8, (i / 31) as u8]
                } else {
                    [242, 249, 245]
                }
            })
            .collect(),
    );
    let stop = AtomicBool::new(false);
    let (bytes, count) = codecs::webp_palette(&pixels, 30_000, 36_000, &stop)
        .unwrap()
        .unwrap();
    assert!(!bytes.is_empty() && bytes.len() < 30_000 && count <= 16);
    let (decoded, fmt) = Pixels::decode(&bytes).unwrap();
    assert_eq!(fmt, Format::WebP);
    assert_eq!(decoded.dims(), pixels.dims());
    assert_ne!(decoded, pixels);
    assert!(codecs::webp_palette(&pixels, 30_000, 36_000, &AtomicBool::new(true)).is_err());
}

#[test]
fn colored_edge_metric_sees_both_axes_and_ignores_row_wrap() {
    let plain = Pixels::packed(160, 160, false, [255, 0, 0].repeat(160 * 160));
    for across in [false, true] {
        let mut pixels = plain.data.clone();
        for (i, pixel) in pixels.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            if if across { i / 160 == 71 } else { i % 160 == 71 } {
                pixel.copy_from_slice(&[0, 0, 255]);
            }
        }
        let line = Pixels::packed(160, 160, false, pixels);
        assert_eq!(score::stroke_error(&line, &line), 0.);
        assert_eq!(score::stroke_error(&line, &plain), 1.);
    }
    let ramp = Pixels::packed(
        160,
        160,
        false,
        (0..160 * 160).flat_map(|i| [(i % 160) as u8; 3]).collect(),
    );
    assert_eq!(score::stroke_error(&ramp, &plain), 0.);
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
    Arc::make_mut(&mut bad.bytes).truncate(30);
    bad.size = bad.bytes.len();
    let unrelated = dir.join(".imagein-999-1.tmp");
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
        detail: None,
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
        detail: None,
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
#[test]
fn explicit_preview_is_bounded_and_never_authorizes_a_save() {
    let dir = test_dir("previews");
    let photo = source(&dir);
    let stop = AtomicBool::new(false);
    let src = Source::inspect(&photo.path, &stop).unwrap();
    let thumbnail = src.thumbnail(208, &stop).unwrap();
    assert_eq!(thumbnail.pixels.edge(), 208);
    assert!(src.thumbnail(0, &stop).is_err());
    assert!(src.thumbnail(1025, &stop).is_err());
    let pair = src
        .prepare(
            Request {
                ceiling: 137000,
                ..Default::default()
            }
            .into(),
            &stop,
        )
        .unwrap();
    assert_eq!(pair.photo.pixels.dims(), photo.pixels.dims());
    assert!(pair.photo.pixels.retained_pixel_bytes() <= 384 * 384 * 4);
    assert!(pair.proof.pixels.retained_pixel_bytes() <= 384 * 384 * 4);
    let roi = Some((250., 182., 80., 32.));
    let expected = photo.pixels.resized(80, 32, roi).unwrap();
    assert_eq!(pair.photo.pixels.resized(80, 32, roi).unwrap(), expected);
    let (output, _) = Pixels::decode(pair.proof.bytes().unwrap()).unwrap();
    let expected = output.resized(80, 32, roi).unwrap();
    assert_eq!(pair.proof.pixels.resized(80, 32, roi).unwrap(), expected);
    fs::write(&src.path, b"changed").unwrap();
    assert!(pair.photo.pixels.resized(80, 32, roi).is_err());
    assert!(pair.proof.save(&pair.photo, None).is_err());
    assert!(src.prepare(Request::default().into(), &stop).is_err());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
}

#[test]
fn reject_truncated_images_and_changed_source_even_on_reuse() {
    let dir = test_dir("truncation");
    let p = source(&dir);
    let stop = AtomicBool::new(false);
    let src = p.identity();
    for fmt in [Format::Jpg, Format::WebP, Format::Png] {
        let proof = fit(
            &p,
            Request {
                format: Some(fmt),
                fresh: true,
                ..Default::default()
            },
        );
        let b = proof.bytes().unwrap();
        for len in [0, 1, 7, 15, 32, b.len() / 2, b.len() - 2] {
            assert!(Header::inspect(&b[..len]).is_err(), "{fmt:?} {len}");
        }
    }
    let recipe = Request {
        ceiling: 1_000_000,
        ..Default::default()
    };
    let original = src.prepare(recipe.into(), &stop).unwrap();
    assert!(original.proof.original);
    assert!(Arc::ptr_eq(&original.photo.pixels, &original.proof.pixels));
    let mut bytes = fs::read(&p.path).unwrap();
    bytes[48] ^= 255;
    fs::write(&p.path, bytes).unwrap();
    assert!(
        original
            .proof
            .save_as(&original.photo, SaveIntent::Beside, &stop)
            .is_err()
    );
    assert!(src.prepare(recipe.into(), &stop).is_err());
}

#[test]
fn compact_repack_preserves_quantized_coefficients_and_orientation() {
    let dir = test_dir("huffman");
    let stop = AtomicBool::new(false);
    let raw = image::RgbImage::from_fn(513, 277, |x, y| {
        image::Rgb([
            (x % 256) as u8,
            (y % 256) as u8,
            ((x / 4 + y / 7) % 256) as u8,
        ])
    });
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 92)
        .encode_image(&raw)
        .unwrap();
    let metadata = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x08\0\0\0\0\0\0\0";
    let mut input = vec![255, 216, 255, 225];
    input.extend(((metadata.len() + 2) as u16).to_be_bytes());
    input.extend(metadata);
    input.extend_from_slice(&jpg[2..]);
    let path = dir.join("lossless.jpg");
    fs::write(&path, &input).unwrap();
    let p = Photo::open(&path).unwrap();
    let request = Request {
        format: Some(Format::Jpg),
        ceiling: input.len(),
        ..Default::default()
    };
    let q = p
        .fit_with(
            Recipe {
                request,
                lossless: true,
                ..Default::default()
            },
            &stop,
        )
        .unwrap();
    assert_eq!(q.encoding, Encoding::Repacked);
    assert!(q.size < input.len());
    assert_eq!(p.pixels.dims(), (277, 513));
    assert_eq!(q.pixels, p.pixels);
    let path = q.save(&p, None).unwrap();
    assert_eq!(Photo::open(&path).unwrap().pixels, p.pixels);
    let strict = Request {
        ceiling: q.size,
        ..request
    };
    assert!(
        p.fit_with(
            Recipe {
                request: strict,
                lossless: true,
                ..Default::default()
            },
            &stop
        )
        .is_err()
    );
    assert!(jpeg::repack(&input, 8, input.len(), &AtomicBool::new(true)).is_none());
    assert!(jpeg::repack(&input[..input.len() - 3], 8, input.len() - 4, &stop).is_none());
}

#[test]
fn optional_scaled_decoders_keep_orientation_and_alpha() {
    let dir = test_dir("quick");
    let stop = AtomicBool::new(false);
    let raw = image::RgbImage::from_fn(1101, 523, |x, _| {
        if x < 530 {
            image::Rgb([244, 33, 4])
        } else {
            image::Rgb([1, 30, 221])
        }
    });
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 90)
        .encode_image(&raw)
        .unwrap();
    let metadata = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x08\0\0\0\0\0\0\0";
    let mut input = vec![255, 216, 255, 225];
    input.extend(((metadata.len() + 2) as u16).to_be_bytes());
    input.extend(metadata);
    input.extend_from_slice(&jpg[2..]);
    let path = dir.join("rotated.jpg");
    fs::write(&path, &input).unwrap();
    let src = Source::inspect(&path, &stop).unwrap();
    let thumb = src.thumbnail(160, &stop).unwrap();
    assert_eq!(thumb.pixels.dims(), (76, 160));
    assert!(thumb.pixels.data[2] > 180 && thumb.pixels.data[thumb.pixels.data.len() - 3] > 200);
    let p = alpha(&dir);
    let a = fit(
        &p,
        Request {
            format: Some(Format::WebP),
            ..Default::default()
        },
    );
    let src = Source::inspect(&a.save(&p, None).unwrap(), &stop).unwrap();
    let small = src.thumbnail(120, &stop).unwrap();
    assert_eq!(small.method, ThumbnailPath::ScaledWebP);
    assert!(small.pixels.alpha && small.pixels.data.iter().skip(3).step_by(4).any(|a| *a == 0));
    assert!(src.preview(&AtomicBool::new(true)).is_err())
}

#[test]
fn late_edits_only_start_one_job_and_cancel_during_save_is_consistent() {
    let dir = test_dir("session");
    let p = source(&dir);
    let (tx, rx) = mpsc::channel();
    let mut s = Session::new(move || {
        let _ = tx.send(());
    });
    s.open(Ok(p.path.clone()));
    wait(&mut s, &rx);
    let last = Arc::downgrade(s.proof.as_ref().unwrap());
    for k in 0..100 {
        s.edit(Ok(Request {
            ceiling: 100_000 + k,
            ..Default::default()
        }));
        assert_eq!(s.stage, Stage::Editing);
        assert!(s.proof.is_none());
    }
    assert!(last.upgrade().is_none());
    assert!(rx.try_recv().is_err());
    s.save(None);
    s.edit_recipe(Ok(Recipe {
        request: Request::default(),
        geometry: Geometry {
            crop: Some(Region {
                x: 3,
                y: 2,
                width: 222,
                height: 111,
            }),
            exact: None,
        },
        lossless: false,
    }));
    assert!(!s.queued());
    s.begin();
    wait(&mut s, &rx);
    assert_eq!(s.proof.as_ref().unwrap().pixels.dims(), (222, 111));
    s.save(None);
    s.cancel();
    wait(&mut s, &rx);
    if let Some(path) = &s.saved {
        assert_eq!(Photo::open(path).unwrap().pixels.dims(), (222, 111));
    } else {
        assert_eq!(s.stage, Stage::Ready);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
    assert!(p.unchanged());
    s.cancel();
    assert_eq!(s.stage, Stage::Empty);
    assert!(s.photo.is_none() && s.proof.is_none() && s.source.is_none());
}
#[test]
fn destination_change_revokes_queued_save_and_limit_edits_keep_crop() {
    let dir = test_dir("crop-and-intent");
    let p = source(&dir);
    let (tx, rx) = mpsc::channel();
    let mut s = Session::new(move || {
        let _ = tx.send(());
    });
    s.open(Ok(p.path.clone()));
    s.save(None);
    assert!(s.queued());
    s.save(Some(dir.join("another.png")));
    assert!(!s.queued());
    wait(&mut s, &rx);
    assert_eq!(s.stage, Stage::Ready);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    let geometry = Geometry {
        crop: Some(Region {
            x: 7,
            y: 9,
            width: 300,
            height: 150,
        }),
        exact: Some(Exact {
            width: 200,
            height: 100,
            padding: None,
        }),
    };
    s.edit_recipe(Ok(Recipe {
        geometry,
        ..Recipe::default()
    }));
    s.edit(Err("Typing".into()));
    s.edit(Ok(Request {
        ceiling: 137_000,
        format: Some(Format::Png),
        ..Request::default()
    }));
    s.begin();
    wait(&mut s, &rx);
    let proof = s.proof.as_ref().unwrap();
    assert_eq!(proof.recipe.geometry, geometry);
    assert_eq!(proof.pixels.dims(), (200, 100));
    s.edit_recipe(Ok(Recipe {
        lossless: true,
        ..Recipe::default()
    }));
    s.edit(Err("Typing".into()));
    s.edit(Ok(Request::default()));
    assert!(s.recipe.as_ref().unwrap().lossless);
    s.edit_recipe(Err("Bad rectangle".into()));
    s.edit(Ok(Request::default()));
    assert!(s.recipe.is_err());
    assert!(p.unchanged());
}

#[test]
fn stale_source_rejects_save_and_discards_the_ready_proof() {
    let dir = test_dir("stale-save");
    let p = source(&dir);
    let (tx, rx) = mpsc::channel();
    let mut s = Session::new(move || {
        let _ = tx.send(());
    });
    s.open(Ok(p.path.clone()));
    wait(&mut s, &rx);
    assert_eq!(s.stage, Stage::Ready);
    fs::write(&p.path, b"changed outside IMAGEIN").unwrap();
    s.save(None);
    wait(&mut s, &rx);
    assert!(s.proof.is_none() && s.photo.is_none() && s.source.is_none());
    assert_eq!(s.stage, Stage::Error);
    assert!(s.saved.is_none() && s.error.is_some());
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}

#[test]
fn cancelled_save_cannot_reactivate_a_stale_preview() {
    let dir = test_dir("stale-cancel");
    let p = source(&dir);
    let (tx, rx) = mpsc::channel();
    let mut session = Session::new(move || {
        let _ = tx.send(());
    });
    session.open(Ok(p.path.clone()));
    wait(&mut session, &rx);
    assert_eq!(session.stage, Stage::Ready);
    // Keep the old length so the check must inspect the actual bytes.
    let mut edited = fs::read(&p.path).unwrap();
    edited[0] ^= 1;
    fs::write(&p.path, &edited).unwrap();
    session.save(None);
    session.cancel();
    wait(&mut session, &rx);
    assert_eq!(session.stage, Stage::Error);
    assert!(session.photo.is_none() && session.proof.is_none() && session.saved.is_none());
    assert_eq!(fs::read(&p.path).unwrap(), edited);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}
#[test]
fn public_report_changes_cannot_reauthorize_a_different_result() {
    let dir = test_dir("relabel");
    let p = source(&dir);
    let mut result = fit(&p, Request::default());
    assert!(!result.original);
    result.original = true;
    assert!(
        result
            .save_as(&p, SaveIntent::Beside, &AtomicBool::new(false))
            .is_err()
    );
    result.original = false;
    result.recipe.request.ceiling += 1000;
    result.request = result.recipe.request;
    assert!(result.save(&p, None).is_err());
    assert!(p.unchanged());
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}
#[test]
fn successful_replacement_keeps_its_recovery_path_until_reopen() {
    let dir = test_dir("after-replacement");
    let p = source(&dir);
    let (tx, rx) = mpsc::channel();
    let mut s = Session::new(move || {
        let _ = tx.send(());
    });
    s.open(Ok(p.path.clone()));
    s.edit(Ok(Request {
        format: Some(Format::Png),
        ceiling: 500_000,
        fresh: true,
        ..Request::default()
    }));
    wait(&mut s, &rx);
    let token = s
        .proof
        .as_ref()
        .unwrap()
        .confirm_replacement(s.photo.as_ref().unwrap())
        .unwrap();
    s.save_intent(SaveIntent::Replace(token));
    wait(&mut s, &rx);
    assert_eq!(s.stage, Stage::Saved);
    let recovery = s.recovery.clone().unwrap();
    s.edit(Ok(Request::default()));
    assert_eq!(s.recovery.as_ref(), Some(&recovery));
    assert_eq!(s.saved.as_deref(), Some(p.path.as_path()));
    assert_eq!(Photo::open(&recovery).unwrap().hash, p.hash);
    s.open(Ok(p.path.clone()));
    assert!(s.recovery.is_none());
    wait(&mut s, &rx);
    assert_eq!(s.stage, Stage::Ready);
}

fn no_target() -> Request {
    Request {
        uncapped: true,
        ceiling: 0,
        ..Default::default()
    }
}

#[test]
fn uncapped_noop_and_large_geometry_keep_source_format_and_verify() {
    let dir = test_dir("no-budget");
    let path = dir.join("source.png");
    let mut seed = 7u32;
    image::RgbImage::from_fn(700, 500, |_, _| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        image::Rgb([seed as u8, (seed >> 8) as u8, (seed >> 16) as u8])
    })
    .save(&path)
    .unwrap();
    let p = Photo::open(&path).unwrap();
    assert!(fit(&p, no_target()).original);
    let running = AtomicBool::new(false);
    let recipe = Request {
        max_width: Some(560),
        max_height: Some(420),
        ..no_target()
    };
    let prepared = p.identity().prepare(recipe.into(), &running).unwrap();
    let copy = prepared.proof;
    assert_eq!(copy.format, Format::Png);
    assert_eq!(copy.pixels.dims(), (560, 400));
    assert!(copy.size > 200_000);
    assert_eq!(copy.request.byte_target(), None);
    let saved = copy.save(&p, None).unwrap();
    assert_eq!(saved, dir.join("source-edited.png"));
    copy.verify_saved(&saved, &running).unwrap();
    assert_eq!(
        Photo::open(&saved).unwrap().pixels.digest(),
        copy.decoded_digest()
    );
    assert_eq!(
        copy.save(&p, None).unwrap(),
        dir.join("source-edited (2).png")
    );
    assert!(p.unchanged());
    assert!(p.fit(recipe, &AtomicBool::new(true)).is_err());
}

#[test]
fn uncapped_conversion_respects_quality_transparency_and_explicit_geometry() {
    let dir = test_dir("no-budget-alpha");
    let p = alpha(&dir);
    let running = AtomicBool::new(false);
    let jpg = Request {
        format: Some(Format::Jpg),
        ..no_target()
    };
    assert!(p.fit(jpg, &running).is_err());
    let flat = fit(&p, Request { white: true, ..jpg });
    assert!(flat.changes.flattened && !flat.pixels.alpha);
    assert_eq!(flat.encoding, Encoding::Quality(95));
    let jpeg = Photo::open(&flat.save(&p, None).unwrap()).unwrap();
    let webp = fit(
        &p,
        Request {
            quality: Some(83),
            ..no_target()
        },
    );
    assert_eq!(
        (webp.format, webp.encoding),
        (Format::WebP, Encoding::Quality(83))
    );
    assert_eq!(webp.pixels.alpha_digest(), p.pixels.alpha_digest());
    let padded = Recipe {
        request: no_target(),
        geometry: Geometry {
            crop: Some(Region {
                x: 10,
                y: 5,
                width: 151,
                height: 71,
            }),
            exact: Some(Exact {
                width: 160,
                height: 80,
                padding: Some(Padding::Transparent),
            }),
        },
        lossless: false,
    };
    let output = jpeg.fit_with(padded, &running).unwrap();
    assert_eq!(output.format, Format::Png);
    assert_eq!(output.pixels.dims(), (160, 80));
    assert!(output.pixels.alpha && output.changes.padded && output.changes.selected_crop);
    let small = fit(
        &jpeg,
        Request {
            max_width: Some(120),
            quality: Some(87),
            ..no_target()
        },
    );
    assert_eq!(
        (small.format, small.encoding),
        (Format::Jpg, Encoding::Quality(87))
    );
    assert_eq!(small.pixels.dims(), (120, 36));
    assert!(p.unchanged() && jpeg.unchanged());
}

#[test]
fn target_mode_is_bound_to_proof_and_replacement() {
    let dir = test_dir("mode-switch");
    let p = source(&dir);
    let running = AtomicBool::new(false);
    let mut proof = fit(
        &p,
        Request {
            fresh: true,
            ..no_target()
        },
    );
    let consent = proof.confirm_replacement(&p).unwrap();
    let saved = proof.save(&p, None).unwrap();
    let capped = fit(
        &p,
        Request {
            fresh: true,
            ceiling: 2_000_000,
            ..Default::default()
        },
    );
    assert!(
        capped
            .save_as(&p, SaveIntent::Replace(consent), &running)
            .is_err()
    );
    proof.request.uncapped = false;
    proof.request.ceiling = 2_000_000;
    proof.recipe.request = proof.request;
    assert!(proof.verify_saved(&saved, &running).is_err());
    assert!(proof.save(&p, None).is_err());
    assert!(p.unchanged());
    assert!(no_target().accepts(limits::ENCODED_MAX));
    assert!(!no_target().accepts(limits::ENCODED_MAX + 1));
    assert!(!Request::default().accepts(200_000));
    assert!(Request::default().accepts(199_999));
}

#[test]
fn changing_byte_target_drops_previous_result_and_queued_save() {
    let dir = test_dir("mode-draft");
    let p = source(&dir);
    let (tx, rx) = mpsc::channel();
    let mut s = Session::new(move || tx.send(()).unwrap());
    s.open(Ok(p.path.clone()));
    s.save(None);
    s.edit(Ok(no_target()));
    assert!(!s.queued());
    wait(&mut s, &rx);
    assert!(s.proof.as_ref().unwrap().original);
    s.edit(Ok(Request::default()));
    assert!(s.proof.is_none());
    s.begin();
    wait(&mut s, &rx);
    assert!(!s.proof.as_ref().unwrap().original);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
}
