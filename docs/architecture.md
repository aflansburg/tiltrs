# Architecture

tiltrs has two crates in one Cargo workspace.

```mermaid
flowchart LR
    app["tiltrs-app (egui UI, binary: tiltrs)"] -->|uses public API| core["tiltrs-core (no UI dependencies)"]
    core --> image["image crate (re-exported as tiltrs_core::image)"]
```

- `tiltrs-core` scans folders, loads images, does all geometry, renders and saves. Its public API is the contract between the crates. Run `cargo doc -p tiltrs-core --open` to read it.
- `tiltrs-app` draws the UI and runs the worker threads. It uses only the core API.
- The app has no direct `image` dependency. It uses only `Preview` from the pixel types.

## The geometry rule

All geometry lives in `tiltrs-core`. The app does only the affine mapping from the crop frame to the screen:

```
screen(p) = canvas.center() + z * p
frame(P)  = (P - canvas.center()) / z
```

`z` is the number of points per full-resolution pixel. No trigonometry appears in `tiltrs-app`. The app calls `image_quad`, `max_crop`, `fit_crop`, `drag_crop` and `quantize_angle` for everything else.

## Coordinate systems

- **Upright image `U`**: the decoded pixels after the EXIF orientation is applied. Size `(W0, H0)`. `LoadedImage` always holds `U`.
- **Oriented image `O`**: `U` rotated clockwise by `quarter_turns * 90` degrees (lossless). Size `(W, H)` equals `(W0, H0)` when `quarter_turns` is even, and `(H0, W0)` when it is odd.
- **Crop frame**: the output (screen-aligned) frame.
  - The origin is the centre of `O`.
  - +x is right and +y is down.
  - The unit is one full-resolution pixel of `O` (f64).
  - `O` rotates about the origin by `angle_deg`. A positive angle turns the picture clockwise as the user sees it.
  - A point `v` of `O` (relative to its centre) appears in the crop frame at `p = R(angle) * v`, with `R(a) = [[cos a, -sin a], [sin a, cos a]]`.
- **`CropRect`** is axis-aligned in the crop frame.
  - It is expressed after the quarter turns and after the fine rotation.
  - It uses full-resolution pixels, not normalised values.
  - Quarter turns apply first. The fine angle applies second.
  - The total visual rotation is `quarter_turns * 90 + angle_deg` clockwise.
- The saved image is `round(crop.w)` by `round(crop.h)` pixels.

## Data flow

```mermaid
flowchart LR
    scan["scan_dir"] --> load["load (worker)"]
    load --> preview["preview (worker)"]
    preview --> tex["texture upload (UI thread)"]
    tex --> edit["EditParams (UI)"]
    edit --> save["save (worker)"]
```

1. `scan_dir` lists the supported image files of the folder in natural order.
2. `load` decodes the file, applies the EXIF orientation, and keeps the EXIF blob and the ICC profile. It returns a `LoadedImage`.
3. `LoadedImage::preview(max_edge)` makes a downscaled copy of `U`. The UI uploads it as a texture. The GPU draws the rotated picture from `image_quad`.
4. The user changes the `EditParams` (`quarter_turns`, `angle_deg`, `crop`). The UI keeps one `FileEdit` per file for the session.
5. `save` renders the full-resolution pixels with the `EditParams` and writes the file. The write goes to a temporary file and then renames over the destination.

## Threading model

- The UI thread draws the UI and uploads textures.
- Two `std::thread` workers use `std::sync::mpsc` channels. Each holds an `egui::Context` clone and calls `ctx.request_repaint()` after it sends a result.
- **Loader thread:** it receives `LoadRequest { generation, path, max_edge }`. It drains the channel and keeps only the newest request. It runs `tiltrs_core::load` and then `preview`. It sends `LoadResult { generation, result }`. The UI ignores results from other generations.
- **Saver thread:** it receives `SaveRequest { image, params, mode }` in FIFO order. It never drops a job. It runs `tiltrs_core::save`. It sends `SaveResult { path, mode, result }`.
- `tiltrs_core::load` and `tiltrs_core::save` never run on the UI thread.
- On exit, `eframe::App::on_exit` drops the senders and joins the saver, so pending saves finish.
