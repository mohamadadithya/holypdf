# HolyPDF Architecture

All PDF logic lives in one Rust crate. The Android app is a thin Kotlin layer that calls it through UniFFI-generated bindings.

```mermaid
flowchart TB
    subgraph Android["Android app (Kotlin, Jetpack Compose)"]
        UI[Screens] --> VM[ViewModels]
        VM --> SAF[Storage Access Framework]
    end
    VM -->|UniFFI bindings| Core
    subgraph Core["holypdf-core (Rust, cdylib)"]
        API[Public API] --> Render[render, text search]
        API --> Edit[merge, split, pages, compress, encrypt]
        API --> Scan[scan: find, straighten, clean up]
    end
    Render --> PDFium[libpdfium.so]
    Edit --> lopdf
```

## Repository Layout

```
holypdf/
├── ROADMAP.md
├── docs/
├── core/                    Cargo workspace
│   ├── Cargo.toml
│   └── holypdf-core/        lib + cdylib, UniFFI proc macros
│       ├── src/
│       └── tests/fixtures/  sample PDFs for tests
└── android/                 Gradle project
    └── app/
        └── src/main/jniLibs/<abi>/   libholypdf_core.so, libpdfium.so
```

The core is one crate. A separate FFI crate adds nothing while UniFFI proc macros sit directly on the public API. Split it out only if a second consumer appears, such as a CLI.

## Engines

| Job | Engine | Why |
|---|---|---|
| Render pages, extract and search text, open encrypted files, PDF to images | PDFium through `pdfium-render` | Mature renderer that Chromium uses; the crate wraps text search and password loading |
| Merge, split, rotate, delete, reorder, compress, add and remove passwords | `lopdf` | Pure Rust, edits the object tree directly, and supports `encrypt` and `decrypt` |
| Decode and re-encode images (compress, images to PDF, scan) | `image` | Standard Rust image crate |
| Find, straighten and clean up scanned pages | Own code in `detect.rs`, `fingers.rs` and `scan.rs` | Needs no model, no native library and no network |

PDFium does not write encrypted files, so password protection goes through `lopdf`.

## Libraries and Licenses

Versions are the latest on crates.io as of 2026-12-16.

| Library | Version | License | Notes |
|---|---|---|---|
| [`pdfium-render`](https://crates.io/crates/pdfium-render) | 0.9.7 | MIT OR Apache-2.0 | Binds to `libpdfium.so` at runtime |
| PDFium binaries ([bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)) | `chromium/8179`, fetched by [`scripts/fetch-pdfium.sh`](../scripts/fetch-pdfium.sh) | PDFium: BSD-3-Clause and Apache-2.0 | Prebuilt `libpdfium.so` for each Android ABI |
| [`lopdf`](https://crates.io/crates/lopdf) | 0.48.0 | MIT | Compression, page edits, merge, images to PDF, passwords |
| [`image`](https://crates.io/crates/image) | 0.25.10 | MIT OR Apache-2.0 | JPEG, PNG and WebP only (`default-features = false`) |
| [`getrandom`](https://crates.io/crates/getrandom) | 0.4 | MIT OR Apache-2.0 | Encryption keys |
| [`uniffi`](https://crates.io/crates/uniffi) | 0.33.0 | MPL-2.0 | File-level copyleft. Using it unmodified as a dependency puts no obligation on HolyPDF's own code. |
| [`cargo-ndk`](https://crates.io/crates/cargo-ndk) | 4.1.2 | Apache-2.0 OR MIT | Build tool only, not shipped |

HolyPDF is open source under the MIT license. Every dependency above is compatible with it. The app's About screen must list them, as BSD, MIT, and Apache-2.0 all require.

**Rejected**
- **MuPDF**: AGPL. Because HolyPDF is open source, it is allowed, but it would force HolyPDF itself to be AGPL. The PDFium and `lopdf` stack covers every roadmap feature without that constraint.
- **`hayro`** (0.10.0, pure-Rust renderer): it would remove the native PDFium dependency. It is younger than PDFium, so test it again if PDFium causes trouble.
- **ML Kit Document Scanner**: it needs Google Play services, which download the scanner, and it is closed source. That breaks "offline only" and leaves out phones without Google.
- **OpenCV**: it covers everything Scan does, but it is a large native library per ABI for a few hundred lines of Rust.
- **Android's `PdfRenderer`**: it only renders, and using it would put PDF logic in Kotlin instead of the Rust core.

## Core API

The API is synchronous. Kotlin calls it from one background thread per document (`Dispatchers.IO.limitedParallelism(1)`). [`core/holypdf-core/src/lib.rs`](../core/holypdf-core/src/lib.rs) holds the full signatures.

| Call | Phase | What it does |
|---|---|---|
| `init(library_path)` | 2 | Loads PDFium once; later calls do nothing |
| `Document::open(fd, password)` | 2 | Opens a PDF; fails with `PasswordRequired` or `WrongPassword` when locked |
| `page_count()`, `page_sizes()` | 2 | Page count and every page's size in points, without loading pages |
| `render_page(index, width)` | 2 | RGBA pixels at `width`; the height follows the page's aspect ratio |
| `page_chars(index)` | 2 | Each character of one page with its box in points, for selecting text on the page |
| `search(query)` | 2 | Case-insensitive matches, each with its page and boxes in points |
| `compress(input_fd, output_fd, level, progress)` | 3 | Drops unused objects and packs streams; Medium and High re-encode large RGB and gray images as JPEG. Refuses password-protected files |
| `rearrange(input_fd, output_fd, pages)` | 4 | Pages in a new order, each turned by a multiple of 90°. Split, Pages and delete all use it; a removed page and everything only it used leave the file |
| `parse_page_ranges(text, page_count)` | 4 | `"1-3, 5, 8-10"` into one page list per range, for Split |
| `merge(input_fds, output_fd, progress)` | 4 | All pages of every input, in order. Interactive form fields are dropped |
| `images_to_pdf(image_fds, output_fd, progress)` | 4 | One page per JPEG, PNG or WebP. Plain JPEGs are embedded as they are; EXIF orientation is applied; transparency lands on white |
| `ScanPhoto::open(photo_fd)` | 4 | Opens a photo upright and reduced, for editing: `find_page()` returns the page's corners or nothing, `preview()` the photo, `render(corners, rotation, look, without_fingers, max_side)` the cleaned page |
| `corners_make_a_page(corners)` | 4 | Whether corners the user dragged can be a page |
| `scan_to_pdf(pages, look, without_fingers, output_fd, progress)` | 4 | One page per photo, cut out of the full-size photo, straightened and cleaned up, at most 300 dpi on A4 |
| `Document::export_page(index, dpi, format)` | 4 | A page as JPEG or PNG, for PDF to images |
| `encrypt(input_fd, output_fd, password)`, `decrypt(...)` | 4 | Adds a password with AES-256, or removes one |

Tools that may run long take a `Progress` callback that Kotlin implements:

```rust
#[uniffi::export(with_foreign)]
pub trait Progress: Send + Sync {
    fn on_progress(&self, done: u32, total: u32);
    fn is_cancelled(&self) -> bool;
}
```

**Decisions**
- **Files go in as file descriptors.** Kotlin opens a SAF URI with `ContentResolver.openFileDescriptor` and passes `detachFd()`. Rust owns the descriptor from then on and closes it. PDFium reads from it on demand, so large files are never copied or loaded whole.
- **PDFium is loaded by name.** `HolyPdfApp` calls `System.loadLibrary("pdfium")`, then `init("libpdfium.so")`. The first call loads the bundled copy into the app's linker namespace, where the core's `dlopen` then finds it. Apps cannot use the platform's private copy.
- **PDFium calls are serialized.** PDFium is not thread-safe. `pdfium-render` guards each call with a lock, and `Document` holds a lock per document so one page's calls stay together.
- **Pages render to RGBA bytes,** which Kotlin copies into a `Bitmap`. This costs one copy per page across the FFI boundary. Nobody reported stutter on the test phone, so rendering straight into the `Bitmap` through JNI stays unbuilt.
- **Cancellation is cooperative.** Long operations call `is_cancelled()` between steps and return `PdfError::Cancelled`. Kotlin deletes the partial output.
- **Image work runs on up to 4 threads.** Compress and Images to PDF decode, resize and encode images in parallel (`parallel_map`); only the calling thread reports progress and checks for cancellation, so Kotlin callbacks never arrive on a foreign thread. The cap keeps peak memory near 100 MiB for 6 MP photos.
- **Opaque PNGs are embedded without decoding.** PDF reads PNG row filters through `/Predictor 15`, so 8-bit gray or RGB PNGs without transparency are copied as they are. Others are decoded, flattened on white and deflated at the default level, not lopdf's slow level 9.
- **Scan finds a page by its outline.** On a 360 px copy, a Hough transform collects straight edges, and the largest four-sided outline with visible sides wins. Its inside must differ from its outside, which rules out tables and ruled paper. The sides then move onto the exact edge in a 1200 px copy. If nothing qualifies, the user sets the corners.
- **Scan flattens bent paper.** Paper held in a hand has curved sides. On a 720 px copy, each side is traced as the path that follows visible edges best, up to 12% of its length away from the straight line. The page between the sides is stretched along. A side counts as bent only when the path follows clearly more of an edge than the straight line does, so flat pages come out as before. A path that runs beside the straight line is a printed header or frame, and a side on the rim of the photo has no visible edge; both count as straight. Corners are all that is stored: previews and the PDF trace the sides again. Folds and curls inside the page stay, and so do fingers.
- **Scan removes fingers by color and place,** without a model. On a 360 px copy of the straightened page, a finger is a patch that is a muted orange compared to the paper, reaches in from the edge, covers 0.15 to 12% of the page and at most 35% of one side, and does not run from side to side. The paper around it fills its place. A skin-colored logo or photo at the edge looks the same, so the option is off at first.
- **Scan works out the paper's real proportions** from the perspective, so A4 photographed at an angle still comes out as A4. This assumes an uncropped photo.
- **Scan evens out light** by dividing each pixel by the brightness of the paper around it. Black and white pages are stored with 1 bit per pixel, a tenth to a quarter the size of color ones.
- **Scan uses the phone's camera app** (`ACTION_IMAGE_CAPTURE`), so HolyPDF declares no camera permission. Android often ends the app while the camera is open, so photo paths and edits are kept in the saved state, and the photos in `filesDir/scan/` until the screen closes.
- **Scan decodes 2 photos at a time,** not 4: unlike Images to PDF, it always needs the full photo in memory.
- **PDF to images overlaps rendering and encoding.** The core renders one page at a time, but encodes outside its lock; the app runs 3 export workers.
- **`cargo run --release --example bench`** times every tool on large inputs, one tool per process so peak memory is per tool. Build it with `cargo ndk` and run it under `/data/local/tmp` for phone numbers.
- **Release builds shrink with R8.** `proguard-rules.pro` keeps JNA and the generated bindings, which are reached by reflection. The upload key comes from `android/keystore.properties`, which is never committed; without it, the release build is signed with the debug key for testing.
- **The About screen lists every shipped license.** `scripts/third-party-notices.py` runs before each build and collects the Rust crates (from `cargo metadata`), PDFium and the libraries built into it (from the pdfium-binaries archive), and the Android libraries into one asset.
- **Editing tools refuse password-protected input,** including PDFs that open without a password but restrict editing. Writing them back would silently drop the protection. Unlock removes it first.
- **Tools that make several files (Split, PDF to images) write into a folder the user picks** through `OpenDocumentTree`. Tools that make one file write to app storage first and offer Save as, Share and Open.
- **Tool output goes to `filesDir/output/`, not `cacheDir`.** Android purges `cacheDir` when storage runs low, even while a file is being written. Each run deletes the previous result, and `FileProvider` serves the file for Open and Share. Auto backup is off so these files never reach a backup.

## Android

| Setting | Value |
|---|---|
| Language and UI | Kotlin, Jetpack Compose, Material 3 |
| `minSdk` | 26 (Android 8.0) |
| `targetSdk` | The level Google Play requires at release time |
| ABIs | `arm64-v8a`, `armeabi-v7a`, `x86_64` (emulator) |
| Application ID | `io.github.mohamadadithya.holypdf` |
| Permissions | None |

Before `preBuild`, Gradle runs `scripts/fetch-pdfium.sh android`, which downloads `libpdfium.so` for each ABI into `src/main/jniLibs/`. Gradle then runs `cargo ndk` for each ABI into `src/main/jniLibs/`. It also runs `uniffi-bindgen` to generate Kotlin bindings into `build/generated/uniffi/`. The bindings are read from a host build of the core, because the release Android libraries are stripped and lose the UniFFI metadata. `abiFilters` limits the APK to the three ABIs above, since JNA alone ships more.

## Testing

- **Rust:** tests in `holypdf-core` build their PDFs with `lopdf`: plain, with text, encrypted, and malformed. Run `scripts/fetch-pdfium.sh host` once, then `cargo test`.
- **Android:** instrumented tests on an emulator for the fd handoff and one call per tool. UI is tested manually against the done criteria in the roadmap.

## Decisions

Decided on 2026-12-16:
1. **Application ID:** `io.github.mohamadadithya.holypdf`. It is based on the GitHub account the developer controls, so no domain purchase is needed. It cannot change after the first Play Store upload.
2. **Distribution:** open source.
3. **`minSdk`:** 26 (Android 8.0).
4. **License:** MIT, in [`LICENSE`](../LICENSE).

## Current Machine Setup

Checked on 2026-12-16:
- Rust 1.97.1, which meets every library's minimum version.
- Android NDK 28.2.13676358 is installed.
- Android platform 34 and build-tools 34.0.0 are installed. A newer platform is needed for the current `targetSdk`.
- Not installed yet: Android Rust targets (`rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`), `cargo-ndk`, and Gradle. The Gradle wrapper arrives with the project in Phase 1.
