# HolyPDF

PDF tools for Android that work fully offline. Your files never leave your phone.

- **View:** zoom, search and copy text, jump to a page, open password-protected PDFs
- **Scan** paper with the camera or from photos: finds the page, straightens it and removes shadows
- **Compress:** three levels, from lossless clean-up to strong image compression
- **Merge** several PDFs into one
- **Split** by page ranges such as `1-3, 5, 8-10`
- **Pages:** rotate, delete and reorder pages
- **Images to PDF** (JPEG, PNG, WebP) and **PDF to images** (JPEG or PNG)
- **Protect** with an AES-256 password, or **Unlock** a PDF you know the password of

The app needs no permissions: you choose files with the Android file picker or open a PDF from another app, photos for Scan come from your camera app, and every tool writes a new file instead of changing the original.

## How it is built

The PDF work happens in a Rust core (`core/`), which uses [PDFium](https://pdfium.googlesource.com/pdfium/) for rendering and search and [lopdf](https://crates.io/crates/lopdf) for editing. The Android app (`android/`) is Kotlin with Jetpack Compose and calls the core through [UniFFI](https://mozilla.github.io/uniffi-rs/).

- [docs/SPEC.md](docs/SPEC.md): features and screens
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): how the parts fit together, and why
- [ROADMAP.md](ROADMAP.md): phases and progress
- [docs/PRIVACY.md](docs/PRIVACY.md): privacy policy

## Building

You need:

- JDK 17 or later, and the Android SDK with NDK 28.2.13676358
- Rust with the Android targets: `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`
- `cargo install cargo-ndk`
- Python 3

Then build it:

```sh
cd android
./gradlew assembleDebug
```

Gradle downloads PDFium, builds the Rust core for every ABI, generates the Kotlin bindings and collects the open source licenses before it compiles the app.

To run the core's tests:

```sh
scripts/fetch-pdfium.sh host
cd core
cargo test
```

### Release builds

`./gradlew bundleRelease` signs with the upload key named in `android/keystore.properties`, which is never committed:

```properties
storeFile=/absolute/path/to/upload.keystore
storePassword=…
keyAlias=upload
keyPassword=…
```

Without that file, the release build is signed with the debug key. Such a build can be installed for testing, but Google Play refuses it.

To release a new version on GitHub, run this on `main` once CI has passed:

```sh
scripts/release.sh 0.2.0
```

It raises `versionName` and `versionCode`, builds the APK, checks that it carries the release certificate, pushes the version commit and creates a draft release with notes from the `feat`, `fix` and `perf` commits. Try the APK on a phone, edit the notes, then publish the draft. It needs the [GitHub CLI](https://cli.github.com).

## License

[MIT](LICENSE). The app ships third-party libraries under their own licenses; the About screen lists them all.
