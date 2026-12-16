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
| Decode and re-encode images (compress, images to PDF) | `image` | Standard Rust image crate |

PDFium does not write encrypted files, so password protection goes through `lopdf`.

## Libraries and Licenses

Versions are the latest on crates.io as of 2026-12-16.

| Library | Version | License | Notes |
|---|---|---|---|
| [`pdfium-render`](https://crates.io/crates/pdfium-render) | 0.9.7 | MIT OR Apache-2.0 | Binds to `libpdfium.so` at runtime |
| PDFium binaries ([bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries)) | pinned in Phase 1 | PDFium: BSD-3-Clause and Apache-2.0 | Prebuilt `libpdfium.so` for each Android ABI |
| [`lopdf`](https://crates.io/crates/lopdf) | 0.48.0 | MIT | MSRV 1.88 |
| [`image`](https://crates.io/crates/image) | 0.25.10 | MIT OR Apache-2.0 | |
| [`uniffi`](https://crates.io/crates/uniffi) | 0.33.0 | MPL-2.0 | File-level copyleft. Using it unmodified as a dependency puts no obligation on HolyPDF's own code. |
| [`cargo-ndk`](https://crates.io/crates/cargo-ndk) | 4.1.2 | Apache-2.0 OR MIT | Build tool only, not shipped |

HolyPDF is open source under the MIT license. Every dependency above is compatible with it. The app's About screen must list them, as BSD, MIT, and Apache-2.0 all require.

**Rejected**
- **MuPDF**: AGPL. Because HolyPDF is open source, it is allowed, but it would force HolyPDF itself to be AGPL. The PDFium and `lopdf` stack covers every roadmap feature without that constraint.
- **`hayro`** (0.10.0, pure-Rust renderer): it would remove the native PDFium dependency. It is younger than PDFium, so test it again if PDFium causes trouble.
- **Android's `PdfRenderer`**: it only renders, and using it would put PDF logic in Kotlin instead of the Rust core.

## Core API

The API is synchronous. Kotlin calls it from `Dispatchers.IO`.

```rust
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum PdfError {
    InvalidPdf,
    PasswordRequired,
    WrongPassword,
    Cancelled,
    Io { reason: String },
}

#[uniffi::export(with_foreign)]
pub trait Progress: Send + Sync {
    fn on_progress(&self, done: u32, total: u32);
    fn is_cancelled(&self) -> bool;
}

#[uniffi::export]
pub fn init(native_library_dir: String) -> Result<(), PdfError>;

#[derive(uniffi::Object)]
pub struct Document { /* PDFium handle */ }

#[uniffi::export]
impl Document {
    #[uniffi::constructor]
    pub fn open(fd: i32, password: Option<String>) -> Result<Arc<Self>, PdfError>;
    pub fn page_count(&self) -> u32;
    pub fn page_size(&self, index: u32) -> Size;
    pub fn render_page(&self, index: u32, width: u32, height: u32) -> Result<Vec<u8>, PdfError>;
    pub fn search(&self, query: String) -> Vec<SearchHit>;
}

#[uniffi::export]
pub fn compress(input_fd: i32, output_fd: i32, level: CompressLevel, progress: Arc<dyn Progress>) -> Result<FileSizes, PdfError>;
// Phase 4 tools follow the same shape: input fds, output fd, options, progress.
```

**Decisions**
- **Files go in as file descriptors.** Kotlin opens a SAF URI with `ContentResolver.openFileDescriptor` and passes `detachFd()`. Rust owns the descriptor from then on and closes it. This avoids copying large files into the app cache.
- **PDFium is loaded by path.** Kotlin passes `applicationInfo.nativeLibraryDir` to `init`, which binds the bundled `libpdfium.so`. Apps cannot use the platform's private copy.
- **PDFium calls are serialized.** PDFium is not thread-safe, and `pdfium-render` guards it with a lock.
- **Pages render to RGBA bytes,** which Kotlin copies into a `Bitmap`. This costs one copy per page across the FFI boundary. Phase 2 measures it before trying anything faster, such as rendering straight into the `Bitmap` through JNI.
- **Cancellation is cooperative.** Long operations call `is_cancelled()` between pages and return `PdfError::Cancelled`, and they delete partial output.

## Android

| Setting | Value |
|---|---|
| Language and UI | Kotlin, Jetpack Compose, Material 3 |
| `minSdk` | 26 (Android 8.0) |
| `targetSdk` | The level Google Play requires at release time |
| ABIs | `arm64-v8a`, `armeabi-v7a`, `x86_64` (emulator) |
| Application ID | `io.github.mohamadadithya.holypdf` |
| Permissions | None |

Before `preBuild`, Gradle runs `cargo ndk` for each ABI into `src/main/jniLibs/`. It also runs `uniffi-bindgen` to generate Kotlin bindings into `build/generated/uniffi/`. The bindings are read from a host build of the core, because the release Android libraries are stripped and lose the UniFFI metadata. `abiFilters` limits the APK to the three ABIs above, since JNA alone ships more.

## Testing

- **Rust:** unit and integration tests in `holypdf-core` against fixture PDFs: normal, encrypted, large, and malformed. Run with `cargo test` on the host. PDFium tests need a host `libpdfium` from the same binary release.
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
