//! Byte-level fixtures independent of IMAGEIN' encoders and orientation code.
//! Original 5 x 3 raster, in storage order: ABCDE / FGHIJ / KLMNO.
use crate::{Format, Geometry, Header, Photo, Pixels, Recipe, Region, Request, Source, test_dir};
use image::{ExtendedColorType, codecs::webp::WebPEncoder};
use std::{fs, sync::atomic::AtomicBool};

const W: u32 = 5;
const H: u32 = 3;
const STORAGE: &[u8] = b"ABCDEFGHIJKLMNO";
const UPRIGHT: [&[u8]; 8] = [
    STORAGE,
    b"EDCBAJIHGFONMLK",
    b"ONMLKJIHGFEDCBA",
    b"KLMNOFGHIJABCDE",
    b"AFKBGLCHMDINEJO",
    b"KFALGBMHCNIDOJE",
    b"OJENIDMHCLGBKFA",
    b"EJODINCHMBGLAFK",
];

fn rgb(order: &[u8]) -> Vec<u8> {
    order.iter().flat_map(|&v| [v, v + 24, v + 64]).collect()
}

// Inline SHORT values in the first TIFF IFD. Keep byte order independent of
// the outer container, including the 32-bit entry count and directory offset.
fn tiff(little: bool, tags: &[(u16, u16)]) -> Vec<u8> {
    let short = |v: u16| {
        if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    };
    let long = |v: u32| {
        if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    };
    let mut b = if little {
        b"II".to_vec()
    } else {
        b"MM".to_vec()
    };
    b.extend(short(42));
    b.extend(long(8));
    b.extend(short(tags.len() as u16));
    for &(tag, value) in tags {
        b.extend(short(tag));
        b.extend(short(3));
        b.extend(long(1));
        b.extend(short(value));
        b.extend([0, 0]);
    }
    b.extend(long(0));
    b
}

fn exif(little: bool, orientation: u16) -> Vec<u8> {
    // An unrelated compression field precedes the orientation.
    tiff(little, &[(0x0103, 1), (0x0112, orientation)])
}

fn chunk_png(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut b = (data.len() as u32).to_be_bytes().to_vec();
    b.extend(name);
    b.extend(data);
    b.extend(crc32fast::hash(&b[4..]).to_be_bytes());
    b
}

fn png_with(exif: &[u8], late: bool) -> Vec<u8> {
    let mut b = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut b, W, H);
        enc.set_color(png::ColorType::Rgb);
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(&rgb(STORAGE)).unwrap();
        writer.finish().unwrap();
    }
    // Insert just after IHDR or immediately before IEND, never inside IDAT.
    let pos = if late { b.len() - 12 } else { 8 + 12 + 13 };
    b.splice(pos..pos, chunk_png(b"eXIf", exif));
    b
}

fn chunk_riff(dst: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    dst.extend(tag);
    dst.extend((payload.len() as u32).to_le_bytes());
    dst.extend(payload);
    if payload.len() % 2 == 1 {
        dst.push(0);
    }
}

fn set_riff_len(b: &mut [u8]) {
    let n = (b.len() - 8) as u32;
    b[4..8].copy_from_slice(&n.to_le_bytes());
}

fn webp_with(exif: &[u8], prefix: bool) -> Vec<u8> {
    let mut simple = Vec::new();
    WebPEncoder::new_lossless(&mut simple)
        .encode(&rgb(STORAGE), W, H, ExtendedColorType::Rgb8)
        .unwrap();
    assert_eq!(&simple[12..16], b"VP8L");
    let mut b = b"RIFF\0\0\0\0WEBP".to_vec();
    let mut vp8x = vec![0x08, 0, 0, 0]; // EXIF flag
    vp8x.extend(&(W - 1).to_le_bytes()[..3]);
    vp8x.extend(&(H - 1).to_le_bytes()[..3]);
    chunk_riff(&mut b, b"VP8X", &vp8x);
    b.extend(&simple[12..]);
    // The pad is outside the advertised payload. Omitting it misaligns EXIF.
    chunk_riff(&mut b, b"JUNK", &[17, 31, 73]);
    let mut metadata = if prefix {
        b"Exif\0\0".to_vec()
    } else {
        Vec::new()
    };
    metadata.extend(exif);
    chunk_riff(&mut b, b"EXIF", &metadata);
    set_riff_len(&mut b);
    b
}

fn assert_oriented(data: &[u8], expected: Format, orientation: u8) {
    let header = Header::inspect(data).unwrap();
    let dims = if orientation >= 5 { (H, W) } else { (W, H) };
    assert_eq!(header.format, expected);
    assert_eq!(header.orientation, orientation);
    assert_eq!((header.width, header.height), dims);
    let (pixels, format) = Pixels::decode(data).unwrap();
    assert_eq!(format, expected);
    assert_eq!(pixels.dims(), dims);
    assert!(!pixels.alpha);
    assert_eq!(pixels.data, rgb(UPRIGHT[usize::from(orientation - 1)]));
}

#[test]
fn png_exif_can_precede_or_follow_idat_in_both_byte_orders() {
    for orientation in 1u8..=8 {
        for little in [true, false] {
            let metadata = exif(little, orientation.into());
            for late in [false, true] {
                assert_oriented(&png_with(&metadata, late), Format::Png, orientation);
            }
        }
    }
}

#[test]
fn webp_reads_padded_chunks_and_optional_exif_prefix() {
    for orientation in 1u8..=8 {
        for little in [true, false] {
            let metadata = exif(little, orientation.into());
            for prefix in [true, false] {
                let mut webp = webp_with(&metadata, prefix);
                assert_oriented(&webp, Format::WebP, orientation);
                // An apparent second EXIF after the declared end is not a RIFF chunk.
                chunk_riff(
                    &mut webp,
                    b"EXIF",
                    &exif(!little, 9 - u16::from(orientation)),
                );
                assert_oriented(&webp, Format::WebP, orientation);
            }
        }
    }
}

#[test]
fn optional_fields_without_orientation_do_not_rotate_pixels() {
    for little in [true, false] {
        let metadata = tiff(little, &[(0x0103, 1)]);
        assert_oriented(&png_with(&metadata, true), Format::Png, 1);
        assert_oriented(&webp_with(&metadata, true), Format::WebP, 1);
    }
}

fn reject(data: &[u8], why: &str) {
    assert!(Header::inspect(data).is_err(), "header accepted {why}");
    assert!(Pixels::decode(data).is_err(), "decoder accepted {why}");
}

#[test]
fn conflicting_or_malformed_orientation_cannot_default_to_upright() {
    for little in [true, false] {
        let both = tiff(little, &[(0x0112, 2), (0x0112, 3)]);
        let mut bad_type = tiff(little, &[(0x0112, 6)]);
        bad_type[12..14].copy_from_slice(&if little {
            4u16.to_le_bytes()
        } else {
            4u16.to_be_bytes()
        });
        let mut bad_count = tiff(little, &[(0x0112, 6)]);
        bad_count[14..18].copy_from_slice(&if little {
            2u32.to_le_bytes()
        } else {
            2u32.to_be_bytes()
        });
        let mut cut_short = tiff(little, &[(0x0112, 6)]);
        cut_short.truncate(19);
        for (why, metadata) in [
            ("conflicting tags", both),
            ("orientation zero", exif(little, 0)),
            ("orientation above eight", exif(little, 9)),
            ("wrong integer type", bad_type),
            ("two values", bad_count),
            ("short orientation", cut_short),
        ] {
            reject(&png_with(&metadata, true), why);
            reject(&webp_with(&metadata, true), why);
        }
    }

    let mut png = png_with(&exif(true, 1), false);
    let end = png.len() - 12;
    png.splice(end..end, chunk_png(b"eXIf", &exif(false, 3)));
    reject(&png, "two conflicting PNG chunks");
    let mut webp = webp_with(&exif(true, 1), false);
    chunk_riff(&mut webp, b"EXIF", &exif(false, 3));
    set_riff_len(&mut webp);
    reject(&webp, "two conflicting WebP chunks");
}

#[test]
fn png_checks_crcs_including_late_metadata_and_iend() {
    let data = png_with(&exif(false, 7), true);
    let mut offset = 8;
    let mut checked = Vec::new();
    while offset < data.len() {
        let n = u32::from_be_bytes(data[offset..offset + 4].try_into().unwrap()) as usize;
        let tag = &data[offset + 4..offset + 8];
        let mut broken = data.clone();
        broken[offset + 8 + n] ^= 1;
        reject(&broken, std::str::from_utf8(tag).unwrap());
        checked.push(tag);
        offset += 12 + n;
    }
    assert!(checked.contains(&&b"IDAT"[..]));
    assert!(checked.contains(&&b"eXIf"[..]));
    assert!(checked.contains(&&b"IEND"[..]));
    reject(&data[..data.len() - 12], "absent IEND");
    reject(&data[..data.len() - 1], "short IEND CRC");
}

#[test]
fn riff_declared_size_bounds_payload_padding_and_metadata() {
    let bytes = webp_with(&exif(true, 5), true);
    reject(&bytes[..bytes.len() - 1], "truncated RIFF");

    let mut crossed = bytes.clone();
    let shortened = (crossed.len() - 10) as u32;
    crossed[4..8].copy_from_slice(&shortened.to_le_bytes());
    reject(
        &crossed,
        "EXIF crosses the RIFF boundary despite available trailing bytes",
    );

    let mut truncated = bytes.clone();
    truncated.truncate(truncated.len() - 4);
    set_riff_len(&mut truncated);
    reject(&truncated, "EXIF length exceeds available payload");

    let mut odd = bytes;
    chunk_riff(&mut odd, b"NOTE", &[7, 11, 13]);
    set_riff_len(&mut odd);
    assert_oriented(&odd, Format::WebP, 5);
    odd.pop();
    set_riff_len(&mut odd);
    reject(&odd, "odd payload without a pad byte");

    let mut tail = webp_with(&exif(false, 4), false);
    tail.extend(b"EXIF");
    set_riff_len(&mut tail);
    reject(&tail, "half a chunk header");
}

#[test]
fn crop_uses_upright_coordinates_and_exports_normalized_pixels_only_once() {
    let dir = test_dir("oriented-png-webp");
    let flag = AtomicBool::new(false);
    for (name, data) in [
        ("late.png", png_with(&exif(true, 6), true)),
        ("prefixed.webp", webp_with(&exif(false, 6), true)),
    ] {
        let path = dir.join(name);
        fs::write(&path, &data).unwrap();
        let input = Source::inspect(&path, &flag).unwrap();
        assert_eq!(input.header.orientation, 6);
        assert_eq!(input.thumbnail(3, &flag).unwrap().pixels.dims(), (2, 3));
        let original = Photo::open(&path).unwrap();
        assert_eq!(original.pixels.data, rgb(UPRIGHT[5]));

        let reuse = input.prepare(Recipe::default(), &flag).unwrap();
        assert!(reuse.proof.original);
        assert_eq!(reuse.proof.decoded_digest(), original.pixels.digest());

        let recipe = Recipe {
            request: Request {
                format: Some(Format::Png),
                ..Default::default()
            },
            geometry: Geometry {
                // The selected rectangle extends below the original storage height.
                crop: Some(Region {
                    x: 1,
                    y: 2,
                    width: 2,
                    height: 3,
                }),
                exact: None,
            },
            lossless: false,
        };
        let prepared = input.prepare(recipe, &flag).unwrap();
        assert!(!prepared.proof.original);
        let output = prepared.proof.save(&prepared.photo, None).unwrap();
        let reopened = Photo::open(&output).unwrap();
        assert_ne!(path, output);
        assert_eq!(reopened.format, Format::Png);
        assert_eq!(reopened.header.orientation, 1);
        assert_eq!(reopened.pixels.dims(), (2, 3));
        assert_eq!(reopened.pixels.data, rgb(b"HCIDJE"));
        assert_eq!(reopened.pixels.digest(), prepared.proof.decoded_digest());
        assert_eq!(fs::read(output).unwrap(), prepared.proof.bytes().unwrap());
        assert!(input.unchanged());
        assert_eq!(fs::read(path).unwrap(), data);
    }
}
