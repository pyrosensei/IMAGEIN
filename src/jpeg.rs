//! JPEG header inspection and lossless repacking near a limit.
//! Only the ordinary one-scan, non-restart baseline form is Huffman optimized.
//! Unsupported scans can still use the unchanged entropy data. Every proposed
//! result must also pass an independent full decoded-pixel equality check.
#[cfg(test)]
mod tests_progression;
mod validate;

use crate::input::{BAD, Orientations};
use crate::{
    Format, Header, check,
    metrics::{Phase, span},
};
use image::DynamicImage;
use mozjpeg_rs::huffman::{DerivedTable, generate_optimal_table};
use std::sync::atomic::AtomicBool;

struct Segments<'a> {
    rest: &'a [u8],
}
impl<'a> Segments<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        Some(Self {
            rest: data.strip_prefix(&[255, 216])?,
        })
    }
    // Escaped 0xff values and restart markers are part of the entropy
    // stream. Stop only at a marker outside the compressed data.
    fn scan_end(&mut self) -> Option<()> {
        let mut i = 0;
        loop {
            i += self.rest.get(i..)?.iter().position(|&v| v == 0xff)?;
            let mut j = i + 1;
            while self.rest.get(j) == Some(&0xff) {
                j += 1;
            }
            match *self.rest.get(j)? {
                0 | 0xd0..=0xd7 => i = j + 1,
                _ => {
                    if i == 0 {
                        return None;
                    }
                    self.rest = &self.rest[j - 1..];
                    return Some(());
                }
            }
        }
    }
    fn next(&mut self) -> Option<(u8, &'a [u8])> {
        self.rest = self.rest.strip_prefix(&[255])?;
        while self.rest.first() == Some(&255) {
            self.rest = &self.rest[1..]
        }
        let (&tag, rest) = self.rest.split_first()?;
        let len = word(rest)?;
        let payload = rest.get(2..len)?;
        self.rest = rest.get(len..)?;
        Some((tag, payload))
    }
}
fn word(bytes: &[u8]) -> Option<usize> {
    Some(u16::from_be_bytes(bytes.get(..2)?.try_into().ok()?) as usize)
}
const VARIANT: &str =
    "This JPEG variant is unsupported. Choose an 8-bit baseline or progressive JPEG.";

pub(crate) fn header(data: &[u8]) -> Result<Header, String> {
    let mut seg = Segments::new(data).ok_or(BAD)?;
    let mut dims = None;
    let mut profile = false;
    let mut orientation = Orientations::default();
    let mut scans = 0;
    loop {
        if seg.rest.starts_with(&[0xff, 0xd9]) {
            if scans == 0 {
                return Err(BAD.into());
            }
            let (width, height) = dims.ok_or(BAD)?;
            return Ok(Header {
                format: Format::Jpg,
                width,
                height,
                orientation: orientation.finish()?,
                high_depth: false,
                profile,
                alpha_channel: false,
            });
        }
        let (tag, p) = seg.next().ok_or(BAD)?;
        match tag {
            0xc0..=0xc2 => {
                if dims.is_some() || p.len() < 6 {
                    return Err(BAD.into());
                }
                if p[0] != 8 || !matches!(p[5], 1 | 3 | 4) {
                    return Err(VARIANT.into());
                }
                if p.len() != 6 + 3 * usize::from(p[5]) {
                    return Err(BAD.into());
                }
                dims = Some((
                    word(&p[3..]).ok_or(BAD)? as u32,
                    word(&p[1..]).ok_or(BAD)? as u32,
                ));
            }
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return Err(VARIANT.into()),
            0xe1 if p.starts_with(b"Exif\0\0") => orientation.observe(p),
            0xe2 if p.starts_with(b"ICC_PROFILE\0") => profile = true,
            0xda => {
                if p.len() < 6 || dims.is_none() {
                    return Err(BAD.into());
                }
                scans += 1;
                if scans > 100 {
                    return Err(VARIANT.into());
                }
                seg.scan_end().ok_or(BAD)?;
            }
            _ => (),
        }
    }
}

// Use the image crate's locked JPEG decoder directly. Its 0.25.10 wrapper
// explicitly permits incomplete MCUs and also copies the compressed buffer.
pub(crate) fn decode(
    data: &[u8],
    w: u32,
    h: u32,
    cancel: &AtomicBool,
) -> Result<DynamicImage, String> {
    let valid = validate::check_scans(data, cancel);
    check(cancel)?;
    valid.ok_or(BAD)?;
    use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    use zune_jpeg::{JpegDecoder, errors::DecodeErrors};
    let error = |e: DecodeErrors| match e {
        DecodeErrors::Unsupported(_) => VARIANT,
        _ => BAD,
    };
    let options = DecoderOptions::default()
        .set_strict_mode(true)
        .set_max_width(8192)
        .set_max_height(8192)
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(data), options);
    decoder.decode_headers().map_err(error)?;
    if decoder.dimensions() != Some((w as usize, h as usize)) {
        return Err(BAD.into());
    }
    let samples = decoder.decode().map_err(error)?;
    match decoder.output_colorspace() {
        Some(ColorSpace::RGB) => Ok(DynamicImage::ImageRgb8(
            image::ImageBuffer::from_raw(w, h, samples).ok_or(BAD)?,
        )),
        Some(ColorSpace::Luma) => Ok(DynamicImage::ImageLuma8(
            image::ImageBuffer::from_raw(w, h, samples).ok_or(BAD)?,
        )),
        _ => Err(VARIANT.into()),
    }
}

fn segment(dst: &mut Vec<u8>, tag: u8, bytes: &[u8]) {
    dst.extend([0xff, tag]);
    dst.extend(((bytes.len() + 2) as u16).to_be_bytes());
    dst.extend(bytes);
}
fn prefix(orientation: u8) -> Vec<u8> {
    let mut dst = vec![255, 216];
    if orientation != 1 {
        let mut exif =
            b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\0\0\0\0\0\0\0\0".to_vec();
        exif[24] = orientation;
        segment(&mut dst, 0xe1, &exif);
    }
    dst
}

pub(crate) fn repack(
    data: &[u8],
    orientation: u8,
    cap: usize,
    cancel: &AtomicBool,
) -> Option<Vec<u8>> {
    let _time = span(Phase::Encode);
    let mut seg = Segments::new(data)?;
    let mut raw = prefix(orientation);
    let mut optimized = prefix(orientation);
    let mut frame = None;
    let mut eligible = true;
    let mut tables: [Option<Table>; 8] = Default::default();
    loop {
        check(cancel).ok()?;
        let (tag, p) = seg.next()?;
        match tag {
            0xda => {
                // A post-scan APP/COM segment or a trailing motion clip must
                // not be copied into a newly created metadata-stripped file.
                let mut tail = Segments { rest: seg.rest };
                tail.scan_end()?;
                if tail.rest.starts_with(&[0xff, 0xd9]) {
                    let end = seg.rest.len() - tail.rest.len() + 2;
                    if raw.len() + p.len() + 4 + end < cap {
                        segment(&mut raw, tag, p);
                        raw.extend_from_slice(&seg.rest[..end]);
                        return Some(raw);
                    }
                }
                if !eligible {
                    return None;
                }
                let scan = Scan::parse(frame?, p)?;
                let mut hist = [[0i64; 257]; 8];
                scan.visit(seg.rest, &tables, cancel, |slot, symbol, _, _| {
                    hist[slot][symbol as usize] += 1;
                    Some(())
                })?;
                let mut out_tables: [DerivedTable; 8] =
                    std::array::from_fn(|_| DerivedTable::default());
                for (slot, freq) in hist.iter_mut().enumerate() {
                    if freq.iter().all(|&v| v == 0) {
                        continue;
                    }
                    let table = generate_optimal_table(freq).ok()?;
                    out_tables[slot] = DerivedTable::from_huff_table(&table, slot < 4).ok()?;
                    let n: usize = table.bits[1..].iter().map(|v| *v as usize).sum();
                    let mut bytes = vec![(slot % 4 + (slot / 4) * 16) as u8];
                    bytes.extend_from_slice(&table.bits[1..]);
                    bytes.extend_from_slice(&table.huffval[..n]);
                    segment(&mut optimized, 0xc4, &bytes);
                }
                segment(&mut optimized, tag, p);
                let mut writer = Bits {
                    dst: optimized,
                    pending: 0,
                    n: 0,
                };
                scan.visit(seg.rest, &tables, cancel, |slot, symbol, value, count| {
                    let (bits, len) = out_tables[slot].get_code(symbol);
                    if len == 0 || writer.dst.len() >= cap {
                        return None;
                    }
                    writer.write(bits, len);
                    writer.write(value, count);
                    Some(())
                })?;
                if writer.n != 0 {
                    let fill = 8 - writer.n;
                    writer.write((1 << fill) - 1, fill)
                }
                writer.dst.extend([255, 217]);
                return (writer.dst.len() < cap).then_some(writer.dst);
            }
            0xc4 => {
                if parse_tables(p, &mut tables).is_none() {
                    eligible = false
                }
                segment(&mut raw, tag, p);
                continue;
            }
            0xc0 => frame = Some(p),
            0xc1 | 0xc2 | 0xdd => eligible = false,
            0xe0 if p.starts_with(b"JFIF\0") && p.len() >= 14 => {
                let mut jfif = [0; 14];
                jfif[..12].copy_from_slice(&p[..12]);
                for d in [&mut raw, &mut optimized] {
                    segment(d, tag, &jfif)
                }
                continue;
            }
            0xe2 if p.starts_with(b"ICC_PROFILE\0") => (),
            0xee if p.starts_with(b"Adobe") => (),
            0xe0..=0xef | 0xfe => continue,
            _ => (),
        }
        for d in [&mut raw, &mut optimized] {
            segment(d, tag, p)
        }
    }
}

struct Table {
    counts: [u8; 17],
    starts: [u32; 17],
    index: [usize; 17],
    symbols: [u8; 256],
    // First nine bits identify most JPEG symbols without a per-bit loop.
    prefix: [(u8, u8); 512],
}
fn parse_tables(mut p: &[u8], tables: &mut [Option<Table>; 8]) -> Option<()> {
    while !p.is_empty() {
        let tag = *p.first()?;
        if tag & 0xec != 0 {
            return None;
        }
        let slot = (tag & 3) as usize + (tag >> 4) as usize * 4;
        let mut t = Table {
            counts: [0; 17],
            starts: [0; 17],
            index: [0; 17],
            symbols: [0; 256],
            prefix: [(0, 0); 512],
        };
        t.counts[1..].copy_from_slice(p.get(1..17)?);
        let mut code = 0;
        let mut n = 0;
        for len in 1..=16 {
            t.index[len] = n;
            t.starts[len] = code;
            n += t.counts[len] as usize;
            code += u32::from(t.counts[len]);
            if code >= 1 << len || n > 256 {
                return None;
            }
            code <<= 1;
        }
        t.symbols[..n].copy_from_slice(p.get(17..17 + n)?);
        for len in 1..=9 {
            let shift = 9 - len;
            for i in 0..t.counts[len] as usize {
                let start = (t.starts[len] as usize + i) << shift;
                t.prefix[start..start + (1 << shift)]
                    .fill((t.symbols[t.index[len] + i], len as u8));
            }
        }
        tables[slot] = Some(t);
        p = &p[17 + n..];
    }
    Some(())
}
struct Reader<'a> {
    data: &'a [u8],
    bits: u64,
    n: u8,
}
impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            bits: 0,
            n: 0,
        }
    }
    // Never insert imaginary bytes after a marker. A short lookahead is
    // harmless so long as every bit we consume came from an entropy byte.
    #[inline]
    fn fill(&mut self, n: u8) {
        while self.n < n {
            if let Some(raw) = self.data.first_chunk::<4>()
                && !raw.contains(&0xff)
            {
                self.bits = (self.bits << 32) | u64::from(u32::from_be_bytes(*raw));
                self.data = &self.data[4..];
                self.n += 32;
                return;
            }
            let Some((&byte, tail)) = self.data.split_first() else {
                break;
            };
            self.data = if byte == 255 {
                if let Some(rest) = tail.strip_prefix(&[0]) {
                    rest
                } else {
                    break;
                }
            } else {
                tail
            };
            self.bits = (self.bits << 8) | u64::from(byte);
            self.n += 8;
        }
    }
    #[inline]
    fn get(&mut self, n: u8) -> Option<u32> {
        if self.n < n {
            self.fill(n);
        }
        self.n = self.n.checked_sub(n)?;
        Some(((self.bits >> self.n) as u32) & ((1 << n) - 1))
    }
    fn boundary(&mut self) -> Option<()> {
        // An entropy segment can end with up to seven alignment bits and
        // a run of 0xff fill bytes before the marker.
        if self.n > 7 || self.data.first() != Some(&0xff) {
            return None;
        }
        self.n = 0;
        while self.data.starts_with(&[255, 255]) {
            self.data = &self.data[1..];
        }
        (*self.data.get(1)? != 0).then_some(())
    }
    fn restart(&mut self, idx: usize) -> Option<()> {
        self.boundary()?;
        self.data = self.data.strip_prefix(&[255, 0xd0 + (idx % 8) as u8])?;
        Some(())
    }
    #[inline]
    fn symbol(&mut self, t: &Table) -> Option<u8> {
        if self.n < 9 {
            self.fill(9);
        }
        if self.n >= 9 {
            let (symbol, len) = t.prefix[((self.bits >> (self.n - 9)) & 511) as usize];
            if len != 0 {
                self.n -= len;
                return Some(symbol);
            }
        }
        self.long_symbol(t)
    }
    #[cold]
    fn long_symbol(&mut self, t: &Table) -> Option<u8> {
        let mut code = 0;
        for len in 1..=16 {
            code = (code << 1) | self.get(1)?;
            let offset = code.checked_sub(t.starts[len])?;
            if offset < u32::from(t.counts[len]) {
                return Some(t.symbols[t.index[len] + offset as usize]);
            }
        }
        None
    }
}
struct Bits {
    dst: Vec<u8>,
    pending: u32,
    n: u8,
}
impl Bits {
    fn write(&mut self, value: u32, len: u8) {
        self.pending = (self.pending << len) | value;
        self.n += len;
        while self.n >= 8 {
            self.n -= 8;
            let byte = (self.pending >> self.n) as u8;
            self.dst.push(byte);
            if byte == 255 {
                self.dst.push(0)
            }
        }
    }
}

struct Scan {
    mcus: usize,
    blocks: Vec<(usize, usize)>,
}
impl Scan {
    fn parse(frame: &[u8], scan: &[u8]) -> Option<Self> {
        let h = word(frame.get(1..)?)?;
        let w = word(frame.get(3..)?)?;
        let count = *frame.get(5)? as usize;
        if !matches!(count, 1 | 3)
            || frame.len() != 6 + count * 3
            || scan.len() != count * 2 + 4
            || scan[0] as usize != count
            || !scan.ends_with(&[0, 63, 0])
            || w * h > 32_000_000
        {
            return None;
        }
        let (mut max_h, mut max_v) = (1, 1);
        let mut blocks = Vec::new();
        for s in scan[1..1 + 2 * count].as_chunks::<2>().0 {
            let comp = frame[6..]
                .as_chunks::<3>()
                .0
                .iter()
                .find(|c| c[0] == s[0])?;
            let (x, y) = ((comp[1] >> 4) as usize, (comp[1] & 15) as usize);
            let (dc, ac) = ((s[1] >> 4) as usize, (s[1] & 15) as usize);
            if !(1..=4).contains(&x) || !(1..=4).contains(&y) || dc >= 4 || ac >= 4 {
                return None;
            }
            max_h = max_h.max(x);
            max_v = max_v.max(y);
            blocks.extend(std::iter::repeat_n((dc, 4 + ac), x * y));
        }
        if blocks.len() > 10 || (count == 1 && blocks.len() != 1) {
            return None;
        }
        Some(Self {
            mcus: w.div_ceil(8 * max_h) * h.div_ceil(8 * max_v),
            blocks,
        })
    }
    fn visit(
        &self,
        data: &[u8],
        tables: &[Option<Table>; 8],
        cancel: &AtomicBool,
        mut emit: impl FnMut(usize, u8, u32, u8) -> Option<()>,
    ) -> Option<()> {
        let mut r = Reader::new(data);
        self.walk(&mut r, tables, 0, cancel, &mut emit)?;
        r.data.starts_with(&[255, 217]).then_some(())
    }
    fn walk(
        &self,
        r: &mut Reader<'_>,
        tables: &[Option<Table>; 8],
        interval: usize,
        cancel: &AtomicBool,
        mut emit: impl FnMut(usize, u8, u32, u8) -> Option<()>,
    ) -> Option<()> {
        let mut next_reset = interval;
        let mut resets = 0;
        for i in 0..self.mcus {
            if interval != 0 && i == next_reset {
                r.restart(resets)?;
                next_reset += interval;
                resets += 1;
            }
            if i % 128 == 0 {
                check(cancel).ok()?
            }
            for &(dc, ac) in &self.blocks {
                let category = r.symbol(tables[dc].as_ref()?)?;
                if category > 11 {
                    return None;
                }
                emit(dc, category, r.get(category)?, category)?;
                let mut k = 1;
                while k < 64 {
                    let symbol = r.symbol(tables[ac].as_ref()?)?;
                    let len = symbol & 15;
                    if len > 10 || len == 0 && !matches!(symbol, 0 | 240) {
                        return None;
                    }
                    emit(ac, symbol, r.get(len)?, len)?;
                    if symbol == 0 {
                        break;
                    }
                    k += usize::from(symbol >> 4) + 1;
                }
                if k > 64 {
                    return None;
                }
            }
        }
        r.boundary()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pixels, Recipe, Source, test_dir};
    use std::fs;
    fn pattern() -> Vec<u8> {
        let pixels = image::RgbImage::from_fn(513, 277, |x, y| {
            image::Rgb([
                (x * 29 + y * 11) as u8,
                (x * 13 + y * 9) as u8,
                (x * y * 7) as u8,
            ])
        });
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85)
            .encode_image(&pixels)
            .unwrap();
        bytes
    }

    #[test]
    fn eoi_does_not_make_half_a_photo_valid() {
        let bytes = pattern();
        let stop = AtomicBool::new(false);
        let dir = test_dir("broken-entropy");
        let file = dir.join("damaged.jpg");
        for offset in [bytes.len() / 4, bytes.len() / 2, bytes.len() * 3 / 4] {
            let mut cut = bytes[..offset].to_vec();
            cut.extend([255, 217]);
            fs::write(&file, &cut).unwrap();
            assert!(
                Pixels::decode(&cut).is_err(),
                "accepted {offset} / {}",
                bytes.len()
            );
            if let Ok(src) = Source::inspect(&file, &stop) {
                assert!(src.prepare(Recipe::default(), &stop).is_err());
                assert!(src.unchanged());
            }
            assert_eq!(fs::read(&file).unwrap(), cut);
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn odd_progressive_sequential_color_and_grayscale() {
        let gray = (0..117 * 63).map(|i| (i * 13) as u8).collect::<Vec<_>>();
        let rgb = gray.iter().flat_map(|&v| [v, 180, 85]).collect::<Vec<_>>();
        for progressive in [false, true] {
            let e = mozjpeg_rs::Encoder::baseline_optimized().progressive(progressive);
            for bytes in [
                e.encode_gray(&gray, 117, 63).unwrap(),
                e.encode_rgb(&rgb, 117, 63).unwrap(),
            ] {
                let (p, format) = Pixels::decode(&bytes).unwrap();
                assert_eq!(format, Format::Jpg);
                assert_eq!(p.dims(), (117, 63));
                assert_eq!(p.channels(), 3);
            }
        }
    }

    #[test]
    fn four_component_adobe_jpeg_decodes_to_rgb() {
        // One neutral MCU, four independent components. Category 0 and EOB
        // each have one bit (0), so the entire entropy stream is one byte.
        let mut b = vec![255, 216];
        segment(&mut b, 0xee, b"Adobe\0\x64\0\0\0\0\0");
        let mut dqt = [1; 65];
        dqt[0] = 0;
        segment(&mut b, 0xdb, &dqt);
        segment(
            &mut b,
            0xc0,
            &[
                8, 0, 7, 0, 5, 4, b'C', 17, 0, b'M', 17, 0, b'Y', 17, 0, b'K', 17, 0,
            ],
        );
        let mut table = [0; 18];
        table[1] = 1;
        segment(&mut b, 0xc4, &table);
        table[0] = 16;
        segment(&mut b, 0xc4, &table);
        segment(
            &mut b,
            0xda,
            &[4, b'C', 0, b'M', 0, b'Y', 0, b'K', 0, 0, 63, 0],
        );
        b.extend([0, 255, 217]);
        let p = Pixels::decode(&b).unwrap().0;
        assert_eq!(p.dims(), (5, 7));
        assert!(!p.alpha);
        assert!(p.data.iter().all(|&v| v == p.data[0]));
    }

    #[test]
    fn unreadable_orientation_is_distinct_from_bad_entropy() {
        let b = pattern();
        let mut changed = vec![255, 216];
        let mut exif =
            b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
        segment(&mut changed, 0xe1, &exif);
        exif[24] = 8;
        segment(&mut changed, 0xe1, &exif);
        changed.extend(&b[2..]);
        assert!(
            Header::inspect(&changed)
                .unwrap_err()
                .contains("orientation")
        );
        let mut unsupported = b;
        let sof = unsupported
            .windows(2)
            .position(|m| m == [255, 192])
            .unwrap();
        unsupported[sof + 4] = 12;
        assert!(
            Header::inspect(&unsupported)
                .unwrap_err()
                .contains("unsupported")
        );
    }

    #[test]
    fn repacked_jpeg_never_copies_trailing_attachments_or_late_comments() {
        let mut b = pattern();
        let n = b.len();
        b.extend(b"attachment outside the JPEG");
        let stop = AtomicBool::new(false);
        let out = repack(&b, 1, b.len() + 256, &stop).unwrap();
        assert!(out.ends_with(&[255, 217]));
        assert_eq!(Pixels::decode(&b).unwrap(), Pixels::decode(&out).unwrap());
        b.truncate(n - 2);
        segment(&mut b, 0xfe, b"private comment");
        b.extend([255, 217]);
        assert!(repack(&b, 1, b.len() + 100, &stop).is_none());
    }
}
