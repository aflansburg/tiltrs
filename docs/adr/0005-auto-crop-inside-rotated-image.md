# 0005. Auto-crop inside the rotated image

Status: Accepted
Date: 2026-11-29

## Context

A rotated image does not fill its original rectangle. The corners are empty. The app can fill them with a colour or constrain the crop so that they never show.

## Decision

Constrain the crop inside the rotated image. The saved output never has empty corners. The app has no fill colour.

- `crop_fits` checks that all four crop corners are inside the rotated image.
- `max_crop` gives the largest centred crop that fits.
- `fit_crop` moves a crop to the nearest valid crop. It keeps an aspect ratio when one is set, shrinks the size only as far as necessary, and then moves the centre the minimum distance.
- `render` uses one inverse-mapping pass with bilinear interpolation. Every sample point is inside a rectangle that passes `crop_fits`.
- When the angle changes, the app fits the crop from `desired_crop`, not from the previous fitted crop. This stops the crop from shrinking step by step when the slider moves back and forth.

The project does not use `imageproc`. Its `rotate_about_center` keeps the canvas size and fills the corners with a default colour. That gives the wrong shape and wastes a full-size buffer.

## Consequences

- The crop can get smaller when the angle grows.
- Accepted limit: alpha is interpolated without premultiplication. Transparent images can show slight edge fringes. This limit is accepted for v1.
- Render is single-threaded. Its speed on a 24 MP image is not measured. `rayon` over output rows is optional.
