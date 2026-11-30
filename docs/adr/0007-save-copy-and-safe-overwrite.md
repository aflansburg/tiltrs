# 0007. Save copy and safe overwrite

Status: Accepted
Date: 2026-11-29

## Context

The app edits user photos. A save must not destroy data. A failed write must not damage a file.

## Decision

- The default action is `Save copy (S)`. It writes `<source dir>/edited/<source file name>`. The app creates `edited/` when it is absent.
- `Overwrite… (⇧S)` replaces the source file. It shows a confirmation modal: "Overwrite original?", with a checkbox "Don't ask again this session". Cancel is Esc and Overwrite is Enter. The opt-out lives in memory for the session only (`skip_overwrite_confirm`).
- Both modes write to a temporary file in the destination directory (prefix `.tiltrs-`), encode through a `BufWriter`, flush, `sync_all()`, copy the source permissions, then `persist` (a `rename(2)`, atomic on one filesystem). On error the destination does not change and the temp file is removed.
- Identity shortcut: if the edit is an identity and the source orientation is 1, Save copy byte-copies the file and Overwrite does nothing. This avoids JPEG generation loss.

## Consequences

- `scan_dir` ignores names that start with `.` and sub-directories, so it never lists `edited/` or temp files.
- After an Overwrite, the app removes the stored edit for that file and reloads it if it is on screen.
- On a save error the app shows an error toast for 8 s. The status does not change.

## Update 2026-11-30: refuse an unsafe overwrite

- `save` returns `SaveRefused` for an overwrite if the source changed after `load`. It does the same for a read-only, incomplete, CMYK or multi-image source.
- A copy never replaces a file. If the name is taken, the copy gets a number, such as `photo-1.jpg`.
- The identity shortcut does not apply to a file that may hold GPS data. See ADR 0008.
- The app does not load a file while the overwrite of that file is pending.
- The confirmation dialog is bound to the file path. One key press cannot open and confirm it.
- At most 8 saves can wait. A window close waits for them.
