//! Facts about a source file that decide whether a save would lose data.

use std::fs::Metadata;
use std::os::unix::fs::MetadataExt;

use crate::exif::Tiff;
use crate::format::Format;

/// Identity of a file on disk at the time it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fingerprint {
    dev: u64,
    ino: u64,
    len: u64,
    mtime: i64,
    mtime_nsec: i64,
}

impl Fingerprint {
    pub(crate) fn of(m: &Metadata) -> Self {
        Fingerprint {
            dev: m.dev(),
            ino: m.ino(),
            len: m.size(),
            mtime: m.mtime(),
            mtime_nsec: m.mtime_nsec(),
        }
    }
}

/// What the raw bytes of a file say, beyond what the decoder reports.
#[derive(Debug, Default)]
pub(crate) struct Inspection {
    /// Why the file must not be overwritten, if it must not.
    pub(crate) overwrite_block: Option<&'static str>,
    /// The file has metadata that the decoder does not return.
    pub(crate) hidden_metadata: bool,
    /// The file has a GPS tag that the decoder does not return.
    pub(crate) gps: bool,
    /// ICC profile that the decoder does not return.
    pub(crate) icc: Option<Vec<u8>>,
}

const MULTIPLE: &str = "it contains more than one image, and only the first would be kept";
const CMYK: &str = "its CMYK colours would be converted to RGB";
const TRUNCATED: &str = "the file is incomplete";
const UNKNOWN_TIFF: &str = "its TIFF structure cannot be checked";

/// Inspect the bytes of a file that decoded as `format`.
pub(crate) fn inspect(format: Format, data: &[u8]) -> Inspection {
    let block = |overwrite_block| Inspection {
        overwrite_block,
        ..Inspection::default()
    };
    match format {
        Format::Jpeg => block(jpeg_block(data)),
        Format::Png => block(png_is_animated(data).then_some(MULTIPLE)),
        Format::WebP => block(webp_is_animated(data).then_some(MULTIPLE)),
        Format::Tiff => inspect_tiff(data).unwrap_or_else(|| block(Some(UNKNOWN_TIFF))),
        Format::Bmp => Inspection::default(),
    }
}

/// Walk the JPEG segments up to the first scan, then look for the end marker.
fn jpeg_block(data: &[u8]) -> Option<&'static str> {
    let mut at = 2;
    loop {
        match data.get(at..at + 2) {
            Some([0xFF, 0xFF]) => at += 1, // fill byte
            Some([0xFF, 0xDA]) => {
                // Entropy-coded data escapes 0xFF, so this pair is the end marker.
                let complete = data[at..].windows(2).any(|w| w == [0xFF, 0xD9]);
                return (!complete).then_some(TRUNCATED);
            }
            Some([0xFF, marker]) => {
                // SOF0..SOF15 without DHT, JPG and DAC; byte 9 is the component count.
                let sof = matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC);
                if sof && data.get(at + 9) == Some(&4) {
                    return Some(CMYK);
                }
                let Some(&[hi, lo]) = data.get(at + 2..at + 4) else {
                    return Some(TRUNCATED);
                };
                at += 2 + usize::from(u16::from_be_bytes([hi, lo])).max(2);
            }
            _ => return Some(TRUNCATED),
        }
    }
}

fn png_is_animated(data: &[u8]) -> bool {
    let mut at = 8usize;
    while let Some(&[a, b, c, d, ref kind @ ..]) = data.get(at..at.saturating_add(8)) {
        match kind {
            b"acTL" => return true,
            b"IDAT" | b"IEND" => return false,
            _ => {}
        }
        let len = u32::from_be_bytes([a, b, c, d]) as usize;
        at = at.saturating_add(len).saturating_add(12);
    }
    false
}

fn webp_is_animated(data: &[u8]) -> bool {
    data.get(12..16) == Some(b"VP8X") && data.get(20).is_some_and(|flags| flags & 0x02 != 0)
}

fn inspect_tiff(data: &[u8]) -> Option<Inspection> {
    const PHOTOMETRIC: u16 = 262;
    const SUB_IFDS: u16 = 330;
    const ICC: u16 = 34675;
    const GPS_IFD: u16 = 34853;
    /// Make, Model, XMP, IPTC, Exif IFD and GPS IFD.
    const METADATA: [u16; 6] = [271, 272, 700, 33723, 34665, GPS_IFD];

    let t = Tiff::new(data)?;
    let (entries, next_at) = t.ifd(t.u32_at(4)? as usize)?;
    let mut out = Inspection::default();
    if t.u32_at(next_at)? != 0 || entries.iter().any(|e| e.tag == SUB_IFDS) {
        out.overwrite_block = Some(MULTIPLE);
    }
    for e in &entries {
        match e.tag {
            PHOTOMETRIC if t.scalar(e) == Some(5) => out.overwrite_block = Some(CMYK),
            ICC if e.count > 4 => {
                let at = t.u32_at(e.at + 8)? as usize;
                out.icc = at
                    .checked_add(e.count as usize)
                    .and_then(|end| data.get(at..end))
                    .map(<[u8]>::to_vec);
            }
            tag if METADATA.contains(&tag) => {
                out.hidden_metadata = true;
                out.gps |= tag == GPS_IFD;
            }
            _ => {}
        }
    }
    Some(out)
}

/// True when `icc` describes pixels of the given kind.
pub(crate) fn icc_matches(icc: &[u8], has_color: bool) -> bool {
    icc.get(16..20) == Some(if has_color { b"RGB " } else { b"GRAY" })
}
