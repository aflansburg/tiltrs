# 0002. Workspace with core and app crates

Status: Accepted
Date: 2026-11-29

## Context

The project has a UI and image logic. The options are one crate and a workspace.

## Decision

Use a Cargo workspace with two crates.

- `tiltrs-core`: scan, load, crop, rotate and save. It has no UI dependencies. Its public API is the contract between the crates. Its rustdoc describes that API.
- `tiltrs-app`: the egui app. Its binary is named `tiltrs`.

The core crate re-exports `image` (`pub use image;`). The app needs no `image` dependency. The app uses only `Preview` from the pixel types.

The workspace sets `unsafe_code = "forbid"` for both crates.

## Consequences

- The compiler stops the core crate from using UI types.
- The core crate has no windowing or async dependencies.
- A single crate would have been simpler to set up. It would not have given a clean boundary for the contract.
