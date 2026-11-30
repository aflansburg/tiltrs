# 0006. Crop interaction

Status: Accepted
Date: 2026-11-29

## Context

The user needs a direct way to set the crop on the canvas.

## Decision

- Free drag handles: eight handles (four corners and four edges) plus `Move` inside the rectangle. Hit-test radius is 10 pt. Corners win over edges, and edges win over the inside.
- Aspect presets: Free, Original, 1:1, 4:3, 3:2, 16:9 (`AspectPreset::ALL`).
- The fixed presets are landscape. A `Swap orientation` button inverts the ratio. It is disabled for Free and 1:1.
- A `Rule of thirds` overlay checkbox, on by default.
- `drag_crop` computes every drag result in core. Resize handles keep the opposite edge or corner fixed and stop at the image boundary. `Move` slides along the boundary.
- On release, the app stores the dragged rectangle as `desired_crop`.
- No numeric pixel fields for the crop.

## Consequences

- The user sets the crop size only by dragging or by a preset. The output size shows in the status bar.
- The minimum crop size is `MIN_CROP_PX = 16.0` pixels (less if the image is smaller).
- A quarter turn toggles `swapped` for the 4:3, 3:2 and 16:9 presets. `Original` recomputes its ratio from the new oriented size.
- A preset or swap change resets `desired_crop` to `None` and applies `max_crop`.
