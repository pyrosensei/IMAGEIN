//! A header and file identity can outlive a job without keeping its bytes.
//! Header inspection alone is never a successful result.
use crate::{
    Format, Photo, Pixels, check,
    metrics::{self, Phase, span},
    store,
};
#[cfg(test)]
mod tests;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

pub(crate) const BAD: &str = "This picture is damaged or incomplete. Try a different file.";
const ANIMATED: &str = "Animation would be lost. Choose a still picture.";
pub(crate) const CHANGED: &str = "Source changed or moved. Open it again before saving.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub format: Format,
    /// Width and height after applying the orientation.
    pub width: u32,
    pub height: u32,
    pub orientation: u8,
    pub high_depth: bool,
    pub profile: bool,
    pub alpha_channel: bool,
}
impl Header {
    pub fn inspect(data: &[u8]) -> Result<Self, String> {
        let mut h = match image::guess_format(data) {
            Ok(image::ImageFormat::Jpeg) => crate::jpeg::header(data)?,
            Ok(image::ImageFormat::Png) => png_header(data)?,
            Ok(image::ImageFormat::WebP) => webp_header(data)?,
            _ => return Err("Open one still JPEG, PNG or WebP picture.".into()),
        };
        if (5..=8).contains(&h.orientation) {
            std::mem::swap(&mut h.width, &mut h.height);
        }
        if h.width == 0
            || h.height == 0
            || h.width.max(h.height) > 8192
            || u64::from(h.width) * u64::from(h.height) > 32_000_000
        {
            return Err("Choose up to 32 MP and 8192 pixels per edge.".into());
        }
        Ok(h)
    }
    pub(crate) fn coded_size(&self) -> (u32, u32) {
        if (5..=8).contains(&self.orientation) {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }
}

// Read only IFD0, never offsets to thumbnails or arbitrary metadata chains.
// Both TIFF byte orders and the optional six-byte WebP Exif prefix occur.
#[derive(Default)]
pub(crate) struct Orientations {
    first: Option<u8>,
    ambiguous: bool,
}
impl Orientations {
    pub fn observe(&mut self, raw: &[u8]) {
        match Self::value(raw.strip_prefix(b"Exif\0\0").unwrap_or(raw)) {
            Some(Some(v)) if self.first.is_none_or(|prev| prev == v) => self.first = Some(v),
            Some(None) => (),
            _ => self.ambiguous = true,
        }
    }
    pub fn finish(self) -> Result<u8, String> {
        if self.ambiguous {
            Err("Unsupported or conflicting orientation metadata. Open a copy with a known orientation.".into())
        } else {
            Ok(self.first.unwrap_or(1))
        }
    }
    fn value(tiff: &[u8]) -> Option<Option<u8>> {
        let (word, dword) = match tiff.get(..4)? {
            b"II\x2a\0" => (
                u16::from_le_bytes as fn([u8; 2]) -> u16,
                u32::from_le_bytes as fn([u8; 4]) -> u32,
            ),
            b"MM\0\x2a" => (
                u16::from_be_bytes as fn([u8; 2]) -> u16,
                u32::from_be_bytes as fn([u8; 4]) -> u32,
            ),
            _ => return None,
        };
        let start = dword(tiff.get(4..8)?.try_into().ok()?) as usize;
        if start == 0 {
            return Some(None);
        }
        if start < 8 {
            return None;
        }
        let directory = tiff.get(start..)?;
        let count = usize::from(word(directory.get(..2)?.try_into().ok()?));
        let mut result = None;
        for entry in directory.get(2..2 + count * 12)?.as_chunks::<12>().0 {
            if word([entry[0], entry[1]]) != 0x112 {
                continue;
            }
            let kind = word([entry[2], entry[3]]);
            let size = dword(entry[4..8].try_into().ok()?);
            let orientation = word([entry[8], entry[9]]);
            if kind != 3
                || size != 1
                || !(1..=8).contains(&orientation)
                || result.is_some_and(|previous| previous != orientation as u8)
            {
                return None;
            }
            result = Some(orientation as u8);
        }
        Some(result)
    }
}

fn be(b: &[u8]) -> Result<u32, &'static str> {
    Ok(u32::from_be_bytes(b.try_into().map_err(|_| BAD)?))
}
fn le(b: &[u8]) -> Result<u32, &'static str> {
    Ok(u32::from_le_bytes(b.try_into().map_err(|_| BAD)?))
}
fn png_header(data: &[u8]) -> Result<Header, String> {
    let mut rest = data.get(8..).ok_or(BAD)?;
    let mut dimensions = None;
    let mut tags = Orientations::default();
    let mut profile = false;
    let mut high_depth = false;
    let mut alpha_channel = false;
    let mut has_idat = false;
    let mut has_exif = false;
    loop {
        let len = be(rest.get(..4).ok_or(BAD)?)? as usize;
        let end = len.checked_add(8).ok_or(BAD)?;
        let chunk = rest.get(..end).ok_or(BAD)?;
        let crc = be(rest.get(end..end.checked_add(4).ok_or(BAD)?).ok_or(BAD)?)?;
        if crc32fast::hash(&chunk[4..]) != crc {
            return Err(BAD.into());
        }
        let payload = &chunk[8..];
        let name = &chunk[4..8];
        if dimensions.is_none() && name != b"IHDR" {
            return Err(BAD.into());
        }
        match name {
            b"IHDR" if dimensions.is_none() && len == 13 => {
                dimensions = Some((be(&payload[..4])?, be(&payload[4..8])?));
                high_depth = payload[8] == 16;
                alpha_channel = matches!(payload[9], 4 | 6);
            }
            b"IHDR" => return Err(BAD.into()),
            b"IDAT" => has_idat |= !payload.is_empty(),
            b"tRNS" => alpha_channel = true,
            b"iCCP" => profile = true,
            b"eXIf" => {
                if has_exif {
                    return Err("Unsupported duplicate PNG orientation metadata.".into());
                }
                has_exif = true;
                tags.observe(payload);
            }
            b"acTL" | b"fcTL" | b"fdAT" => return Err(ANIMATED.into()),
            b"IEND" if len == 0 && has_idat => break,
            b"IEND" => return Err(BAD.into()),
            _ => (),
        }
        rest = &rest[end + 4..];
    }
    let (width, height) = dimensions.ok_or(BAD)?;
    Ok(Header {
        format: Format::Png,
        width,
        height,
        orientation: tags.finish()?,
        high_depth,
        profile,
        alpha_channel,
    })
}

// Ignore bytes beyond the declared RIFF container, but require the complete
// header, payload and padding of every chunk inside it.
pub(crate) fn riff(data: &[u8]) -> Result<&[u8], &'static str> {
    let size = le(data.get(4..8).ok_or(BAD)?)? as usize;
    data.get(..size.checked_add(8).ok_or(BAD)?).ok_or(BAD)
}
fn webp_header(data: &[u8]) -> Result<Header, String> {
    use libwebp_sys as wp;
    let frame = riff(data)?;
    let mut rest = frame.get(12..).ok_or(BAD)?;
    let mut profile = false;
    let mut picture = false;
    let mut tags = Orientations::default();
    while !rest.is_empty() {
        let len = le(rest.get(4..8).ok_or(BAD)?)? as usize;
        let end = len.checked_add(8).ok_or(BAD)?;
        let payload = rest.get(8..end).ok_or(BAD)?;
        match &rest[..4] {
            b"ANIM" | b"ANMF" => return Err(ANIMATED.into()),
            b"EXIF" => tags.observe(payload),
            b"ICCP" => profile = true,
            b"VP8 " | b"VP8L" => {
                if picture || len == 0 {
                    return Err(BAD.into());
                }
                picture = true;
            }
            _ => (),
        }
        rest = &rest[end..];
        if len % 2 == 1 {
            rest = rest.strip_prefix(&[0]).ok_or(BAD)?;
        }
    }
    if !picture {
        return Err(BAD.into());
    }
    let mut info = std::mem::MaybeUninit::uninit();
    // SAFETY: a successful call initializes WebPBitstreamFeatures. The slice
    // contains only bytes from the checked container and remains borrowed.
    let info = unsafe {
        if wp::WebPGetFeaturesInternal(
            frame.as_ptr(),
            frame.len(),
            info.as_mut_ptr(),
            wp::WEBP_DECODER_ABI_VERSION as i32,
        ) != wp::VP8StatusCode::VP8_STATUS_OK
        {
            return Err(BAD.into());
        }
        info.assume_init()
    };
    if info.has_animation != 0 {
        return Err(ANIMATED.into());
    }
    Ok(Header {
        format: Format::WebP,
        width: info.width as u32,
        height: info.height as u32,
        orientation: tags.finish()?,
        high_depth: false,
        profile,
        alpha_channel: info.has_alpha != 0,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub path: PathBuf,
    pub size: usize,
    pub header: Header,
    pub(crate) hash: [u8; 32],
}
impl Source {
    pub fn inspect(path: &Path, cancel: &AtomicBool) -> Result<Self, String> {
        let _time = span(Phase::Open);
        let path = std::path::absolute(path).map_err(|_| "Check the file path.")?;
        let bytes = store::read_checked(&path, cancel)?;
        check(cancel)?;
        Self::from_data(&path, &bytes)
    }
    pub(crate) fn from_data(path: &Path, bytes: &[u8]) -> Result<Self, String> {
        Ok(Self {
            path: path.to_path_buf(),
            size: bytes.len(),
            header: Header::inspect(bytes)?,
            hash: Sha256::digest(bytes).into(),
        })
    }
    pub fn digest(&self) -> [u8; 32] {
        self.hash
    }
    pub fn unchanged(&self) -> bool {
        store::unchanged(&self.path, self.size, self.hash)
    }
    pub(crate) fn read(&self, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
        let bytes = store::read_checked(&self.path, cancel)?;
        if bytes.len() != self.size || <[u8; 32]>::from(Sha256::digest(&bytes)) != self.hash {
            return Err(CHANGED.into());
        }
        check(cancel)?;
        Ok(bytes)
    }
    pub(crate) fn decode_bytes(&self, bytes: &[u8], cancel: &AtomicBool) -> Result<Photo, String> {
        let _time = span(Phase::Decode);
        let (pixels, format) = Pixels::decode_checked(bytes, cancel)?;
        if pixels.dims() != (self.header.width, self.header.height) || format != self.header.format
        {
            return Err(BAD.into());
        }
        Ok(Photo {
            path: self.path.clone(),
            size: self.size,
            pixels: Arc::new(pixels),
            format,
            hash: self.hash,
            header: self.header,
        })
    }
    pub fn decode(&self, cancel: &AtomicBool) -> Result<Photo, String> {
        let bytes = {
            let _time = span(Phase::Open);
            self.read(cancel)?
        };
        let image = self.decode_bytes(&bytes, cancel)?;
        metrics::release(bytes);
        check(cancel)?;
        Ok(image)
    }
}
