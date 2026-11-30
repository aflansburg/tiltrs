//! Private EXIF blob helpers.
//!
//! The blob is a raw TIFF structure (no `Exif\0\0` prefix). Every read is
//! bounds-checked. Nothing here panics. A blob without a readable IFD0 is dropped.

use crate::geometry::Size;

const TAG_EXIF_IFD: u16 = 0x8769;
const TAG_GPS_IFD: u16 = 0x8825;
const TAG_PIXEL_X: u16 = 0xA002;
const TAG_PIXEL_Y: u16 = 0xA003;
const TAG_THUMB_OFFSET: u16 = 0x0201;
const TAG_THUMB_LENGTH: u16 = 0x0202;
const TAG_STRIP_OFFSET: u16 = 0x0111;
const TAG_STRIP_LENGTH: u16 = 0x0117;
const TYPE_SHORT: u16 = 3;
const TYPE_LONG: u16 = 4;
const TYPE_IFD: u16 = 13;
const EXIF_PREFIX: &[u8] = b"Exif\0\0";

/// Largest EXIF payload that fits in one JPEG APP1 segment.
pub(crate) const JPEG_MAX_EXIF: usize = 65_527;

/// Remove a leading `Exif\0\0` prefix, if present.
pub(crate) fn strip_prefix(blob: Vec<u8>) -> Vec<u8> {
    match blob.strip_prefix(EXIF_PREFIX) {
        Some(rest) => rest.to_vec(),
        None => blob,
    }
}

/// A byte patch: write `bytes` at `offset`.
struct Patch {
    offset: usize,
    bytes: Vec<u8>,
}

/// Bounds-checked reader over a TIFF blob.
pub(crate) struct Tiff<'a> {
    data: &'a [u8],
    little: bool,
}

/// One 12-byte IFD entry.
pub(crate) struct Entry {
    /// Offset of the entry in the blob.
    pub(crate) at: usize,
    pub(crate) tag: u16,
    kind: u16,
    pub(crate) count: u32,
}

impl<'a> Tiff<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Option<Self> {
        let little = match data.get(0..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let t = Tiff { data, little };
        (t.u16_at(2)? == 42).then_some(t)
    }

    fn u16_at(&self, at: usize) -> Option<u16> {
        let b: [u8; 2] = self.data.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if self.little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }

    pub(crate) fn u32_at(&self, at: usize) -> Option<u32> {
        let b: [u8; 4] = self.data.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if self.little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }

    fn put_u16(&self, v: u16) -> Vec<u8> {
        if self.little {
            v.to_le_bytes().to_vec()
        } else {
            v.to_be_bytes().to_vec()
        }
    }

    fn put_u32(&self, v: u32) -> Vec<u8> {
        if self.little {
            v.to_le_bytes().to_vec()
        } else {
            v.to_be_bytes().to_vec()
        }
    }

    /// Entries of the IFD at `ifd` and the offset of its next-IFD field.
    pub(crate) fn ifd(&self, ifd: usize) -> Option<(Vec<Entry>, usize)> {
        let n = self.u16_at(ifd)? as usize;
        let first = ifd.checked_add(2)?;
        let next_at = first.checked_add(n.checked_mul(12)?)?;
        // The next-IFD field must be inside the blob.
        self.data.get(next_at..next_at.checked_add(4)?)?;
        let mut entries = Vec::with_capacity(n);
        for i in 0..n {
            let at = first + i * 12;
            entries.push(Entry {
                at,
                tag: self.u16_at(at)?,
                kind: self.u16_at(at + 2)?,
                count: self.u32_at(at + 4)?,
            });
        }
        Some((entries, next_at))
    }

    /// Value of a SHORT, LONG or IFD entry with count 1.
    pub(crate) fn scalar(&self, e: &Entry) -> Option<u32> {
        if e.count != 1 {
            return None;
        }
        match e.kind {
            TYPE_SHORT => self.u16_at(e.at + 8).map(u32::from),
            TYPE_LONG | TYPE_IFD => self.u32_at(e.at + 8),
            _ => None,
        }
    }
}

/// Build the patches for `save`. `None` means that IFD0 is not readable.
fn plan(blob: &[u8], size: Size) -> Option<Vec<Patch>> {
    let t = Tiff::new(blob)?;
    let (entries0, next0_at) = t.ifd(t.u32_at(4)? as usize)?;
    let mut patches = Vec::new();
    // The two steps are independent: damage in one part must not protect the other.
    plan_dimensions(&t, &entries0, size, &mut patches);
    plan_thumbnail(&t, next0_at, &mut patches);
    Some(patches)
}

/// Set the pixel dimensions in the Exif IFD.
fn plan_dimensions(t: &Tiff, entries0: &[Entry], size: Size, patches: &mut Vec<Patch>) {
    let Some((exif_entries, _)) = entries0
        .iter()
        .find(|e| e.tag == TAG_EXIF_IFD)
        .and_then(|e| t.scalar(e))
        .and_then(|at| t.ifd(at as usize))
    else {
        return;
    };
    for e in &exif_entries {
        let value = match e.tag {
            TAG_PIXEL_X => size.width,
            TAG_PIXEL_Y => size.height,
            _ => continue,
        };
        if e.count != 1 {
            continue;
        }
        match e.kind {
            TYPE_SHORT if value <= u32::from(u16::MAX) => {
                let mut bytes = t.put_u16(value as u16);
                bytes.extend_from_slice(&[0, 0]);
                patches.push(Patch {
                    offset: e.at + 8,
                    bytes,
                });
            }
            TYPE_SHORT | TYPE_LONG => {
                let mut bytes = t.put_u16(TYPE_LONG);
                bytes.extend_from_slice(&t.put_u32(1));
                bytes.extend_from_slice(&t.put_u32(value));
                patches.push(Patch {
                    offset: e.at + 2,
                    bytes,
                });
            }
            _ => {}
        }
    }
}

/// Cut the IFD0 -> IFD1 link and zero the thumbnail data.
fn plan_thumbnail(t: &Tiff, next0_at: usize, patches: &mut Vec<Patch>) {
    let Some(ifd1) = t.u32_at(next0_at).filter(|&at| at != 0) else {
        return;
    };
    if let Some((entries1, _)) = t.ifd(ifd1 as usize) {
        let find = |tag| {
            entries1
                .iter()
                .find(|e| e.tag == tag)
                .and_then(|e| t.scalar(e))
        };
        for (offset_tag, length_tag) in [
            (TAG_THUMB_OFFSET, TAG_THUMB_LENGTH),
            (TAG_STRIP_OFFSET, TAG_STRIP_LENGTH),
        ] {
            if let (Some(off), Some(len)) = (find(offset_tag), find(length_tag)) {
                let off = off as usize;
                let end = off.saturating_add(len as usize).min(t.data.len());
                patches.push(Patch {
                    offset: off,
                    bytes: vec![0; end.saturating_sub(off)],
                });
            }
        }
    }
    patches.push(Patch {
        offset: next0_at,
        bytes: vec![0; 4],
    });
}

/// Remove the GPS IFD: zero its data and delete its entry from IFD0.
fn remove_gps(blob: &mut [u8]) -> Option<()> {
    let t = Tiff::new(blob)?;
    let ifd0 = t.u32_at(4)? as usize;
    let (entries0, next0_at) = t.ifd(ifd0)?;
    let mut zero = Vec::new();
    let mut table = Vec::new();
    let mut kept = 0u16;
    for e in &entries0 {
        if e.tag != TAG_GPS_IFD {
            kept += 1;
            table.extend_from_slice(blob.get(e.at..e.at + 12)?);
            continue;
        }
        let Some(gps) = t.scalar(e).map(|at| at as usize) else {
            continue;
        };
        let Some((entries, next_at)) = t.ifd(gps) else {
            continue;
        };
        zero.push(gps..next_at + 4);
        for e in &entries {
            let len = type_size(e.kind).saturating_mul(e.count as usize);
            if len > 4 {
                let from = t.u32_at(e.at + 8)? as usize;
                zero.push(from..from.saturating_add(len));
            }
        }
    }
    if usize::from(kept) == entries0.len() {
        return Some(());
    }
    // The table of IFD0, without the GPS entry, then the next-IFD link.
    let mut ifd = t.put_u16(kept);
    ifd.extend_from_slice(&table);
    ifd.extend_from_slice(blob.get(next0_at..next0_at + 4)?);
    ifd.resize(next0_at + 4 - ifd0, 0);
    for range in zero {
        let end = range.end.min(blob.len());
        if let Some(bytes) = blob.get_mut(range.start..end) {
            bytes.fill(0);
        }
    }
    blob.get_mut(ifd0..ifd0 + ifd.len())?.copy_from_slice(&ifd);
    Some(())
}

/// Size in bytes of one value of a TIFF type.
fn type_size(kind: u16) -> usize {
    match kind {
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 => 8,
        _ => 1,
    }
}

/// True when IFD0 links to a GPS IFD, or when the blob is not readable.
pub(crate) fn may_have_gps(blob: &[u8]) -> bool {
    let entries = Tiff::new(blob)
        .and_then(|t| t.ifd(t.u32_at(4)? as usize))
        .map(|(entries, _)| entries);
    entries.is_none_or(|e| e.iter().any(|e| e.tag == TAG_GPS_IFD))
}

/// Prepare a blob for saving a picture of `size`.
///
/// Patches `PixelXDimension` and `PixelYDimension`, zero-fills the embedded
/// thumbnail, cuts the IFD0 link to it and removes the GPS data. Returns `None`
/// for a blob without a readable IFD0, because it could hold a location.
pub(crate) fn sanitise_for_save(blob: &[u8], size: Size) -> Option<Vec<u8>> {
    let patches = plan(blob, size)?;
    let mut out = blob.to_vec();
    for p in patches {
        if let Some(dst) = p
            .offset
            .checked_add(p.bytes.len())
            .and_then(|end| out.get_mut(p.offset..end))
        {
            dst.copy_from_slice(&p.bytes);
        }
    }
    remove_gps(&mut out)?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARKER: [u8; 16] = [0xAB; 16];

    /// Test blob builder. `little` selects the byte order; `short_dims`
    /// stores the pixel dimensions as SHORT instead of LONG.
    fn blob(little: bool, short_dims: bool) -> Vec<u8> {
        let u16b = |v: u16| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let u32b = |v: u32| {
            if little {
                v.to_le_bytes()
            } else {
                v.to_be_bytes()
            }
        };
        let entry = |tag: u16, kind: u16, count: u32, value: [u8; 4]| {
            let mut e = Vec::new();
            e.extend_from_slice(&u16b(tag));
            e.extend_from_slice(&u16b(kind));
            e.extend_from_slice(&u32b(count));
            e.extend_from_slice(&value);
            e
        };
        let ifd0_at = 8u32;
        let exif_at = ifd0_at + 2 + 2 * 12 + 4;
        let ifd1_at = exif_at + 2 + 2 * 12 + 4;
        let thumb_at = ifd1_at + 2 + 2 * 12 + 4;
        let mut b = Vec::new();
        b.extend_from_slice(if little { b"II" } else { b"MM" });
        b.extend_from_slice(&u16b(42));
        b.extend_from_slice(&u32b(ifd0_at));
        b.extend_from_slice(&u16b(2));
        let mut v = [0u8; 4];
        v[..2].copy_from_slice(&u16b(1));
        b.extend(entry(0x0112, TYPE_SHORT, 1, v));
        b.extend(entry(0x8769, TYPE_LONG, 1, u32b(exif_at)));
        b.extend_from_slice(&u32b(ifd1_at));
        b.extend_from_slice(&u16b(2));
        for (tag, val) in [(TAG_PIXEL_X, 999u32), (TAG_PIXEL_Y, 888)] {
            if short_dims {
                let mut v = [0u8; 4];
                v[..2].copy_from_slice(&u16b(val as u16));
                b.extend(entry(tag, TYPE_SHORT, 1, v));
            } else {
                b.extend(entry(tag, TYPE_LONG, 1, u32b(val)));
            }
        }
        b.extend_from_slice(&u32b(0));
        b.extend_from_slice(&u16b(2));
        b.extend(entry(TAG_THUMB_OFFSET, TYPE_LONG, 1, u32b(thumb_at)));
        b.extend(entry(TAG_THUMB_LENGTH, TYPE_LONG, 1, u32b(16)));
        b.extend_from_slice(&u32b(0));
        b.extend_from_slice(&MARKER);
        b
    }

    fn has_marker(b: &[u8]) -> bool {
        b.windows(16).any(|w| w == MARKER)
    }

    #[test]
    fn patches_dimensions_and_thumbnail() {
        for little in [true, false] {
            for short in [true, false] {
                let src = blob(little, short);
                assert!(has_marker(&src));
                let out = sanitise_for_save(&src, Size::new(70_000, 12)).unwrap();
                assert_eq!(out.len(), src.len());
                assert!(!has_marker(&out), "little {little} short {short}");
                let t = Tiff::new(&out).unwrap();
                let (e0, next0) = t.ifd(8).unwrap();
                assert_eq!(t.u32_at(next0), Some(0));
                let exif_at = t
                    .scalar(e0.iter().find(|e| e.tag == TAG_EXIF_IFD).unwrap())
                    .unwrap();
                let (ee, _) = t.ifd(exif_at as usize).unwrap();
                let x = ee.iter().find(|e| e.tag == TAG_PIXEL_X).unwrap();
                let y = ee.iter().find(|e| e.tag == TAG_PIXEL_Y).unwrap();
                // 70 000 does not fit a SHORT, so the entry becomes a LONG.
                assert_eq!(t.scalar(x), Some(70_000));
                assert_eq!(t.scalar(y), Some(12));
                // Orientation is not touched.
                assert_eq!(t.scalar(&e0[0]), Some(1));
            }
        }
    }

    #[test]
    fn short_stays_short_when_it_fits() {
        let out = sanitise_for_save(&blob(true, true), Size::new(640, 480)).unwrap();
        let t = Tiff::new(&out).unwrap();
        let (e0, _) = t.ifd(8).unwrap();
        let exif_at = t.scalar(&e0[1]).unwrap() as usize;
        let (ee, _) = t.ifd(exif_at).unwrap();
        assert_eq!(ee[0].kind, TYPE_SHORT);
        assert_eq!(t.scalar(&ee[0]), Some(640));
        assert_eq!(t.scalar(&ee[1]), Some(480));
    }

    #[test]
    fn malformed_blobs_are_dropped() {
        let full = blob(true, false);
        // Cut inside the header and inside the IFD0 table.
        for cut in [0, 1, 7, 8, 9, 20, 34] {
            let part = &full[..cut];
            assert_eq!(sanitise_for_save(part, Size::new(1, 1)), None, "cut {cut}");
        }
        let mut bad_magic = full.clone();
        bad_magic[2] = 43;
        assert_eq!(sanitise_for_save(&bad_magic, Size::new(1, 1)), None);
        let mut far = full.clone();
        far[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(sanitise_for_save(&far, Size::new(1, 1)), None);
        assert_eq!(sanitise_for_save(&[], Size::new(1, 1)), None);
    }

    #[test]
    fn damaged_parts_do_not_protect_the_thumbnail() {
        let full = blob(true, false);
        let mut exif_as_ifd_type = full.clone();
        exif_as_ifd_type[24] = TYPE_IFD as u8;
        let mut broken_exif = full.clone();
        broken_exif[30..34].copy_from_slice(&u32::MAX.to_le_bytes());
        let mut long_thumb = full.clone();
        let at = full.len() - 16 - 4 - 4;
        long_thumb[at..at + 4].copy_from_slice(&9999u32.to_le_bytes());
        for (name, b) in [
            ("exif pointer of type IFD", exif_as_ifd_type),
            ("broken exif pointer", broken_exif),
            ("thumbnail past the end", long_thumb),
            ("IFD1 cut off", full[..full.len() - 17].to_vec()),
        ] {
            let out = sanitise_for_save(&b, Size::new(1, 1)).unwrap();
            assert!(!has_marker(&out), "{name}");
            assert_eq!(out[34..38], [0; 4], "{name}");
        }
    }

    #[test]
    fn random_and_truncated_blobs_never_panic() {
        let mut state = 12345u64;
        let mut next = move || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u32
        };
        let seed = blob(true, false);
        for round in 0..1000 {
            let mut b: Vec<u8> = match round % 3 {
                0 => (0..(next() % 200)).map(|_| next() as u8).collect(),
                1 => seed[..(next() as usize % (seed.len() + 1))].to_vec(),
                _ => {
                    let mut s = seed.clone();
                    for _ in 0..(1 + next() % 6) {
                        let i = next() as usize % s.len();
                        s[i] = next() as u8;
                    }
                    s
                }
            };
            let len = b.len();
            if let Some(out) = sanitise_for_save(&b, Size::new(next(), next())) {
                assert_eq!(out.len(), len);
                assert!(!may_have_gps(&out));
            }
            // The orientation reset in `load` must not panic either.
            let _ = image::metadata::Orientation::remove_from_exif_chunk(&mut b);
        }
    }

    #[test]
    fn gps_is_removed_and_other_entries_stay() {
        const COORDS: [u8; 24] = [0xCD; 24];
        let mut b = Vec::new();
        b.extend_from_slice(b"II*\0\x08\0\0\0");
        let entry = |tag: u16, kind: u16, count: u32, value: u32| {
            let mut e = tag.to_le_bytes().to_vec();
            e.extend(kind.to_le_bytes());
            e.extend(count.to_le_bytes());
            e.extend(value.to_le_bytes());
            e
        };
        // IFD0 at 8 (3 entries), GPS IFD at 50 (1 entry), coordinates at 68.
        b.extend(3u16.to_le_bytes());
        b.extend(entry(0x0112, TYPE_SHORT, 1, 1));
        b.extend(entry(TAG_GPS_IFD, TYPE_LONG, 1, 50));
        b.extend(entry(0x9999, TYPE_LONG, 1, 7));
        b.extend([0; 4]);
        b.extend(1u16.to_le_bytes());
        b.extend(entry(2, 5, 3, 68));
        b.extend([0; 4]);
        b.extend(COORDS);
        assert!(may_have_gps(&b));

        let out = sanitise_for_save(&b, Size::new(1, 1)).unwrap();
        assert!(!may_have_gps(&out));
        assert!(!out.contains(&0xCD));
        let t = Tiff::new(&out).unwrap();
        let (entries, next_at) = t.ifd(8).unwrap();
        let tags: Vec<_> = entries.iter().map(|e| e.tag).collect();
        assert_eq!(tags, [0x0112, 0x9999]);
        assert_eq!(t.scalar(&entries[1]), Some(7));
        assert_eq!(t.u32_at(next_at), Some(0));
    }

    #[test]
    fn prefix_is_stripped() {
        assert_eq!(strip_prefix(b"Exif\0\0II".to_vec()), b"II");
        assert_eq!(strip_prefix(b"II*".to_vec()), b"II*");
        assert_eq!(strip_prefix(Vec::new()), Vec::<u8>::new());
    }
}
