#!/bin/sh
# Prepares a release: raises the version, builds and checks the signed APK, pushes the version
# commit and creates a draft release on GitHub. Nothing is public until you publish the draft.
#   scripts/release.sh 0.2.0
# If it stops halfway, run it again with the same version.
set -eu

# SHA-256 of the release certificate. Phones only install an update signed with the same key.
CERTIFICATE=00e6dcb6e843f3d1a7d5ae2b655912588f907424847269b80b041f96376415fa
ROOT=$(cd "$(dirname "$0")/.." && pwd)
cd "$ROOT"
GRADLE_FILE=android/app/build.gradle.kts
BUILT_APK=android/app/build/outputs/apk/release/app-release.apk

fail() {
    echo "release: $1" >&2
    exit 1
}

version=${1:-}
echo "$version" | grep -Eqx '(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}' || {
    echo "usage: $0 <version>, such as 0.2.0" >&2
    exit 2
}
tag="v$version"

# ---- Is everything ready? ----

[ -f android/keystore.properties ] || fail "android/keystore.properties is missing; see README.md"
[ "$(git branch --show-current)" = main ] || fail "switch to main first"
[ -z "$(git status --porcelain)" ] || fail "commit or stash your changes first"
git fetch --quiet --tags origin
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || fail "main differs from origin/main; pull or push first"
gh auth status >/dev/null 2>&1 || fail "log in first: gh auth login"

current=$(sed -n 's/^ *versionName = "\(.*\)"$/\1/p' "$GRADLE_FILE")
code=$(sed -n 's/^ *versionCode = \([0-9]*\)$/\1/p' "$GRADLE_FILE")
[ -n "$current" ] && [ -n "$code" ] || fail "no versionName or versionCode in $GRADLE_FILE"
[ "$(printf '%s\n%s\n' "$current" "$version" | sort -V | tail -1)" = "$version" ] || fail "$version is older than $current"
# Also finds drafts, which have no tag yet.
releases=$(gh release list --limit 1000 --json tagName --jq '.[].tagName')
if echo "$releases" | grep -Fqx "$tag" || git rev-parse --quiet --verify "refs/tags/$tag" >/dev/null; then
    fail "$tag already exists on GitHub, maybe as a draft"
fi

ci=$(gh run list --workflow ci.yml --commit "$(git rev-parse HEAD)" --limit 1 --json status,conclusion --jq '.[] | .status + " " + .conclusion')
[ "$ci" = "completed success" ] || fail "CI has not passed on this commit (${ci:-no run found})"

# ---- Version, build, checks ----

work=$(mktemp -d)
committed=no
clean_up() {
    rm -rf "$work"
    [ "$committed" = yes ] || git checkout --quiet HEAD -- "$GRADLE_FILE"
}
trap clean_up EXIT
trap 'exit 1' HUP INT TERM

if [ "$version" != "$current" ]; then
    code=$((code + 1))
    sed -e "s/^\( *versionName = \).*/\1\"$version\"/" -e "s/^\( *versionCode = \).*/\1$code/" "$GRADLE_FILE" >"$work/gradle"
    cat "$work/gradle" >"$GRADLE_FILE"
fi

echo "Building $version (versionCode $code)…"
(cd android && ./gradlew --quiet assembleRelease)

sdk=${ANDROID_HOME:-$(sed -n 's/^sdk\.dir=//p' android/local.properties)}
tools=$(find "$sdk/build-tools" -mindepth 1 -maxdepth 1 | sort -V | tail -1)
"$tools/apksigner" verify --print-certs "$BUILT_APK" >"$work/certificates"
signer=$(sed -n 's/^Signer #1 certificate SHA-256 digest: //p' "$work/certificates")
[ "$signer" = "$CERTIFICATE" ] || fail "the APK is not signed with the release key"
"$tools/aapt2" dump badging "$BUILT_APK" >"$work/badging"
grep -q "^package: .* versionCode='$code' versionName='$version' " "$work/badging" || fail "the APK does not say it is $version ($code)"

apk="$work/holypdf-$version.apk"
cp "$BUILT_APK" "$apk"
checksum=$(shasum -a 256 "$apk" | cut -d ' ' -f 1)

# ---- Release notes, from the commits since the last release ----

last=$(git describe --tags --abbrev=0 --match 'v*')
section() { # <title> <commit type>
    lines=$(git log --reverse --format=%s "$last..HEAD" | sed -nE "s/^$2(\([^)]*\))?!?: /- /p")
    [ -z "$lines" ] || printf '## %s\n\n%s\n\n' "$1" "$lines"
}
{
    section New feat
    section Fixed fix
    section Faster perf
    # shellcheck disable=SC2016 # The backticks are Markdown.
    printf 'SHA-256 of the APK: `%s`\n' "$checksum"
} >"$work/notes.md"

# ---- Push and draft ----

if [ "$version" != "$current" ]; then
    git commit --quiet -m "chore: release $version" -- "$GRADLE_FILE"
fi
committed=yes
git push --quiet origin main
gh release create "$tag" "$apk" --draft --target "$(git rev-parse HEAD)" --title "HolyPDF $version" --notes-file "$work/notes.md"

cat <<END

The draft is ready. Before you publish it:
  1. Install its APK over the version on your phone, and try the app.
  2. Edit the notes on GitHub, so they make sense to people who use the app.
  3. Wait for CI on the version commit.
Then: gh release edit $tag --draft=false --latest
END
