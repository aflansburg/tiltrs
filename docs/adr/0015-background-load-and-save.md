# 0015. Background load and save

Status: Accepted
Date: 2026-11-29

## Context

Decoding and encoding large images is slow. The UI thread must stay responsive.

## Decision

Use two `std::thread` workers with `std::sync::mpsc`. Each holds an `egui::Context` clone and calls `ctx.request_repaint()` after it sends a result.

- Loader thread: latest request wins. It drains the channel and keeps only the newest request. Each request has a `generation`. The UI ignores results from other generations.
- Saver thread: FIFO. It never drops a job.
- `tiltrs_core::load` and `tiltrs_core::save` never run on the UI thread.
- On exit, `eframe::App::on_exit` drops the senders and joins the saver, so pending saves finish.
- A save advances to the next file, and stays on the last file. `edited` means saved this session.

## Consequences

- The status bar shows `Saving n…` while saves are pending.
- On success the status becomes `Edited` and a toast shows "Saved <name>".
- On error an error toast shows for 8 s.
- The user can move on to the next file while a save runs.
