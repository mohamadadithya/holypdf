#!/usr/bin/env python3
"""Writes the licenses of everything the app ships into one JSON file, which the About screen shows.

usage: third-party-notices.py <output.json>

Reads the Rust crates from `cargo metadata`, PDFium's licenses from core/pdfium/licenses
(written by fetch-pdfium.sh), and lists the Android libraries by hand.
"""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
LICENSE_PREFIXES = ("license", "licence", "copying", "notice", "unlicense")

# shortcut: Android libraries listed by hand, all Apache-2.0; generate from releaseRuntimeClasspath if a library under another license is added.
ANDROID_LIBRARIES = [
    "AndroidX (Activity, Annotation, Collection, Compose, Core, Lifecycle, Navigation, SavedState and others)",
    "Kotlin standard library and kotlinx.coroutines",
    "JetBrains annotations",
    "JSpecify",
    "Guava ListenableFuture",
    "JNA (Java Native Access), used under Apache-2.0 of its Apache-2.0 OR LGPL-2.1 choice",
    "Material Symbols icons (Google)",
]


def license_files(directory):
    """License texts in a package directory, including those inside a LICENSES folder."""
    candidates = sorted(p for p in directory.iterdir() if p.name.lower().startswith(LICENSE_PREFIXES))
    files = []
    for path in candidates:
        files += sorted(f for f in path.iterdir() if f.is_file()) if path.is_dir() else [path]
    return files


def rust_crates():
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--filter-platform", "aarch64-linux-android"],
        cwd=ROOT / "core",
    ))
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    root = next(p["id"] for p in metadata["packages"] if p["name"] == "holypdf-core")
    # Only normal dependencies end up in the app; build scripts and tests do not.
    shipped, pending = set(), [root]
    while pending:
        current = pending.pop()
        if current in shipped:
            continue
        shipped.add(current)
        pending += [d["pkg"] for d in nodes[current]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    shipped.discard(root)
    for package in sorted((packages[i] for i in shipped), key=lambda p: p["name"]):
        directory = pathlib.Path(package["manifest_path"]).parent
        texts = [f.read_text(errors="replace") for f in license_files(directory)]
        if not texts:
            texts = [f"Licensed under {package['license']}. Source: {package.get('repository') or 'crates.io'}"]
        yield f"{package['name']} {package['version']}", package["license"] or "see text", texts


def pdfium():
    directory = ROOT / "core/pdfium/licenses"
    if not (directory / "LICENSE").exists():
        sys.exit("core/pdfium/licenses is missing: run scripts/fetch-pdfium.sh android")
    yield "PDFium (pdfium-binaries build)", "BSD-3-Clause, Apache-2.0", [(directory / "LICENSE").read_text()]
    yield "PDFium", "BSD-3-Clause", [(directory / "licenses/pdfium.txt").read_text()]
    for path in sorted((directory / "licenses").iterdir()):
        if path.name != "pdfium.txt":
            yield f"{path.stem} (built into PDFium)", "see text", [path.read_text(errors="replace")]


def android():
    text = "Licensed under the Apache License, Version 2.0: https://www.apache.org/licenses/LICENSE-2.0"
    for name in ANDROID_LIBRARIES:
        yield name, "Apache-2.0", [text]


def main():
    texts, index, components = [], {}, []
    for name, license, component_texts in [*pdfium(), *rust_crates(), *android()]:
        ids = []
        for text in component_texts:
            if text not in index:
                index[text] = len(texts)
                texts.append(text)
            ids.append(index[text])
        components.append({"name": name, "license": license, "texts": ids})
    output = pathlib.Path(sys.argv[1])
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps({"texts": texts, "components": components}, ensure_ascii=False))
    print(f"{len(components)} components, {len(texts)} distinct texts, {output.stat().st_size // 1024} KiB")


if __name__ == "__main__":
    main()
