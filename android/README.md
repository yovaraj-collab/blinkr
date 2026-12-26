# Blinkr for Android

The Android version of [Blinkr](https://yova.gamer.gd/blinkr), a small browser by [Yova](https://www.linkedin.com/in/yovaraj). It runs on Android 10 and newer.

- Skips YouTube ads, without the wait YouTube puts in their place (`core/src/start.js`), and blocks ads and trackers with the engine that Brave uses (`adblock`), on by default
- Lets you choose who looks up site addresses: 14 encrypted DNS services, your own server, or the phone's setting
- Downloads a file over three connections when the site allows it, and tells you when it is ready
- Plays on in the background: music and the sound of videos go on when you leave Blinkr or turn the screen off, with controls in the notification, on the lock screen and in Android Auto
- Installs a site as an app: its own name and icon on the Home screen, and a window without the address box
- Private tabs, and Blink tabs that close themselves
- Reader mode, find in page, desktop site, bookmarks, history, wallpapers and themes

Pages are shown by Android System WebView, which every phone already has. That is why the app is under 3 MB.

## How it is made

| Part | Where | What it does |
| --- | --- | --- |
| Rust core | `core/` | Ad rules, YouTube scripts, address box, wallpapers. Mostly the same code as Blinkr for Windows |
| App | `app/src/main/java/` | Tabs, pages, DNS, downloads, settings. Kotlin, with no interface library |

DNS works through a small proxy inside the app, on 127.0.0.1. It looks names up over HTTPS with the service you chose and passes the traffic on. Encrypted pages stay encrypted on the way through. With "System" the proxy is off.

An installed site is a pinned shortcut that opens `SiteActivity`. Everything it needs to know, from the site's web app manifest, travels in the shortcut (`Sites.kt`). Launchers may draw a small Blinkr mark on the icon.

Background play has three parts. `assets/sound.js` runs in every page and tells the app what plays. `Root` in `Shell.kt` does not pass on that the window is gone while something plays, so neither the web engine nor the site stops it. `Play.kt` holds the media session, the notification and the service that keeps the app alive, and answers Android Auto. Only Android, Google's car and watch apps, and apps signed with the same key get an answer.

Room for the system bars and the keyboard is kept free by the window itself, and `Root` in `Shell.kt` takes it out of what the web engine hears. Android System WebView 144 and newer passes that room on to pages, which would otherwise leave it free a second time.

Android Auto shows media apps from outside the Play Store only when "Unknown sources" is on in its developer settings: in the Android Auto settings, tap "Version", then tap "Version and permission info" ten times, then open the menu at the top and choose "Developer settings".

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

For Google Play, make an app bundle instead. It also holds the library for Chromebooks, so add that target first:

```
rustup target add x86_64-linux-android
./build-core.sh arm64-v8a armeabi-v7a x86_64
gradle :app:bundleRelease
```

The bundle is in `app/build/outputs/bundle/release/`. Google Play refuses a `versionCode` that it has seen before.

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
