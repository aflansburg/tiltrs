# 0001. GUI toolkit: egui

Status: Accepted
Date: 2026-11-29

## Context

tiltrs is a Rust macOS app that crops and fine-rotates images. It needs a desktop UI with a canvas that draws a rotated image and a crop overlay. The other options are iced, Slint and Tauri.

## Decision

Use egui through eframe. The app uses egui through `eframe::egui` and has no separate `egui` dependency. The workspace uses `eframe = "0.37"` and `rfd = "0.18"` (folder dialog).

The preview image is an `egui::Mesh` with four vertices, so the GPU rotates the picture. No CPU rotation is needed for the preview.

## Consequences

- The UI is immediate mode. The app repaints on request, and workers call `ctx.request_repaint()`.
- The app uses the default eframe renderer (wgpu).
- Alternatives:
  - iced: Elm-style architecture with a more native feel. Custom canvas work needs more code.
  - Slint: declarative UI files with a polished look. Its license terms need a check.
  - Tauri: a web UI with a Rust backend. It adds a JavaScript stack, which goes against the goal to follow Rust conventions.
- egui is the most common choice for small Rust image tools. It keeps the codebase all-Rust, and its canvas and drag handles are simple to build.
- egui looks like a tool, not like a native macOS app.
