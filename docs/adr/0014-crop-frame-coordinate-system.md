# 0014. Crop-frame coordinate system

Status: Accepted
Date: 2026-11-29

## Context

The image rotates on screen and the crop rectangle stays screen-aligned. Core and the UI must agree on one coordinate system.

## Decision

- `CropRect` is centre plus size (`cx`, `cy`, `w`, `h`) in full-resolution pixels of the oriented image. It is not normalised.
- It is axis-aligned in the crop frame. The crop frame is the output (screen-aligned) frame, with the origin at the centre of the oriented image, +x right and +y down.
- Quarter turns apply first. The fine angle applies second. The total visual rotation is `quarter_turns * 90 + angle_deg` clockwise.
- All geometry lives in `tiltrs-core`. The app does only the affine mapping `screen(p) = canvas.center() + z * p` and its inverse. No trigonometry appears in `tiltrs-app`.
- The full definitions are in `docs/architecture.md`.

## Consequences

- The UI cannot compute crop geometry. It calls `fit_crop`, `max_crop`, `drag_crop`, `image_quad` and `quantize_angle`.
- The crop frame is the screen frame up to scale and offset, so the UI mapping stays simple.
- The saved image is `round(crop.w)` by `round(crop.h)` pixels.
