//! A valid progressive JPEG can end between scans, even after DC alone.
//! Ending *inside* the same scan must fail, regardless of the final EOI.
use super::{Segments, segment};
use crate::{Format, Pixels, Recipe, Source, test_dir};
use mozjpeg_rs::{Encoder, Subsampling};
use sha2::{Digest, Sha256};
use std::{fs, sync::atomic::AtomicBool};

const W: u32 = 85; // 6 MCU columns, but only 11 real luma blocks per row.
const H: u32 = 47;
const EOI: [u8; 2] = [0xff, 0xd9];

fn encode(height: u32, progressive: bool, restart: u16) -> Vec<u8> {
    let pixels = image::RgbImage::from_fn(W, height, |x, y| {
        image::Rgb([
            (x * 19 + y * 11) as u8,
            (x * y * 7 + x * 3) as u8,
            (y * 27 + (x ^ y) * 5) as u8,
        ])
    });
    Encoder::baseline_optimized()
        .quality(83)
        .subsampling(Subsampling::S420)
        .progressive(progressive)
        .optimize_huffman(progressive)
        .restart_interval(restart)
        .encode_rgb(pixels.as_raw(), W, height)
        .unwrap()
}

// mozjpeg-rs 0.9.2 writes DRI in progressive mode but does not insert RSTs
// there. Repeat one independently coded MCU row three times instead. Each
// row already ends in fill bits and starts with zero DC predictors/EOB run.
// A noninterleaved AC scan counts individual blocks, including no dummy Y
// blocks at the right edge. RST numbering starts over at each SOS.
fn progressive_with_restarts() -> Vec<u8> {
    let tile = encode(16, true, 0);
    let mut parts = Segments::new(&tile).unwrap();
    let mut result = vec![0xff, 0xd8];
    let mut luma = None;
    while !parts.rest.starts_with(&EOI) {
        let (tag, p) = parts.next().unwrap();
        match tag {
            0xc2 => {
                let mut frame = p.to_vec();
                frame[1..3].copy_from_slice(&(H as u16).to_be_bytes());
                assert_eq!(frame[7], 0x22);
                luma = Some(frame[6]);
                segment(&mut result, tag, &frame);
            }
            0xda => {
                let interval = if p[0] == 1 && p[1] == luma.unwrap() {
                    W.div_ceil(8) * 2
                } else {
                    W.div_ceil(16)
                };
                segment(&mut result, 0xdd, &(interval as u16).to_be_bytes());
                segment(&mut result, tag, p);
                let start = parts.rest;
                parts.scan_end().unwrap();
                let row = &start[..start.len() - parts.rest.len()];
                result.extend(row);
                for restart in [0xd0, 0xd1] {
                    result.extend([0xff, restart]);
                    result.extend(row);
                }
            }
            _ => segment(&mut result, tag, p),
        }
    }
    result.extend(EOI);
    result
}

struct Entropy {
    start: usize,
    end: usize,
    components: u8,
    ss: u8,
    ah: u8,
}

fn scans(bytes: &[u8]) -> Vec<Entropy> {
    let mut result = Vec::new();
    let mut parts = Segments::new(bytes).unwrap();
    while !parts.rest.starts_with(&EOI) {
        let (tag, p) = parts.next().unwrap();
        if tag == 0xda {
            let start = bytes.len() - parts.rest.len();
            parts.scan_end().unwrap();
            result.push(Entropy {
                start,
                end: bytes.len() - parts.rest.len(),
                components: p[0],
                ss: p[p.len() - 3],
                ah: p[p.len() - 1] >> 4,
            });
        }
    }
    result
}

fn end_at(bytes: &[u8], offset: usize) -> Vec<u8> {
    let mut prefix = bytes[..offset].to_vec();
    prefix.extend(EOI);
    prefix
}

fn valid(bytes: &[u8]) -> Pixels {
    let (pixels, format) = Pixels::decode(bytes).unwrap();
    assert_eq!(format, Format::Jpg);
    assert_eq!(pixels.dims(), (W, H));
    assert_eq!(pixels.channels(), 3);
    pixels
}

#[test]
fn odd_subsampled_sequential_and_progressive_with_and_without_restarts() {
    for (bytes, progressive, restart_count) in [
        (encode(H, false, 0), false, 0),
        (encode(H, false, 2), false, 8),
        (encode(H, true, 0), true, 0),
        (progressive_with_restarts(), true, 2),
    ] {
        let ranges = scans(&bytes);
        assert_eq!(ranges.len() > 1, progressive);
        for scan in ranges {
            let markers = bytes[scan.start..scan.end]
                .windows(2)
                .filter(|pair| pair[0] == 0xff && (0xd0..=0xd7).contains(&pair[1]));
            assert_eq!(markers.count(), restart_count);
        }
        valid(&bytes);
    }
}

#[test]
fn incorrect_restart_order_fails_even_with_complete_entropy() {
    for (mut bytes, index) in [(encode(H, false, 2), 0), (progressive_with_restarts(), 1)] {
        valid(&bytes);
        let ranges = scans(&bytes);
        let scan = &ranges[index];
        let offset = bytes[scan.start..scan.end]
            .windows(2)
            .position(|pair| pair == [0xff, 0xd1])
            .unwrap();
        bytes[scan.start + offset + 1] = 0xd3;
        assert!(
            Pixels::decode(&bytes).is_err(),
            "accepted RST0 then RST3 in scan {index}"
        );
    }
}

#[test]
fn eoi_cannot_complete_partial_dc_ac_or_ac_refinement() {
    let bytes = encode(H, true, 0);
    valid(&bytes);
    let ranges = scans(&bytes);
    let dc = &ranges[0];
    assert_eq!((dc.components, dc.ss, dc.ah), (3, 0, 0));
    let ac = ranges.iter().find(|s| s.ss > 0 && s.ah == 0).unwrap();
    let refinement = ranges.iter().find(|s| s.ss > 0 && s.ah > 0).unwrap();
    let mut accepted = Vec::new();
    for (name, scan) in [("DC", dc), ("AC", ac), ("AC refinement", refinement)] {
        // Keep the marker sequence intact. Avoid cutting through a stuffed FF.
        let mut cut = scan.start + (scan.end - scan.start) / 2;
        if bytes[cut - 1] == 0xff {
            cut -= 1;
        }
        assert!(scan.start < cut && cut < scan.end);
        if Pixels::decode(&end_at(&bytes, cut)).is_ok() {
            accepted.push(name);
        }
    }
    assert!(accepted.is_empty(), "accepted partial scans: {accepted:?}");
}

#[test]
fn complete_first_interleaved_dc_scan_is_a_valid_short_progression() {
    let dir = test_dir("jpeg-short-progression");
    let cancel = AtomicBool::new(false);
    for (name, bytes) in [
        ("plain.jpg", encode(H, true, 0)),
        ("restart.jpg", progressive_with_restarts()),
    ] {
        let ranges = scans(&bytes);
        let dc = &ranges[0];
        assert_eq!((dc.components, dc.ss, dc.ah), (3, 0, 0));
        let short = end_at(&bytes, dc.end);
        assert_eq!(scans(&short).len(), 1);
        let pixels = valid(&short);
        assert_ne!(pixels.digest(), valid(&bytes).digest());

        let path = dir.join(name);
        fs::write(&path, &short).unwrap();
        let digest: [u8; 32] = Sha256::digest(&short).into();
        let source = Source::inspect(&path, &cancel).unwrap();
        let prepared = source.prepare(Recipe::default(), &cancel).unwrap();
        assert!(prepared.proof.original);
        assert_eq!(prepared.proof.decoded_digest(), pixels.digest());
        assert_eq!(prepared.proof.original_digest(), digest);
        assert_eq!(source.digest(), digest);
        assert!(source.unchanged());
        assert_eq!(fs::read(path).unwrap(), short);
    }
}
