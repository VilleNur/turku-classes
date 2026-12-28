# Turku Classes for Android

A phone app and home screen widget for Android 12 or newer, arm64.

The timetable logic is the shared Rust program in [`../core`](../core/README.md), built for Android and packed as `libtodayclasses.so`. The app starts it and reads its JSON, so fixes to the timetable code help the computer and the phone alike.

## Install and update

[Obtainium](https://github.com/ImranR98/Obtainium) installs the app from this repository's releases and finds new versions.
No GitHub account is needed.

1. Install Obtainium, for example from F-Droid.
2. In Obtainium, choose **Add app**, paste `https://github.com/VilleNur/turku-classes` as the **App source URL** and press **Add**.
3. Press **Install**. The first time, Android asks whether Obtainium may install apps: allow it and go back. Google Play
   Protect may also warn that it doesn't know the app, because it isn't in the Play Store.
4. Open Turku Classes and add your calendar link in its settings.

New versions show up under **Apps** in Obtainium. Your links and courses stay when the app is updated. You can also download the
`.apk` file from the [releases page](https://github.com/VilleNur/turku-classes/releases) and open it.

### Moving from 3.0 to 3.1

Version 3.1 is signed with a new key, so Android refuses it as an update to 3.0. The old app must be removed once, and
**that deletes its calendar links and settings**. Later versions update as usual.

1. In Turku Classes 3.0, open the settings and press **Copy code** under *Other devices*. The code has your hidden and added courses.
   Paste it somewhere safe, such as a note, because the clipboard may be emptied.
2. Get your calendar links again from your school's timetable service, or from where you saved them. The app never shows a link
   in full, and the code doesn't have it.
3. Uninstall Turku Classes in Android.
4. Install it again in Obtainium.
5. Add your calendar links, choose their colours and reminders, and then press **Paste code** under *Other devices*.

## Build

```bash
./build.sh            # build
./build.sh install    # build and install on the phone connected by USB (USB debugging on)
./build.sh test       # build a second app, fi.todayclasses.test, for testing beside the real one
./build.sh check      # run the app's tests and Android's own checks
./build.sh release    # build and publish a release on GitHub; asks first
```

| File | What it does |
|---|---|
| `Core.kt` | Asks the Rust program and reads its answers |
| `Program.kt` | Starts a program and stops it if it takes too long |
| `MainActivity.kt` | Day list, settings, calendars, adding and hiding courses |
| `Colours.kt` | The calendars' colours, the same as in the Plasma widget |
| `Widget.kt` | Home screen widget |
| `Updates.kt` | Download every 30 minutes, redraw when a class starts or ends and at midnight |
| `Notices.kt`, `Reminders.kt` | Reminders before class (they wake a sleeping phone) and timetable changes |
| `Alarms.kt` | Alarms at an exact time, or a little later if the phone doesn't allow them |

- `build.sh` expects its tools in `~/Android`: a JDK in `jdk/`, the Android SDK with an NDK in `Sdk/`, and a separate Rust with the
  `aarch64-linux-android` target in `rustup/` and `cargo/`.
- The version comes from `core/Cargo.toml`. Raise it there and in `linux/plasmoid/metadata.json` before a release: phones only
  install a higher one. A push alone doesn't update anyone's phone, a release does.
- `licences.py` writes the licences of the libraries into the app (Settings > Licences).
- After an install the phone shows the home screen; that is not a crash.
- To test without real data, install the test app with `adb install -r -g` and give it `file:///data/local/tmp/...ics` as
  the link. It can be read and changed with `adb shell run-as fi.todayclasses.test`. Uninstall it afterwards.
- Android asks once whether the app may show notifications. Without that there are no reminders; Settings says so. On Android 12 exact
  alarms can also be forbidden: reminders may then be late, and Settings says that too.
- What a release says on GitHub comes from `docs/releases/<version>.md`, or without that file from the commit messages.
- The library versions are exact, Gradle itself is checked against a fixed checksum, and Rust builds exactly what `Cargo.lock` says.

## The release key

Android accepts an update only if it is signed with the same key as the installed app, so all releases must use one key, and losing it
means that everyone has to remove the app once more. Building for your own phone works without it; `build.sh release` doesn't.

- **It stays outside this repository.** The build reads `~/.config/turku-classes-signing/keystore.properties`, or the file
  named in `TURKU_CLASSES_SIGNING`. It has the lines `storeFile` (full path), `storePassword`, `keyAlias` and `keyPassword`. Only you should be able to
  open it (mode 0600).
- **Never print or commit it.** Git ignores the usual file names, but that is only a safety net.
- **Back up the whole folder** in an encrypted place that is not this computer, and try once that the copy opens:
  `keytool -list -keystore release.p12` must show the same SHA-256 as `release_cert` in `build.sh`.
- `build.sh release` compares the finished app's certificate with `release_cert` and stops if it is another one.
- The test app never uses this key.
