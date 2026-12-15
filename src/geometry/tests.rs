//! End-to-end geometry regressions. Synthetic fixtures live in a unique target
//! subdirectory. Every expected image is defined in upright source coordinates.
use crate::{
    Encoding, Exact, Format, Geometry, Padding, Photo, Proof, Recipe, Region, Request, Source,
};
use image::{ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

static RUNNING: AtomicBool = AtomicBool::new(false);

fn fixture(extension: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let base = std::path::absolute("target/fixtures").unwrap();
    fs::create_dir_all(&base).unwrap();
    loop {
        let dir = base.join(format!(
            "geometry-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&dir) {
            Ok(()) => return dir.join(format!("draft.{extension}")),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => panic!("{error}"),
        }
    }
}

fn photo(im: &RgbImage) -> Photo {
    let path = fixture("png");
    im.save(&path).unwrap();
    Photo::open(&path).unwrap()
}
fn region(x: u32, y: u32, width: u32, height: u32) -> Region {
    Region {
        x,
        y,
        width,
        height,
    }
}
fn exact(w: u32, h: u32, padding: Option<Padding>) -> Recipe {
    Recipe {
        request: Request {
            format: Some(Format::Png),
            ..Default::default()
        },
        geometry: Geometry {
            crop: None,
            exact: Some(Exact {
                width: w,
                height: h,
                padding,
            }),
        },
        lossless: false,
    }
}
fn proof(src: &Photo, recipe: Recipe) -> Proof {
    let out = src.fit_with(recipe, &RUNNING).unwrap();
    assert!(!out.original);
    assert!(out.size < recipe.request.ceiling);
    assert_eq!(out.size, out.bytes().unwrap().len());
    assert_eq!(out.decoded_digest(), out.pixels.digest());
    assert_eq!(recipe.request.format, Some(out.format));
    assert!(src.unchanged());
    out
}

#[test]
fn no_color_from_outside_a_crop_may_bleed_into_resized_pixels() {
    let fg = Rgb([8, 99, 15]);
    let image = RgbImage::from_fn(103, 87, |x, y| {
        if (13..85).contains(&x) && (11..71).contains(&y) {
            fg
        } else {
            Rgb([244, 9, 207])
        }
    });
    let src = photo(&image);
    let mut r = exact(24, 20, None);
    r.geometry.crop = Some(region(13, 11, 72, 60));
    let out = proof(&src, r);
    assert_eq!(out.pixels.dims(), (24, 20));
    for (i, pixel) in out.pixels.data.as_chunks::<3>().0.iter().enumerate() {
        assert_eq!(*pixel, fg.0, "edge contamination at pixel {i}");
    }
}

fn marked(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| Rgb([x as u8, y as u8, (x * 7 + y * 11) as u8]))
}

#[test]
fn odd_offsets_select_the_same_pixels_in_png_and_webp() {
    // Flat artwork with sparse coordinate marks exercises the full-color
    // PNG and lossless WebP paths through an edited (cropped) request.
    let image = RgbImage::from_fn(79, 47, |x, y| {
        if (x + y) % 13 == 0 {
            Rgb([x as u8, y as u8, 241])
        } else {
            Rgb([23, 61, 71])
        }
    });
    let src = photo(&image);
    let mut r = exact(45, 29, None);
    r.geometry.crop = Some(region(9, 7, 45, 29));
    let expected = image::imageops::crop_imm(&image, 9, 7, 45, 29).to_image();
    for f in [Format::Png, Format::WebP] {
        r.request.format = Some(f);
        let out = proof(&src, r);
        assert!(out.changes.selected_crop && !out.changes.padded);
        assert_ne!(out.encoding, Encoding::Lossless);
        assert!(
            out.pixels.data == *expected.as_raw(),
            "{f:?} selected different pixels"
        );
        let saved = out.save(&src, None).unwrap();
        assert_eq!(fs::read(&saved).unwrap(), out.bytes().unwrap());
        assert_eq!(image::open(saved).unwrap().to_rgb8(), expected);
    }
}

#[test]
fn odd_padding_does_not_scale_smaller_content_or_replace_its_alpha() {
    let source = RgbaImage::from_fn(15, 9, |x, y| {
        Rgba([x as u8, y as u8, 54, (x * 13 + y * 5) as u8])
    });
    let path = fixture("png");
    source.save(&path).unwrap();
    let src = Photo::open(&path).unwrap();
    for (filler, background) in [
        (Padding::Transparent, [0, 0, 0, 0]),
        (Padding::Solid([21, 45, 82]), [21, 45, 82, 255]),
    ] {
        let out = proof(&src, exact(20, 16, Some(filler)));
        assert!(out.changes.padded && out.pixels.alpha && !out.changes.flattened);
        let decoded = image::load_from_memory(out.bytes().unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (20, 16));
        for (x, y, p) in decoded.enumerate_pixels() {
            let expected = if (2..17).contains(&x) && (3..12).contains(&y) {
                source[(x - 2, y - 3)].0
            } else {
                background
            };
            assert_eq!(p.0, expected, "pixel ({x},{y})");
        }
    }
}

#[test]
fn padding_created_by_geometry_requires_explicit_jpeg_consent() {
    let src = photo(&RgbImage::from_pixel(32, 16, Rgb([15, 17, 13])));
    let mut r = exact(32, 65, Some(Padding::Transparent));
    let padded = proof(&src, r);
    assert!(padded.pixels.alpha && padded.changes.padded);
    assert_eq!(&padded.pixels.data[..4], &[0; 4]);
    r.request.format = Some(Format::Jpg);
    r.request.quality = Some(90);
    assert!(src.fit_with(r, &RUNNING).is_err());
    r.request.white = true;
    let flat = proof(&src, r);
    assert_eq!(flat.pixels.dims(), (32, 65));
    assert!(flat.changes.flattened && !flat.pixels.alpha);
    assert!(flat.pixels.data[..3].iter().all(|c| *c >= 248));
    assert_eq!(flat.encoding, Encoding::Quality(90));
}

#[test]
fn alpha_outside_a_resized_crop_cannot_trigger_flattening() {
    let im = RgbaImage::from_fn(103, 87, |x, y| {
        if (13..85).contains(&x) && (11..71).contains(&y) {
            Rgba([3, 125, 19, 255])
        } else {
            Rgba([89, 12, 252, 0])
        }
    });
    let path = fixture("png");
    im.save(&path).unwrap();
    let src = Photo::open(&path).unwrap();
    let mut r = exact(24, 20, None);
    r.geometry.crop = Some(region(13, 11, 72, 60));
    r.request.format = Some(Format::Jpg);
    let out = proof(&src, r);
    assert!(!out.pixels.alpha && !out.changes.flattened);
    r.geometry.crop = Some(region(11, 11, 72, 60));
    assert!(src.fit_with(r, &RUNNING).is_err());
}

#[test]
fn consent_uses_selected_alpha_before_rounding_and_resampling() {
    let path = fixture("png");
    let im = image::ImageBuffer::from_fn(128, 64, |x, y| {
        // The single nonopaque pixel rounds to 255 with a naive 16-bit
        // conversion. Even 254/255 rounds to white in this 64:1 reduction.
        Rgba([
            41000u16,
            20000,
            18000,
            if (x, y) == (32, 32) { 65534 } else { 65535 },
        ])
    });
    im.save(&path).unwrap();
    let src = Photo::open(&path).unwrap();
    assert!(src.header.high_depth && src.pixels.alpha);
    let mut r = exact(1, 1, None);
    r.request.format = Some(Format::Jpg);
    r.geometry.crop = Some(region(0, 0, 64, 64));
    assert!(src.fit_with(r, &RUNNING).err().unwrap().contains("white"));
    r.request.white = true;
    let allowed = proof(&src, r);
    assert!(allowed.changes.flattened && allowed.changes.reduced_depth);
    r.request.white = false;
    r.geometry.crop = Some(region(64, 0, 64, 64));
    assert!(!proof(&src, r).changes.flattened);
    assert!(src.unchanged());
}

#[test]
fn cropped_fit_obeys_both_bounds_without_stretching() {
    let src = photo(&marked(117, 87));
    for (limit, expected) in [
        ((61, 49), (61, 37)),
        ((70, 23), (38, 23)),
        ((201, 201), (100, 60)),
        ((1, 100), (1, 1)),
    ] {
        let r = Recipe {
            request: Request {
                format: Some(Format::Png),
                max_width: Some(limit.0),
                max_height: Some(limit.1),
                ..Default::default()
            },
            geometry: Geometry {
                crop: Some(region(17, 27, 100, 60)),
                exact: None,
            },
            lossless: false,
        };
        let out = proof(&src, r);
        assert_eq!(out.pixels.dims(), expected);
        assert!(out.changes.selected_crop && !out.changes.padded);
    }
}

#[test]
fn invalid_or_conflicting_dimensions_never_fall_back_to_an_original() {
    let src = photo(&marked(93, 57));
    for crop in [
        region(1, 2, 0, 5),
        region(1, 1, 1, 0),
        region(93, 0, 1, 1),
        region(20, 15, 74, 42),
        region(0, 1, 93, 57),
        region(u32::MAX, 0, 3, 3),
        region(2, 4, 7, u32::MAX),
    ] {
        let r = Recipe {
            geometry: Geometry {
                crop: Some(crop),
                exact: None,
            },
            ..Default::default()
        };
        assert!(src.fit_with(r, &RUNNING).is_err(), "{crop:?}");
    }
    for (w, h) in [
        (0, 5),
        (1, 0),
        (8193, 1),
        (1, 8193),
        (8000, 4001),
        (u32::MAX, u32::MAX),
    ] {
        assert!(
            src.fit_with(exact(w, h, Some(Padding::Transparent)), &RUNNING)
                .is_err()
        );
    }
    // Neither a square cutout nor an enlargement can be inferred without consent.
    for (w, h) in [(50, 50), (186, 114)] {
        assert!(src.fit_with(exact(w, h, None), &RUNNING).is_err());
    }
    let mut r = exact(62, 38, None);
    r.request.max_width = Some(61);
    assert!(src.fit_with(r, &RUNNING).is_err());
    r.request.max_width = None;
    r.request.keep = true;
    assert!(src.fit_with(r, &RUNNING).is_err());
    r.geometry = Geometry {
        crop: Some(region(0, 0, 31, 19)),
        exact: None,
    };
    assert!(src.fit_with(r, &RUNNING).is_err());
    r.request.keep = false;
    r.lossless = true;
    assert!(src.fit_with(r, &RUNNING).is_err());
    assert!(src.unchanged());
    assert_eq!(fs::read_dir(src.path.parent().unwrap()).unwrap().count(), 1);
}

fn encode_image(format: Format, im: &RgbImage, exif: Option<u8>, profile: bool) -> Photo {
    fn write(mut encoder: impl ImageEncoder, im: &RgbImage, exif: Option<u8>, profile: bool) {
        if let Some(tag) = exif {
            // Little-endian TIFF with one orientation field.
            let mut data =
                b"II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x01\0\0\0\0\0\0\0".to_vec();
            data[18] = tag;
            encoder.set_exif_metadata(data).unwrap();
        }
        if profile {
            // Minimal ICC header for testing profile retention, not colorimetry.
            let mut data = vec![0; 132];
            data[..4].copy_from_slice(&132u32.to_be_bytes());
            data[12..24].copy_from_slice(b"mntrRGB XYZ ");
            data[36..40].copy_from_slice(b"acsp");
            encoder.set_icc_profile(data).unwrap();
        }
        encoder
            .write_image(
                im.as_raw(),
                im.width(),
                im.height(),
                image::ExtendedColorType::Rgb8,
            )
            .unwrap();
    }
    let path = fixture(format.ext());
    let file = fs::File::create_new(&path).unwrap();
    match format {
        Format::Jpg => write(
            image::codecs::jpeg::JpegEncoder::new_with_quality(file, 93),
            im,
            exif,
            profile,
        ),
        Format::Png => write(image::codecs::png::PngEncoder::new(file), im, exif, profile),
        Format::WebP => write(
            image::codecs::webp::WebPEncoder::new_lossless(file),
            im,
            exif,
            profile,
        ),
    }
    Photo::open(&path).unwrap()
}

#[test]
fn selection_coordinates_follow_all_eight_exif_orientations() {
    let colors = [[231, 7, 10], [5, 229, 11], [9, 12, 230], [229, 227, 14]];
    let im = RgbImage::from_fn(83, 45, |x, y| {
        Rgb(colors[usize::from(x >= 42) + 2 * usize::from(y >= 23)])
    });
    let expected_corner = [0, 1, 3, 2, 0, 2, 3, 1];
    for f in [Format::Jpg, Format::Png, Format::WebP] {
        for tag in 1..=8 {
            let src = encode_image(f, &im, Some(tag), false);
            assert_eq!(src.header.orientation, tag);
            assert_eq!(
                src.pixels.dims(),
                if tag >= 5 { (45, 83) } else { (83, 45) }
            );
            let mut r = exact(7, 5, None);
            r.geometry.crop = Some(region(3, 3, 14, 10));
            let out = proof(&src, r);
            let expected = colors[expected_corner[tag as usize - 1]];
            for pixel in out.pixels.data.as_chunks::<3>().0 {
                for (value, target) in pixel.iter().zip(expected) {
                    assert!(
                        value.abs_diff(target) <= 5,
                        "{f:?} orientation {tag} gave {pixel:?}, expected {expected:?}"
                    );
                }
            }
            let copy = Photo::open(&out.save(&src, None).unwrap()).unwrap();
            assert_eq!(copy.header.orientation, 1);
            assert_eq!(copy.pixels.dims(), (7, 5));
            assert_eq!(copy.pixels.digest(), out.decoded_digest());
        }
    }
}

#[test]
fn sixteen_bit_reuse_preserves_depth_and_conversion_reports_it() {
    let path = fixture("png");
    let high = image::ImageBuffer::from_fn(47, 31, |x, y| {
        image::Rgb([(x * 1177) as u16, (y * 1877) as u16, 143u16])
    });
    high.save(&path).unwrap();
    let src = Photo::open(&path).unwrap();
    assert!(src.header.high_depth);
    let mut r = Recipe {
        lossless: true,
        ..Default::default()
    };
    let keep = src.fit_with(r, &RUNNING).unwrap();
    assert!(keep.original && !keep.changes.reduced_depth && keep.bytes().is_none());
    r.request.fresh = true;
    r.request.format = Some(Format::Png);
    assert!(src.fit_with(r, &RUNNING).is_err());
    r.lossless = false;
    let out = proof(&src, r);
    assert!(out.changes.reduced_depth);
    assert_ne!(out.encoding, Encoding::Lossless);
    assert!(
        !Photo::open(&out.save(&src, None).unwrap())
            .unwrap()
            .header
            .high_depth
    );
}

#[test]
fn tagged_colors_cannot_be_silently_declared_lossless() {
    let image = marked(67, 49);
    for f in [Format::Png, Format::Jpg, Format::WebP] {
        let src = encode_image(f, &image, None, true);
        assert!(src.header.profile, "profile missing from {f:?}");
        let mut r = Recipe {
            lossless: true,
            ..Default::default()
        };
        let keep = src.fit_with(r, &RUNNING).unwrap();
        assert!(keep.original && !keep.changes.profile_removed);
        r.request.format = Some(if f == Format::Png {
            Format::WebP
        } else {
            Format::Png
        });
        assert!(src.fit_with(r, &RUNNING).is_err());
        r.lossless = false;
        let changed = proof(&src, r);
        assert!(changed.changes.profile_removed);
        assert_ne!(changed.encoding, Encoding::Lossless);
        assert!(
            !Photo::open(&changed.save(&src, None).unwrap())
                .unwrap()
                .header
                .profile
        );
    }
}

#[test]
fn partial_alpha_stays_partial_after_sixteen_bit_conversion() {
    for gray in [false, true] {
        let path = fixture("png");
        let levels = [0u16, 1, 77, 32768, 65470, 65534, 65535];
        if gray {
            image::ImageBuffer::from_fn(7, 2, |x, _| image::LumaA([42000u16, levels[x as usize]]))
                .save(&path)
                .unwrap();
        } else {
            image::ImageBuffer::from_fn(7, 2, |x, _| {
                image::Rgba([120u16, 271, 35000, levels[x as usize]])
            })
            .save(&path)
            .unwrap();
        }
        let src = Photo::open(&path).unwrap();
        let reused = src.fit(Request::default(), &RUNNING).unwrap();
        assert!(reused.original && !reused.changes.reduced_depth);
        for fmt in [Format::Png, Format::WebP] {
            let proof = src
                .fit(
                    Request {
                        format: Some(fmt),
                        fresh: true,
                        ..Request::default()
                    },
                    &RUNNING,
                )
                .unwrap();
            assert!(proof.changes.reduced_depth && !proof.changes.flattened && proof.pixels.alpha);
            let saved = Photo::open(&proof.save(&src, None).unwrap()).unwrap();
            assert_eq!(
                saved
                    .pixels
                    .data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .take(7)
                    .map(|p| p[3])
                    .collect::<Vec<_>>(),
                [0, 1, 1, 128, 254, 254, 255]
            );
        }
        assert!(src.unchanged());
    }
    let path = fixture("png");
    image::ImageBuffer::from_pixel(17, 11, image::Rgba([22u16, 33, 44, 65534]))
        .save(&path)
        .unwrap();
    let src = Photo::open(&path).unwrap();
    assert!(src.pixels.alpha);
    assert!(
        src.fit(
            Request {
                format: Some(Format::Jpg),
                ..Request::default()
            },
            &RUNNING
        )
        .is_err()
    );
}

#[test]
fn a_fixed_quality_and_exact_pixels_do_not_override_an_exclusive_limit() {
    let mut state = 13u32;
    let im = RgbImage::from_fn(234, 170, |_, _| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let [a, b, c, _] = state.to_be_bytes();
        Rgb([a, b, c])
    });
    let src = photo(&im);
    for f in [Format::WebP, Format::Jpg] {
        let mut r = exact(117, 85, None);
        r.request.format = Some(f);
        r.request.quality = Some(90);
        let initial = proof(&src, r);
        assert!(initial.size >= 1000);
        assert_eq!(initial.pixels.dims(), (117, 85));
        assert_eq!(initial.encoding, Encoding::Quality(90));
        r.request.ceiling = initial.size;
        assert!(src.fit_with(r, &RUNNING).is_err());
        r.request.ceiling += 1;
        let same = proof(&src, r);
        assert_eq!(same.bytes(), initial.bytes());
    }
}

#[test]
fn lossless_conversion_preserves_every_pixel_even_after_compaction() {
    let im = marked(487, 193);
    let src = photo(&im);
    let identity = Source::inspect(&src.path, &RUNNING).unwrap();
    let mut recipe = Recipe {
        lossless: true,
        ..Default::default()
    };
    recipe.request.format = Some(Format::WebP);
    let pair = identity.prepare(recipe, &RUNNING).unwrap();
    let out = &pair.proof;
    assert_eq!(out.encoding, Encoding::Lossless);
    assert_eq!(out.decoded_digest(), src.pixels.digest());
    assert_eq!(out.pixels.dims(), im.dimensions());
    assert!(out.pixels.thumbnail().width < im.width());
    let detail = out
        .pixels
        .resized(9, 7, Some((471., 179., 9., 7.)))
        .unwrap();
    assert_eq!(
        detail.data,
        image::imageops::crop_imm(&im, 471, 179, 9, 7)
            .to_image()
            .into_raw()
    );
    let saved = out.save(&pair.photo, None).unwrap();
    assert_eq!(fs::read(&saved).unwrap(), out.bytes().unwrap());
    assert_eq!(image::open(saved).unwrap().to_rgb8(), im);
    assert!(identity.unchanged());
    recipe.request.quality = Some(90);
    assert!(identity.prepare(recipe, &RUNNING).is_err());
}
