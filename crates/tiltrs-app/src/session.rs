//! Folder session: file list, index, per-file status and edits.
//!
//! This module does not use egui. The texture type is a generic parameter so
//! the unit tests can run without a GUI. All geometry goes through
//! `tiltrs_core`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use tiltrs_core::{
    AspectPreset, CropRect, EditParams, ImageEntry, LoadedImage, Size, crop_fits, fit_crop,
    max_crop, quantize_angle,
};

/// Progress state of one file in the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    /// The user did nothing with the file.
    Untouched,
    /// The user saved the file at least once in this session.
    Edited,
    /// The user pressed Skip.
    Skipped,
}

impl FileStatus {
    /// Short label for the status chip.
    pub fn label(self) -> &'static str {
        match self {
            FileStatus::Untouched => "untouched",
            FileStatus::Edited => "edited",
            FileStatus::Skipped => "skipped",
        }
    }
}

/// The non-destructive edit state of one file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FileEdit {
    /// Parameters that `tiltrs_core::save` receives.
    pub params: EditParams,
    /// The last crop the user made by dragging. `None` means automatic.
    pub desired_crop: Option<CropRect>,
    /// The chosen aspect preset.
    pub aspect: AspectPreset,
    /// True when the preset ratio is inverted (portrait/landscape swap).
    pub swapped: bool,
}

impl FileEdit {
    /// Identity edit for an image of the given upright size.
    pub fn new(upright: Size) -> FileEdit {
        FileEdit {
            params: EditParams::identity(upright),
            desired_crop: None,
            aspect: AspectPreset::Free,
            swapped: false,
        }
    }

    /// The required crop ratio (w/h), or `None` for free-form.
    pub fn ratio(&self, upright: Size) -> Option<f64> {
        self.aspect
            .ratio(self.params.oriented_size(upright), self.swapped)
    }

    /// Set the fine angle, then refit the crop from `desired_crop`.
    pub fn set_angle(&mut self, upright: Size, angle_deg: f64) {
        let angle = quantize_angle(angle_deg);
        let oriented = self.params.oriented_size(upright);
        let ratio = self.ratio(upright);
        self.params.angle_deg = angle;
        self.params.crop = match self.desired_crop {
            None => max_crop(oriented, angle, ratio),
            Some(desired) => fit_crop(oriented, angle, desired, ratio),
        };
    }

    /// Change the fine angle by `delta_deg`.
    pub fn nudge(&mut self, upright: Size, delta_deg: f64) {
        self.set_angle(upright, self.params.angle_deg + delta_deg);
    }

    /// Turn the picture by 90 degrees.
    pub fn quarter_turn(&mut self, clockwise: bool) {
        self.params = self.params.with_quarter_turn(clockwise);
        self.desired_crop = self.desired_crop.map(|d| d.quarter_turned(clockwise));
        if matches!(
            self.aspect,
            AspectPreset::FourThree | AspectPreset::ThreeTwo | AspectPreset::SixteenNine
        ) {
            self.swapped = !self.swapped;
        }
    }

    /// Choose an aspect preset. The crop becomes the largest one that fits.
    pub fn set_aspect(&mut self, upright: Size, preset: AspectPreset) {
        self.aspect = preset;
        self.swapped = false;
        self.refit_max(upright);
    }

    /// Invert the preset ratio. The crop becomes the largest one that fits.
    pub fn toggle_swap(&mut self, upright: Size) {
        self.swapped = !self.swapped;
        self.refit_max(upright);
    }

    fn refit_max(&mut self, upright: Size) {
        self.desired_crop = None;
        let oriented = self.params.oriented_size(upright);
        self.params.crop = max_crop(oriented, self.params.angle_deg, self.ratio(upright));
    }

    /// Back to the identity edit.
    pub fn reset(&mut self, upright: Size) {
        *self = FileEdit::new(upright);
    }
}

/// What the central area shows for the current file.
pub enum ViewState<T> {
    /// A load is pending for this generation.
    Loading { generation: u64 },
    /// The image and its preview texture are ready.
    Ready { image: Arc<LoadedImage>, texture: T },
    /// The load failed with this message.
    Failed(String),
}

/// A folder of images and the user's progress through it.
pub struct Session<T> {
    /// The scanned folder.
    pub dir: PathBuf,
    /// Supported files in natural order.
    pub entries: Vec<ImageEntry>,
    /// Index of the current file.
    pub index: usize,
    /// One status per entry.
    pub status: Vec<FileStatus>,
    /// Unsaved and saved-as-copy edits, kept for the whole session.
    pub edits: HashMap<usize, FileEdit>,
    /// State of the current file.
    pub view: ViewState<T>,
}

impl<T> Session<T> {
    /// New session at the first file. The view is `Failed` until `begin_load`.
    pub fn new(dir: PathBuf, entries: Vec<ImageEntry>) -> Session<T> {
        let status = vec![FileStatus::Untouched; entries.len()];
        Session {
            dir,
            entries,
            index: 0,
            status,
            edits: HashMap::new(),
            view: ViewState::Failed(String::new()),
        }
    }

    /// Number of files.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when the folder holds no files.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The current entry, if any.
    pub fn current_entry(&self) -> Option<&ImageEntry> {
        self.entries.get(self.index)
    }

    /// Counter text, 1-based: `12 / 340`.
    pub fn counter_text(&self) -> String {
        if self.is_empty() {
            "0 / 0".to_string()
        } else {
            format!("{} / {}", self.index + 1, self.len())
        }
    }

    /// Go to `index`, clamped to the valid range. Returns true if the index changed.
    pub fn go_to(&mut self, index: usize) -> bool {
        if self.is_empty() {
            return false;
        }
        let clamped = index.min(self.len() - 1);
        let changed = clamped != self.index;
        self.index = clamped;
        changed
    }

    /// Next file. Stays on the last file. Returns true if the index changed.
    pub fn next(&mut self) -> bool {
        self.go_to(self.index.saturating_add(1))
    }

    /// Previous file. Stays on the first file. Returns true if the index changed.
    pub fn prev(&mut self) -> bool {
        match self.index.checked_sub(1) {
            Some(i) => self.go_to(i),
            None => false,
        }
    }

    /// Status of file `index`.
    pub fn status_of(&self, index: usize) -> FileStatus {
        self.status
            .get(index)
            .copied()
            .unwrap_or(FileStatus::Untouched)
    }

    /// Record a successful save. Replaces `Skipped`.
    pub fn mark_saved(&mut self, index: usize) {
        if let Some(s) = self.status.get_mut(index) {
            *s = FileStatus::Edited;
        }
    }

    /// Record Skip. Never downgrades `Edited`.
    pub fn mark_skipped(&mut self, index: usize) {
        if let Some(s) = self.status.get_mut(index)
            && *s != FileStatus::Edited
        {
            *s = FileStatus::Skipped;
        }
    }

    /// Index of the file at `path`, if this folder holds it.
    pub fn position(&self, path: &Path) -> Option<usize> {
        self.entries.iter().position(|e| e.path == path)
    }

    /// Wait for a load of the current file. `generation` must be unique across
    /// all sessions, or a late result from another folder could match.
    pub fn begin_load(&mut self, generation: u64) {
        self.view = ViewState::Loading { generation };
    }

    /// True when a result with this generation is still wanted: the view
    /// waits for exactly this load.
    pub fn is_current(&self, generation: u64) -> bool {
        matches!(self.view, ViewState::Loading { generation: g } if g == generation)
    }

    /// Apply a load result. A stale generation is dropped and returns false.
    /// A ready image gets an identity edit if the file has none yet.
    pub fn finish_load(
        &mut self,
        generation: u64,
        result: Result<(Arc<LoadedImage>, T), String>,
    ) -> bool {
        if !self.is_current(generation) {
            return false;
        }
        match result {
            Ok((image, texture)) => {
                let size = image.size();
                let edit = self
                    .edits
                    .entry(self.index)
                    .or_insert_with(|| FileEdit::new(size));
                // The file can change on disk between two visits.
                let p = &edit.params;
                if !crop_fits(p.oriented_size(size), p.angle_deg, &p.crop) {
                    edit.reset(size);
                }
                self.view = ViewState::Ready { image, texture };
            }
            Err(message) => self.view = ViewState::Failed(message),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiltrs_core::Format;

    fn entries(n: usize) -> Vec<ImageEntry> {
        (0..n)
            .map(|i| ImageEntry {
                path: PathBuf::from(format!("/d/img{i}.jpg")),
                file_name: format!("img{i}.jpg"),
                format: Format::Jpeg,
            })
            .collect()
    }

    fn session(n: usize) -> Session<()> {
        Session::new(PathBuf::from("/d"), entries(n))
    }

    fn edit_with_angle(angle: f64) -> FileEdit {
        FileEdit {
            params: EditParams {
                quarter_turns: 0,
                angle_deg: angle,
                crop: CropRect {
                    cx: 0.0,
                    cy: 0.0,
                    w: 10.0,
                    h: 10.0,
                },
            },
            desired_crop: None,
            aspect: AspectPreset::Free,
            swapped: false,
        }
    }

    #[test]
    fn navigation_clamps_at_both_ends() {
        let mut s = session(3);
        assert!(!s.prev());
        assert_eq!(s.index, 0);
        assert!(s.next());
        assert!(s.next());
        assert_eq!(s.index, 2);
        assert!(!s.next());
        assert_eq!(s.index, 2);
        assert!(s.prev());
        assert_eq!(s.index, 1);
        assert!(!s.go_to(1));
        assert!(s.go_to(99));
        assert_eq!(s.index, 2);
    }

    #[test]
    fn navigation_on_empty_session_is_a_no_op() {
        let mut s = session(0);
        assert!(!s.next());
        assert!(!s.prev());
        assert!(!s.go_to(5));
        assert_eq!(s.counter_text(), "0 / 0");
    }

    #[test]
    fn counter_text_is_one_based() {
        let mut s = session(340);
        assert_eq!(s.counter_text(), "1 / 340");
        s.go_to(11);
        assert_eq!(s.counter_text(), "12 / 340");
    }

    #[test]
    fn skip_then_save_gives_edited() {
        let mut s = session(2);
        assert_eq!(s.status_of(0), FileStatus::Untouched);
        s.mark_skipped(0);
        assert_eq!(s.status_of(0), FileStatus::Skipped);
        s.mark_saved(0);
        assert_eq!(s.status_of(0), FileStatus::Edited);
    }

    #[test]
    fn skip_never_downgrades_edited() {
        let mut s = session(2);
        s.mark_saved(1);
        s.mark_skipped(1);
        assert_eq!(s.status_of(1), FileStatus::Edited);
    }

    #[test]
    fn edits_persist_when_navigating_away_and_back() {
        let mut s = session(3);
        s.edits.insert(0, edit_with_angle(2.5));
        s.next();
        s.next();
        s.prev();
        s.prev();
        assert_eq!(s.edits.get(&0).map(|e| e.params.angle_deg), Some(2.5));
        assert!(!s.edits.contains_key(&1));
    }

    #[test]
    fn stale_generation_results_are_dropped() {
        let mut s = session(2);
        let (g1, g2) = (1, 2);
        s.begin_load(g1);
        s.begin_load(g2);
        assert!(!s.finish_load(g1, Err("old".into())));
        assert!(matches!(s.view, ViewState::Loading { generation } if generation == g2));
        assert!(s.finish_load(g2, Err("new".into())));
        assert!(matches!(&s.view, ViewState::Failed(m) if m == "new"));
        assert!(!s.finish_load(g2 + 1, Err("future".into())));
        assert!(!s.finish_load(g2, Err("again".into())));
    }
}
