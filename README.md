# tiltrs

tiltrs is a small macOS app that crops and straightens images. It opens a folder and shows one image at a time.

![The tiltrs main window, with a crop and a rotation on a product photo](docs/images/main.png)

## Why this app exists

I sell items on Vinted and eBay, and each listing needs clean product photos. I wanted to crop and straighten a full folder of photos in one flow. tiltrs does only that.

## Features

- Crop with drag handles or an aspect preset: Original, 1:1, 4:3, 3:2, 16:9.
- Rotate from -45° to 45° in steps of 0.1°. Turn an image by 90°.
- Keep the crop inside the rotated image, so the result has no empty corners.
- Save a copy, or replace the original after you confirm.
- Read and write JPEG, PNG, WebP, TIFF and BMP.

tiltrs runs on your Mac. It does not upload your images.

## Install

You need a Mac with Apple Silicon and macOS 11 or newer.

1. Download the `.dmg` file from the [latest release](https://github.com/aflansburg/tiltrs/releases/latest).
2. Open the `.dmg` file.
3. Drag `tiltrs` to `Applications`.
4. Run this command in Terminal:

   ```sh
   xattr -dr com.apple.quarantine /Applications/tiltrs.app
   ```

Step 4 is necessary because Apple did not notarize the app. macOS blocks such a download. If you do not want to run this command, build the app from source.

## Use the app

1. Click **Open Folder…**, or drop a folder on the window. tiltrs does not read subfolders.
2. Drag the crop handles, or select an aspect preset.
3. Move the **Rotate** slider, or type an angle.
4. Save the image, or skip it:

| Button | Key | Result |
|---|---|---|
| **Save copy (S)** | S | Writes the image to an `edited` folder next to the original. |
| **Overwrite… (⇧S)** | ⇧S | Replaces the original. The app asks you to confirm first. |
| **Skip (Space)** | Space | Saves nothing. |

Each of these actions then shows the next image.

![The dialog that asks you to confirm before tiltrs replaces the original](docs/images/overwrite.png)

### Keyboard shortcuts

| Key | Action |
|---|---|
| ← / → | Show the previous or next image. This does not save. |
| ↑ / ↓ | Rotate by +0.1° or -0.1°. Hold ⇧ for 1°. |
| [ / ] | Turn left or right by 90°. |
| S | Save a copy. |
| ⇧S | Overwrite the original. |
| Space | Skip the image. |
| R | Reset the edits of this image. |
| ⌘O | Open a folder. |

## Before you save

- **Copies:** **Save copy** does not replace a file. If the name exists in `edited`, the copy gets a number, such as `photo-1.jpg`.
- **Unsaved edits:** tiltrs keeps unsaved edits in memory until you open another folder or close the app.
- **Location data:** tiltrs removes the GPS data in the EXIF of each file that it saves. It keeps other EXIF data in JPEG, PNG and WebP files. Camera-specific data (MakerNotes) may still contain a location.
- **Untouched files:** a copy of an upright file without edits or GPS data is identical to the original.
- **JPEG:** tiltrs saves an edited JPEG at quality 92.
- **WebP:** tiltrs saves an edited WebP without loss. The file can become larger.
- **TIFF:** an edited TIFF loses its EXIF data.
- **XMP and IPTC:** an edited file loses this metadata.
- **Overwrite:** the result is a new file with the same name. Finder tags and the creation date of the original are lost.

tiltrs does not overwrite a file if:

- The file changed on disk after you opened it.
- The file is read-only or incomplete.
- The file contains more than one page or frame.
- The file uses CMYK colors.

You can still save a copy of these files.

## Build from source

You need macOS on Apple Silicon, the Xcode Command Line Tools, and [Rust](https://rustup.rs) 1.95 or newer.

```sh
git clone https://github.com/aflansburg/tiltrs.git
cd tiltrs
make run
```

| Command | Action |
|---|---|
| `make run` | Build and start the app. |
| `make build` | Build the release binaries. |
| `make test` | Run the tests. |
| `make lint` | Run `rustfmt` and clippy on the code. |
| `make dmg` | Make the `.dmg` file in `target/packager`. |
| `make dmg-plain` | Make a `.dmg` file without a Finder layout. Use it if `make dmg` fails. |
| `make clean` | Remove the build output. |

Install the packager before you run `make dmg` or `make dmg-plain`:

```sh
cargo install cargo-packager --locked
```

## Work with the code

The workspace has two crates:

| Crate | Purpose |
|---|---|
| `tiltrs-core` | Reads, rotates, crops and saves images. It also owns all geometry. It has no UI code. |
| `tiltrs-app` | Shows the egui interface. It uses only the public API of `tiltrs-core`. |

[docs/architecture.md](docs/architecture.md) describes the API and its coordinate systems. [docs/adr](docs/adr/README.md) records each design decision.

Run `make lint test` before you open a pull request.

## License

[MIT](LICENSE)
