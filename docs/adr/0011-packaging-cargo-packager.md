# 0011. Packaging with cargo-packager

Status: Accepted
Date: 2026-11-29

## Context

The project needs a macOS app bundle and a `.dmg` for Apple Silicon.

## Decision

- Target Apple Silicon only. The build is not notarised.
- Use cargo-packager (0.11.8). The configuration lives in `[package.metadata.packager*]` tables in `crates/tiltrs-app/Cargo.toml`. `make dmg` drives it.
- The bundle identifier is `com.engabe.tiltrs`.
- The icon is a placeholder. `crates/tiltrs-app/examples/gen_icon.rs` draws it at build time. The Makefile builds the iconset with `sips` and `iconutil`. The generated icon is git-ignored, and no binary is committed.
- `make dmg-plain` is the fallback. cargo-packager's DMG step drives Finder through AppleScript for the window layout. That step can hang or ask for an Automation permission in a non-interactive session. `dmg-plain` builds the `app` format only and runs `hdiutil create`.
- Output goes to `target/packager/`.

## Consequences

- Accepted limit: on arm64 the linker ad-hoc signs the binary, so the app runs locally. A downloaded copy is quarantined. Other Macs need `xattr -dr com.apple.quarantine /Applications/tiltrs.app`.
- `make dmg` fails with a clear message if `uname -m` is not `arm64` or `cargo packager --version` fails.

## Update 2026-11-30: ad-hoc signature

- The bundle has an ad-hoc signature (`signing-identity = "-"`), so its signature is valid. It is not notarized.
- The Makefile remaps the home directory, so the binary contains no local paths.
- `make dmg` and `make dmg-plain` write the same file name.
