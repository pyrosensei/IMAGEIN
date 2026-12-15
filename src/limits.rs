//! All limits are exclusive, decimal and expressed as integer bytes internally.
use crate::Format;
pub(crate) const INPUT_MAX: usize = 64 * 1024 * 1024;
// Independent inclusive resource guard. A full 32 MP RGBA PNG with
// incompressible pixels still fits. This is never a codec rate target.
pub(crate) const ENCODED_MAX: usize = 128 * 1024 * 1024;
pub(crate) const OUTPUT_ERROR: &str =
    "The encoded image exceeds the 128 MiB output resource limit.";
pub(crate) const OUTPUT_CEILING_MAX: usize = 100_000_000;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Kb,
    Mb,
}
pub const INVALID: &str = "Enter a size from 1 KB to 100 MB, such as 137 KB or 1.5 MB.";
pub fn parse_limit(text: &str, unit: Unit) -> Result<usize, String> {
    let text = text.trim();
    let end = text
        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .len();
    let unit = match text[end..].to_ascii_lowercase().as_str() {
        "" => unit,
        "kb" => Unit::Kb,
        "mb" => Unit::Mb,
        _ => return Err(INVALID.into()),
    };
    let n = text[..end].trim_end();
    let (whole, fraction) = match n.split_once('.') {
        Some((_, "")) => return Err(INVALID.into()),
        Some(v) => v,
        None => (n, ""),
    };
    let places: usize = match unit {
        Unit::Kb => 3,
        Unit::Mb => 6,
    };
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|c| c.is_ascii_digit())
        || fraction.len() > places
    {
        return Err(INVALID.into());
    }
    let mut bytes = 0usize;
    for c in whole
        .bytes()
        .chain(fraction.bytes())
        .chain(std::iter::repeat_n(b'0', places - fraction.len()))
    {
        bytes = bytes
            .checked_mul(10)
            .and_then(|v| v.checked_add(usize::from(c - b'0')))
            .ok_or(INVALID)?;
    }
    if !(1_000..=OUTPUT_CEILING_MAX).contains(&bytes) {
        return Err(INVALID.into());
    }
    Ok(bytes)
}
pub fn display_limit(bytes: usize, unit: Unit) -> String {
    let (factor, digits) = match unit {
        Unit::Kb => (1000, 3),
        Unit::Mb => (1_000_000, 6),
    };
    let rem = bytes % factor;
    let main = bytes / factor;
    if rem == 0 {
        main.to_string()
    } else {
        format!("{main}.{rem:0digits$}")
            .trim_end_matches('0')
            .to_string()
    }
}
pub fn filename_limit(bytes: usize) -> String {
    let (u, suffix) = if bytes >= 1_000_000 {
        (Unit::Mb, "MB")
    } else {
        (Unit::Kb, "KB")
    };
    format!("{}{suffix}", display_limit(bytes, u))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// Ignored when uncapped. Use byte_target() for mode-aware decisions.
    pub ceiling: usize,
    pub uncapped: bool,
    pub format: Option<Format>,
    /// A fixed codec setting is also an explicit request to re-encode.
    pub quality: Option<u8>,
    pub max_width: Option<u32>,
    pub max_height: Option<u32>,
    pub keep: bool,
    pub fresh: bool,
    pub white: bool,
    /// PNG defaults to full dimensions, unless explicit pixel bounds were set.
    pub shrink_png: bool,
}
impl Default for Request {
    fn default() -> Self {
        Self {
            ceiling: 200_000,
            uncapped: false,
            format: None,
            quality: None,
            max_width: None,
            max_height: None,
            keep: false,
            fresh: false,
            white: false,
            shrink_png: false,
        }
    }
}
impl Request {
    pub fn byte_target(self) -> Option<usize> {
        (!self.uncapped).then_some(self.ceiling)
    }

    pub(crate) fn accepts(self, len: usize) -> bool {
        len != 0 && len <= ENCODED_MAX && self.byte_target().is_none_or(|n| len < n)
    }

    pub fn bounds(self, w: u32, h: u32) -> Result<(u32, u32), String> {
        if self
            .byte_target()
            .is_some_and(|n| !(1_000..=OUTPUT_CEILING_MAX).contains(&n))
        {
            return Err(INVALID.into());
        }
        if self.quality.is_some_and(|q| !(1..=100).contains(&q)) {
            return Err("Use a codec setting from 1 to 100.".into());
        }
        if self.quality.is_some() && self.format == Some(Format::Png) {
            return Err("PNG has no JPEG quality setting. Choose Auto quality.".into());
        }
        let mw = self.max_width.unwrap_or(w).min(w);
        let mh = self.max_height.unwrap_or(h).min(h);
        if mw == 0 || mh == 0 {
            return Err("Pixel bounds must be positive whole numbers.".into());
        }
        if self.keep && (mw < w || mh < h) {
            return Err("The pixel bounds conflict with Keep original dimensions.".into());
        }
        let edge = if u64::from(mw) * u64::from(h) <= u64::from(mh) * u64::from(w) {
            (mw, ((h * mw + w / 2) / w).max(1))
        } else {
            (((w * mh + h / 2) / h).max(1), mh)
        };
        Ok(edge)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decimal_units() {
        for (s, n) in [
            ("137", 137000),
            ("200 KB", 200000),
            (" 1.5 mB ", 1500000),
            ("2.001KB", 2001),
            ("0.001001 MB", 1001),
            ("100 MB", 100000000),
        ] {
            assert_eq!(parse_limit(s, Unit::Kb).unwrap(), n);
            for u in [Unit::Kb, Unit::Mb] {
                assert_eq!(parse_limit(&display_limit(n, u), u).unwrap(), n);
            }
        }
        assert_eq!(parse_limit("1.5", Unit::Mb).unwrap(), 1500000);
        for s in [
            "",
            "1 2",
            "foo",
            "0",
            "-1",
            "+10",
            "1e9",
            "1.0.0",
            "1.1234KB",
            "1.0000002 MB",
            "1 KB MB",
            "1. MB",
            "137KB!",
            "100.000001 MB",
            "18446744073709551617000",
            "2\nMB more",
        ] {
            assert!(parse_limit(s, Unit::Kb).is_err(), "{s}")
        }
    }
    #[test]
    fn aspect_and_conflict() {
        let mut r = Request {
            max_width: Some(600),
            max_height: Some(300),
            ..Default::default()
        };
        assert_eq!(r.bounds(1200, 900).unwrap(), (400, 300));
        assert_eq!(r.bounds(1, 480).unwrap(), (1, 300));
        assert_eq!(r.bounds(30, 10).unwrap(), (30, 10));
        r.keep = true;
        assert!(r.bounds(1920, 1080).is_err());
    }
}
