# HolyPDF Roadmap

HolyPDF is an Android app that bundles PDF tools: a viewer, a compressor, and page and file utilities.

## Architecture

- **Core**: a Rust library that holds all PDF processing logic.
- **Bridge**: Rust-to-Kotlin bindings (for example UniFFI), with native builds for Android done through `cargo-ndk`.
- **Android app**: Kotlin and Jetpack Compose. It handles only the UI and system integration.

Each phase starts after the previous one meets its done criteria.

## Phase 0: Specification and Architecture

**Deliverables**
- [x] Feature list and screen flow (wireframes): [docs/SPEC.md](docs/SPEC.md)
- [x] Architecture notes: Rust workspace layout, core API design, binding approach: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- [x] Third-party libraries chosen, with their licenses: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#libraries-and-licenses)

**Done when**
- Every library's license fits how the app is distributed. Avoid AGPL libraries such as MuPDF unless the app will be open source under the AGPL.

**Target:** [__] weeks

## Phase 1: Foundation

**Deliverables**
- [x] Cargo workspace for the Rust core, with unit tests
- [x] Rust-to-Kotlin bindings callable from the app
- [x] App skeleton: navigation, file picker (Storage Access Framework), home screen listing the tools
- [x] CI pipeline that builds, tests, and produces an APK/AAB

**Done when**
- A core function, such as reading a PDF's page count, runs from the app on a real device.
- Native builds succeed for `arm64-v8a`, `armeabi-v7a`, and `x86_64`.
- CI is green.

**Target:** [__] weeks

## Phase 2: PDF Viewer

**Deliverables**
- [x] Page rendering through the Rust core
- [x] Scroll, zoom, jump to page, text search
- [x] Recent files list
- [x] Select and copy text on the page

**Done when**
- A PDF of [__] pages or [__] MB opens without crashing on the test devices.
- A password-protected PDF opens after the user enters the password.
- Page changes do not stutter on the test devices.

**Target:** [__] weeks

## Phase 3: PDF Compressor

**Deliverables**
- [x] At least three compression levels (low, medium, high), using methods such as image recompression and removing unused objects
- [x] Before-and-after file size preview

**Done when**
- Compressed files are valid and open in other PDF viewers.
- Text in compressed files can still be selected and searched.
- Compression can be cancelled and does not block the UI.

**Target:** [__] weeks

## Phase 4: PDF Manipulation Tools

**Deliverables**
- [x] Merge multiple PDFs
- [x] Split a PDF by page range
- [x] Rotate, delete, and reorder pages
- [x] Convert images to PDF and PDF to images
- [x] Add and remove a PDF password
- [x] Scan paper into a PDF with the camera or from photos

**Done when**
- Every tool has unit tests in the Rust core and passes manual testing on the test devices.
- The app never overwrites an original file without the user's confirmation.

**Target:** [__] weeks

## Phase 5: Stabilization and Release

**Deliverables**
- [ ] Fixes for bugs found in QA across all phases
- [x] App icon and splash screen (the system splash shows the adaptive icon)
- [ ] Play Store listing assets
- [x] Privacy policy ([docs/PRIVACY.md](docs/PRIVACY.md))
- [ ] Google Play release, starting on the internal testing track
- [x] Technical documentation (README, SPEC, ARCHITECTURE)
- [x] About screen with the licenses of every shipped library

**Done when**
- No critical or high-severity bugs remain open.
- The app passes Google Play review.

**Target:** [__] weeks
