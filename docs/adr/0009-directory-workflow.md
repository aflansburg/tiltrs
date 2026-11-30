# 0009. Directory workflow

Status: Accepted
Date: 2026-11-29

## Context

The user edits a batch of images in one folder.

## Decision

- `Open Folder…` (⌘O) uses `rfd::FileDialog::new().pick_folder()`. The app also accepts a dropped folder.
- `scan_dir` is non-recursive. It keeps regular files (symlinks followed) with a supported extension. It ignores directories and names that start with `.`.
- Order is natural and case-insensitive (`natord::compare_ignore_case`, with a plain `cmp` tie-break).
- The top bar shows the file name, a counter such as `12 / 340`, and a status chip: `untouched`, `edited` or `skipped`.
- `Skip` (Space) sets `Skipped`, unless the file is already `Edited`, and goes to the next file.
- `Edited` means saved at least once in this session, in either mode.
- Keyboard map: see the README.
- Navigation never saves and never changes the status.
- No filmstrip.

## Consequences

- Unsaved edits stay in memory for the session, so they return when the user comes back to a file.
- An empty scan shows the no-folder state with the message "No supported images in <dir>".
- A scan error shows as a toast.
- A save advances to the next file. See ADR 0015.
