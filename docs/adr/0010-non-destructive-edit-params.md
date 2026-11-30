# 0010. Non-destructive edit parameters

Status: Accepted
Date: 2026-11-29

## Context

Edits must be cheap to change. Full-resolution processing on every slider move would be slow.

## Decision

- The UI holds an `EditParams` value per file: `quarter_turns`, `angle_deg` and `crop`.
- The preview is a downscaled texture: `preview(min(2048, max_texture_side))`. It is never upscaled. The GPU draws the rotated picture from `image_quad`.
- Core renders at full resolution only at save.
- `Reset` restores `EditParams::identity(size)`, `desired_crop = None`, aspect Free and `swapped = false`.
- No undo.

## Consequences

- Core and the UI never rotate the preview on the CPU.
- The `Preview` is RGBA8 with straight alpha. The worker computes it and the UI thread only uploads it.
- The user cannot undo a step. Reset is the only way back.
- The output size is `params.output_size()`, shown in the status bar.
