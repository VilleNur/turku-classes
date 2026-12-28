#!/usr/bin/env bash
# Builds the phone app. The timetable logic is the shared program in ../core, built for Android.
#   ./build.sh            build only
#   ./build.sh install    build and install on the phone connected by USB
#   ./build.sh test       build it as a second app (fi.todayclasses.test) for testing; not installed
#   ./build.sh check      run the app's tests and Android's own checks
#   ./build.sh release    build and publish on GitHub, where Obtainium finds it; asks first
# The tools live in ~/Android (JDK, SDK, NDK and a separate Rust); nothing comes from the system.
set -euo pipefail
cd "$(dirname "$0")"
stop() { echo "$*" >&2; exit 1; }
# The certificate of the release key (public, it is in every released app). Phones accept an update
# only with the same one, so a release signed with anything else must never go out.
release_cert=9b482bfd4067647c1c0fc32990258b4869084673d9db88ac2bcdb7710618045e
# One version number for the program, the Plasma widget and the phone app.
version=$(sed -n 's/^version = "\(.*\)"/\1/p' ../core/Cargo.toml | head -n 1)
if [[ ${1:-} == release ]]; then
    # Checked before the long build: the release must be made from what is on GitHub.
    tag=v$version remote=$(git remote | head -n 1)
    [[ -z $(git status --porcelain) ]] || stop "Commit the changes first."
    git fetch --quiet --tags "$remote" "+refs/heads/main:refs/remotes/$remote/main" || stop "Could not reach $remote."
    [[ $(git rev-parse HEAD) == $(git rev-parse "refs/remotes/$remote/main") ]] || stop "GitHub has another version. Run todayclasses-sync push first."
    [[ -z $(git ls-remote "$remote" "refs/tags/$tag") ]] || stop "$tag is already released. Raise the version in core/Cargo.toml and linux/plasmoid/metadata.json."
    grep -q "\"Version\": \"$version\"" ../linux/plasmoid/metadata.json || stop "The version in linux/plasmoid/metadata.json is not $version."
fi
A=$HOME/Android
export JAVA_HOME=$A/jdk ANDROID_HOME=$A/Sdk RUSTUP_HOME=$A/rustup CARGO_HOME=$A/cargo PATH=$A/cargo/bin:$A/jdk/bin:$PATH
ndk=$(ls -d "$ANDROID_HOME"/ndk/*/ | sort -V | tail -1)toolchains/llvm/prebuilt/linux-x86_64/bin
t=aarch64-linux-android
export CC_aarch64_linux_android=$ndk/${t}31-clang AR_aarch64_linux_android=$ndk/llvm-ar
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$ndk/${t}31-clang
# Error messages hold the paths of source files; without this, also the name of whoever built the app.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384 --remap-path-prefix=$HOME=/build"
export CFLAGS_aarch64_linux_android="-ffile-prefix-map=$HOME=/build"
echo "sdk.dir=$ANDROID_HOME" > local.properties
if [[ ${1:-} == check ]]; then exec ./gradlew --console=plain -q testDebugUnitTest lintRelease; fi
cargo build --release --locked --manifest-path ../core/Cargo.toml --target $t --target-dir build/rust
install -Dm755 build/rust/$t/release/todayclasses app/src/main/jniLibs/arm64-v8a/libtodayclasses.so
mkdir -p app/src/main/assets
cargo metadata --locked --format-version 1 --filter-platform $t --manifest-path ../core/Cargo.toml | python3 licences.py > app/src/main/assets/licences.txt
test=(); [[ ${1:-} != test ]] || test=(-PtestApp)
./gradlew --console=plain -q "${test[@]}" assembleRelease
apk=app/build/outputs/apk/release/app-release.apk
ls -lh $apk
# A release is public: nothing in it may tell whose computer it was built on.
if unzip -p $apk | grep -aF "$HOME" >/dev/null; then stop "The app contains paths from $HOME."; fi
cert=$("$(ls -d "$ANDROID_HOME"/build-tools/*/ | sort -V | tail -1)apksigner" verify --print-certs $apk | sed -n 's/.*certificate SHA-256 digest: //p' | head -n 1)
if [[ $cert == "$release_cert" ]]; then echo "Signed with the release key."; else echo "Signed with this computer's own key."; fi
if [[ ${1:-} == install ]]; then
    "$ANDROID_HOME/platform-tools/adb" install -r $apk || stop "Not installed; the app on the phone is as it was. If it says INSTALL_FAILED_UPDATE_INCOMPATIBLE,
that app was signed with another key: see \"Moving from 3.0 to 3.1\" in README.md before removing anything."
fi
if [[ ${1:-} == release && $cert != "$release_cert" ]]; then stop "This is not signed with the release key, so nobody could update to it. See \"The release key\" in README.md."; fi
if [[ ${1:-} == release ]]; then
    file=build/turku-classes-$version.apk
    cp $apk "$file"
    last=$(git tag --list 'v*' --sort=-v:refname | head -n 1)
    notes=$(if [[ $last ]]; then git log --format='- %s' "$last..HEAD"; else echo "First release of the phone app."; fi)
    if [[ -f ../docs/releases/$version.md ]]; then notes=$(<"../docs/releases/$version.md"); fi
    repo=$(git remote get-url "$remote") page=${repo%.git}
    notes+="

**Install on Android 12 or newer:** add \`$page\` in [Obtainium](https://github.com/ImranR98/Obtainium), which also offers updates, or download the \`.apk\` file below and open it. Steps are in the [Android guide]($page/blob/main/android/README.md#install-and-update)."
    printf '\n%s\n\nRelease %s with %s to %s?\n' "$notes" "$tag" "$(basename "$file")" "$repo"
    read -rp "Everyone who can see that repository can download it. [y/N] " yes
    [[ $yes == [Yy]* ]] || stop "Nothing was published."
    gh release create "$tag" "$file" -R "$repo" --target "$(git rev-parse HEAD)" --title "Turku Classes $version" --notes "$notes"
fi
