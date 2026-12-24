# Blinkr for Android

The Android version of [Blinkr](https://yova.gamer.gd/blinkr), a small browser by [Yova](https://www.linkedin.com/in/yovaraj). It runs on Android 10 and newer.

- Skips YouTube ads, without the wait YouTube puts in their place (`core/src/start.js`), and blocks ads and trackers with the engine that Brave uses (`adblock`), on by default
- Lets you choose who looks up site addresses: 14 encrypted DNS services, your own server, or the phone's setting
- Downloads a file over three connections when the site allows it, and tells you when it is ready
- Private tabs, and Blink tabs that close themselves
- Reader mode, find in page, desktop site, bookmarks, history, wallpapers and themes

Pages are shown by Android System WebView, which every phone already has. That is why the app is under 3 MB.

## How it is made

| Part | Where | What it does |
| --- | --- | --- |
| Rust core | `core/` | Ad rules, YouTube scripts, address box, wallpapers. Mostly the same code as Blinkr for Windows |
| App | `app/src/main/java/` | Tabs, pages, DNS, downloads, settings. Kotlin, with no interface library |

DNS works through a small proxy inside the app, on 127.0.0.1. It looks names up over HTTPS with the service you chose and passes the traffic on. Encrypted pages stay encrypted on the way through. With "System" the proxy is off.

## Build it

You need JDK 17 or newer, the Android SDK (platform 36), the Android NDK (28 or newer), Gradle 8.13 or newer, and Rust with these targets:

```
rustup target add aarch64-linux-android armv7-linux-androideabi
```

Then, on Linux:

```
export ANDROID_HOME=/path/to/sdk
export ANDROID_NDK_HOME=/path/to/ndk
./build-core.sh
gradle :app:assembleRelease
```

The APK is in `app/build/outputs/apk/release/`.

To sign it, put `key.properties` and the key file beside this README before the last step:

```
file=blinkr.jks
alias=blinkr
password=...
```

Every update must be signed with the same key, or phones refuse to install it over the old version. Never upload the key or `key.properties`. `.gitignore` already leaves them out.

Tests: `gradle :app:testDebugUnitTest`, and `cargo test --lib` in `core/`.

## Licences of the parts

See `app/src/main/assets/licenses.txt`. The app shows the same text under Settings, About.
