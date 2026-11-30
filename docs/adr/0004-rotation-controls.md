# 0004. Rotation controls

Status: Accepted
Date: 2026-11-29

## Context

The app must let the user fine-rotate an image and turn it by 90 degrees. The angle needs an arrow-key nudge. The left and right arrow keys already navigate between files.

## Decision

- Fine rotation range: -45 to 45 degrees, in steps of 0.1 degree. `MAX_ANGLE_DEG = 45.0` and `ANGLE_STEP_DEG = 0.1`. Positive is clockwise.
- Controls: a slider, a numeric `DragValue` field, and a keyboard nudge.
- Nudge keys: up arrow adds 0.1 degree and down arrow subtracts 0.1 degree. With Shift, the step is 1.0 degree.
- 90-degree turns: the buttons `⟲ 90°` and `⟳ 90°`, and the keys `[` and `]`.
- No flip.
- `quantize_angle` clamps to [-45, 45] and rounds to the nearest 0.1.

## Consequences

- Left and right arrows navigate files. The angle nudge moves to the up and down arrows.
- Quarter turns apply first and the fine angle applies second. See ADR 0015.
- The app offers no mirror function.
