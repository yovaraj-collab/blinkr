<p align="center">
  <img src="docs/banner.svg" alt="Blinkr. Small enough for a floppy disk. Smart enough to skip ads." width="100%">
</p>

<p align="center">
  <b><a href="https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.2-win.zip">Windows</a></b> ·
  <b><a href="https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.3-linux-x86_64.tar.gz">Linux</a></b> ·
  <b><a href="https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.5.apk">Android</a></b> ·
  <a href="#portable-take-it-with-you">Portable</a> ·
  <a href="#fewer-ads">Fewer ads</a> ·
  <a href="#change-your-dns-from-the-toolbar">DNS</a> ·
  <a href="#one-file-three-lanes">Fast downloads</a> ·
  <a href="#on-linux-too">On Linux</a> ·
  <a href="#on-your-phone-too">On your phone</a> ·
  <a href="#leave-the-app-keep-the-music">Background play</a> ·
  <a href="#turn-a-site-into-an-app">Sites as apps</a> ·
  <a href="#how-it-fits-in-3-mb">How it works</a> ·
  <a href="docs/GUIDE.md">Full guide</a>
</p>

**Small enough for a floppy disk. Smart enough to skip ads.** Blinkr is a tiny web browser for Windows and Linux, where it is
portable, and for Android 10 and newer.

- **Floppy-disk small.** The whole Windows download is 1.4 MB. A floppy disk held 1.44. Linux takes 2.2 MB and
  Android 2.8 MB.
- **Pocket portable.** One program, no installer, on Windows and Linux. It lives in any folder or on a USB stick.
- **Skips ads on some popular sites.** On from the first start, using Brave's open-source engine and lists that update by themselves.
- **DNS on the toolbar.** 16 options behind one button. The change applies to Blinkr only, not to the rest of your PC or phone.
- **Multithreaded downloads.** Up to three connections pull one large file, when the site allows it.

It is written in Rust, with Kotlin for the Android screens. Websites are shown by the web engine that is already on your
device: Microsoft Edge WebView2 on Windows, Android System WebView on Android. On Linux it is WebKitGTK, the web engine that Linux
systems provide.

![Blinkr's home page with the Stargaze wallpaper: tabs across the top, a clock, a search box and bookmarks](docs/home.jpg)

## Portable: take it with you

```text
Any folder or USB stick
├── Blinkr.exe      the whole browser (on Linux: blinkr)
└── Blinkr Data     your bookmarks, history, tabs and settings
```

- **No installer and no administrator rights.** Unzip and open.
- **To move it,** copy both to another folder, stick or PC.
- **To remove it,** delete both. The Windows registry is not touched unless you make Blinkr your default browser.

On another Windows PC you will need to sign in to websites again, because the engine locks cookies to one Windows account. On
Linux cookies travel with the folder and are not encrypted, so look after your USB stick. If the folder can't be written to,
Blinkr keeps its data in `%LOCALAPPDATA%\Blinkr` or `~/.local/share/blinkr` instead.

## On Linux too

![Blinkr on Linux with the Ink wallpaper and the list of DNS services open at the shield button](docs/linux.jpg)

[Blinkr for Linux](https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.3-linux-x86_64.tar.gz) is a 2.2 MB download for 64-bit PCs with
Ubuntu 22.04, Debian 12, Mint 21 or newer, and other systems of that age. It works like the Windows version:

- **Skips ads on some sites**, with the same engine and lists.
- **The same 16 DNS options** on the toolbar.
- **Three connections per file** for big downloads, with pause and resume.
- **Blink tabs, private windows, memory meter, reader mode, bookmark import** and the same calculated wallpapers.
- **A sandbox** that keeps web pages away from your files, where the system has bubblewrap.

It uses more memory than on Windows. Sites with copy protection such as Netflix do not play, most systems cannot make video calls
in it, and it has no picture-in-picture or password saving. The complete source is in [`linux/`](linux).

## On your phone too

| | | |
| :---: | :---: | :---: |
| ![The list of DNS services on Android, with AdGuard selected](docs/android-dns.jpg) | ![The home page on Android with the Chola empire wallpaper](docs/android-chola.jpg) | ![The home page on Android with the Dusk wallpaper](docs/android-dusk.jpg) |
| **DNS behind the shield** | **Chola empire** | **Dusk** |

[Blinkr for Android](https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.5.apk) is a 2.8 MB app for Android 10 and newer.

- **Skips ads on some sites**, so you get to the page or the video sooner.
- **Music and videos play on** when you leave the app, with Android Auto for the car. New in 0.6.5, and shown below.
- **The same 16 DNS options** for Blinkr only, all encrypted except System.
- **Three connections per file** for big downloads, with a notification when they are ready.
- **Any site as an app** on your Home screen, with the site's own icon.
- **Private and Blink tabs** that stay out of screenshots.
- **Reader mode, find in page, desktop site, bookmarks, history** and the same calculated wallpapers.

### Leave the app, keep the music

<p align="center"><img src="docs/android-music.jpg" width="250" alt="A music site in Blinkr on Android that plays a song"></p>

Music and the sound of videos play on when you open another app, switch to another tab or turn the screen off. Pause, play and skip
from the notification, the lock screen or your headphones. You can turn this off in **Settings > Music and videos**, and a private
tab never shows what it plays.

**In the car,** Android Auto shows what is playing, with the buttons on the car screen. The car gets the sound and the controls, not the
video. Android Auto hides media apps from outside the Play Store until you allow them, once:

1. On your phone, open the Android Auto settings and tap **Version**.
2. Tap **Version and permission info** ten times and confirm.
3. Open the menu in the top corner, choose **Developer settings** and turn on **Unknown sources**.

The picture shows a demo site. Sites change, and some may stop playing when you leave them.

### Turn a site into an app

| | | |
| :---: | :---: | :---: |
| ![The Install app panel with the icon and name of the site, and the buttons Install and Add shortcut](docs/android-install.jpg) | ![A Home screen with three sites installed as apps: Tides, Recipes and Bus times](docs/android-apps.jpg) | ![The installed site Tides in its own window, with a status bar in its own dark blue and no address box](docs/android-site.jpg) |
| **1. Tap Install app in the menu** | **2. Find it on your Home screen** | **3. Open it like any app** |

An installed site has its own icon, its own window without an address box, and its own card among your recent apps. Ad skipping, your
DNS choice, sign-ins and downloads work there as in the browser. Pull down to reload. When the site leads to another one, a bar on
top shows where you are and takes you back. **Add shortcut** puts a page on the Home screen that opens in a normal tab.

The pictures show demo sites. Your phone may add a small Blinkr mark to the icon, and installed sites cannot send notifications.
Some phones first want you to allow **Home screen shortcuts** for Blinkr in Android's settings, and Blinkr tells you when that seems to be the case.

The memory meter, sidebar tabs and bookmark import are only in the Windows and Linux versions. The complete source is in
[`android/`](android).

## Fewer ads

On some popular sites Blinkr takes the ads out before you see them, including ads that come before a video. There is nothing to add
or set up.

It works the way Brave does. The engine is [Brave's own open-source one](https://github.com/brave/adblock-rust), and the
rules are the public lists of uBlock Origin and EasyList. The lists update by themselves, so when a site changes
something, the fix can reach you without a new version of Blinkr. The same lists stop many trackers.

You can turn it off in Settings > Privacy. Some sites work against ad blockers, so an ad may still get through at times
(see [Good to know](#good-to-know)).

## Change your DNS from the toolbar

A DNS service turns a site's name into its address, and some of them block ads, trackers or harmful sites on the way. In most
browsers that choice is deep in the settings. In Blinkr it is a page in the first-run tour and a shield button at the top of
the window.

| You want | Pick |
| --- | --- |
| Fewer ads and trackers | **AdGuard**, selected at first |
| Protection from harmful sites | **Quad9**, **CleanBrowsing** or **OpenDNS** (phishing) |
| No adult sites | **Cloudflare Family** or **CleanBrowsing Family** |
| No filter | **Cloudflare**, **Google**, **Control D**, **Yandex** or **DNS.SB** |
| Something else | **NextDNS**, **AliDNS**, **Gcore**, or **Custom** with your own address |
| What your device uses | **System** |

Every option but System is encrypted (DNS-over-HTTPS), and the choice affects only Blinkr. Open pages reload when you change it.

![The DNS page of the first-run tour, with AdGuard selected](docs/dns.jpg)

## One file, three lanes

Many sites limit the speed of each connection. Blinkr opens up to three for one large file, collects a part through each, and
puts them together on your device. This is on from the start and works when the site allows it.

| 24 MB file, server limited to 3 MB/s per connection | Time |
| --- | --- |
| One connection | 8.5 s |
| Three connections | **2.9 s** |

That was a lab test of the technique in the Chromium engine. The Linux version does the same with code of its own. A site that already fills your line will not get faster.

When a file is ready, a small card tells you, with a button to open it.

## A tab that closes itself

Press <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>B</kbd> on a computer, or the button on the main page, and you get a **Blink tab**. A Blink tab keeps no history and counts down on the tab itself. After 10 minutes it is gone, and its cookies go with the last one. You can set it to 5, 10, 30 or 60 minutes.

Use it for the gift you are looking up, the one-time login, or the search you don't want suggested back to you.

![A Blink tab on the Chola empire wallpaper, showing 10 minutes left](docs/blink.jpg)

## Wallpapers made of maths

There is not one picture file behind these. Each wallpaper is calculated by [`src/scene.rs`](src/scene.rs), in about 340
lines, so they add almost nothing to the exe. **Chola empire** is a sunset over the fleet
that sailed from South India a thousand years ago, beside a tower like the one Rajaraja I built at Thanjavur. The letters in the
stone are the opening of his own inscriptions there:

> திருமகள் போலப் பெருநிலச் செல்வியுந் தனக்கே யுரிமை பூண்டமை மனக்கொள
>
> *That the goddess of the great earth had become his, just as the goddess of fortune had.*

| | | |
| :---: | :---: | :---: |
| ![Dusk](docs/dusk.jpg) | ![Moon dunes](docs/dunes.jpg) | ![Reef](docs/reef.jpg) |
| **Dusk** | **Moon dunes** | **Reef** |
| ![Ink](docs/ink.jpg) | ![Chola empire](docs/chola.jpg) | ![Tide, in light mode](docs/tide.jpg) |
| **Ink** | **Chola empire** | **Tide**, in light mode |

Stargaze is the one at the top of this page. Twelve theme colours go with them, in dark or light.

## What else is in the Windows and Linux versions

![The Tabs and memory page in Settings, with the memory in use, a memory limit and the time until idle tabs sleep](docs/memory.jpg)

- **A memory meter** beside the address box. Click it to put other tabs to sleep
- **Sleeping tabs** and a memory limit you set
- **Tabs across the top**, or in a sidebar if you prefer
- **Reader mode** (<kbd>F9</kbd>) and, on Windows, **picture-in-picture** (<kbd>Alt</kbd> <kbd>P</kbd>)
- **Private windows**, that keep nothing when you close them
- **A Home button** that opens google.com at first, and any website or Blinkr's own page if you change it
- **Bookmark import** from Chrome, Edge, Brave, Vivaldi and Opera, and on Linux from Firefox
- **Five search engines:** Google, DuckDuckGo, Bing, Brave and Startpage

<details>
<summary><b>Keyboard shortcuts</b></summary>

| Keys | Action |
| --- | --- |
| Ctrl+T, Ctrl+W, Ctrl+Shift+T | New tab, close, reopen |
| Ctrl+Tab, Ctrl+1 to 9 | Switch tab |
| Ctrl+L | Address box |
| Ctrl+Shift+B, Ctrl+Shift+N | Blink tab, private window |
| Alt+Home, Alt+Left, Alt+Right, F5 | Home, back, forward, reload |
| Ctrl+D, Ctrl+Shift+O | Bookmark this page, all bookmarks |
| Ctrl+H, Ctrl+J, Ctrl+comma | History, downloads, settings |
| Ctrl+F, Ctrl+P | Find, print |
| F9, Alt+P | Reader mode, picture-in-picture (Windows) |
| Ctrl+B, Ctrl+Shift+S, F11 | Bookmarks bar, sleep other tabs, full screen |

</details>

## Get started

### On Windows

1. Download [blinkr-0.6.2-win.zip](https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.2-win.zip) and unzip it into a folder you can write to.
2. Open `Blinkr.exe`. A four-page tour asks for a look, a DNS service, a Home page and your name.

You need 64-bit Windows 10 or 11. The exe is signed with my own certificate, which Windows does not know, so
SmartScreen may warn you the first time: choose **More info**, then **Run anyway**.

To check that your download is the original, run `Get-FileHash blinkr-0.6.2-win.zip` in PowerShell and compare the result:

```text
b2196a16d7a737746d8f532e3d6e5d41e7b627f6f2779b7f3535c538b696304a
```

If you made Blinkr your default browser, press Remove in Settings > General before you delete it.

### On Linux

1. Download [blinkr-0.6.3-linux-x86_64.tar.gz](https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.3-linux-x86_64.tar.gz) and unpack it into any folder of yours.
2. Add the web engine and the parts that videos need, if you don't have them. Blinkr tells you when something is missing.
3. Double-click `blinkr`, or type `./blinkr` in a terminal in that folder.

| Linux | Command |
| --- | --- |
| Ubuntu, Debian, Mint | `sudo apt install libwebkit2gtk-4.1-0 gstreamer1.0-plugins-bad gstreamer1.0-libav` |
| Fedora | `sudo dnf install webkit2gtk4.1 gstreamer1-plugins-bad-free gstreamer1-plugin-openh264` |
| Arch, Manjaro | `sudo pacman -S webkit2gtk-4.1 gst-plugins-good gst-plugins-bad gst-libav` |
| openSUSE | `sudo zypper install libwebkit2gtk-4_1-0 gstreamer-plugins-bad gstreamer-plugins-libav` |

To check that your download is the original, run `sha256sum blinkr-0.6.3-linux-x86_64.tar.gz` and compare the result:

```text
174304a6b3f4a42cc69a964f5b6c310d04b939e7717912469c85c489530b07c0
```

To update, replace the file `blinkr` and keep the `Blinkr Data` folder.

### On Android

1. On your phone, download [blinkr-0.6.5.apk](https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.5.apk) and open the file.
2. Android asks you to allow installs from your browser the first time. Allow it, then press **Install**.

You need Android 10 or newer, on a phone or tablet with an ARM processor, which nearly all have. The app is not in the Play
Store, so Play Protect may offer to check it. Keep **Android System WebView** up to date in the Play Store, because skipping
ads and private tabs need a recent version.

To update, install the new file over the old app. Your bookmarks, tabs and settings stay. The SHA-256 of this version is:

```text
4db0878f633623ffb85acdfcbd998d1b498dec6a212cbcae4a9310f74ee88038
```

## How it fits in 3 MB

A browser has two halves: a shell (window, tabs, menus) and an engine that turns web pages into pixels. The engine is the
enormous half, and Windows already has one. Blinkr brings only the shell.

```mermaid
flowchart LR
  subgraph exe["Blinkr.exe, about 3 MB"]
    ui["Window, tabs, menus<br>native Rust and Win32"] --> app["State and<br>one event queue"]
  end
  app <--> engine["Edge WebView2<br>already in Windows"]
  app <--> data[("Blinkr Data<br>beside the exe")]
  engine <--> web(("The web"))
```

- **No web page draws the interface.** Rust paints the tabs, menus, settings and tour straight onto the window.
- **The engine starts late.** On Blinkr's own pages, before any site is open, no WebView2 process is running.
- **Reopened tabs cost almost nothing.** Each is only a title and an address until you click it.

The Linux version is built the same way, on GTK and WebKitGTK. As that engine has no DNS setting, the choice runs through a small
proxy inside Blinkr. [`linux/HOW-IT-WORKS.md`](linux/HOW-IT-WORKS.md) explains the parts and how to build it.

The Android app works the same way too. It shares the Rust code for ad rules, addresses and wallpapers, draws its own screens in
Kotlin, and leaves the pages to Android System WebView. Its DNS choice runs through a small proxy inside the app. See
[`android/README.md`](android/README.md) for the parts and how to build it.


## Good to know

- Blinkr is young, and has not been tried on many different PCs and phones yet. The Linux version is
  the newest. If something breaks on yours, please open an
  issue.
- It has no extensions, accounts, sync, automatic updates or languages other than English. That is the same on all three systems.
- Ad skipping works on some sites and not on others. Some sites work against ad blockers or do not allow skipping their ads, and
  they change often. An ad may get through, a video may start late, or you may see a warning. In Settings > Privacy you can update the
  lists or turn the feature off.
- The filter lists come from GitHub after the first start and are checked every six hours. uBlock Origin's lists can change
  how scripts on a site run. That is how fixes arrive quickly, and it means trusting that project.
- WebView2 has no official DNS setting, so Blinkr writes your choice into the engine's own file. A future WebView2 update
  could affect that, and the engine ignores the choice on company-managed PCs and with Windows parental controls.
- Private windows and tabs and Blink tabs keep traces off your device. They don't make you anonymous to websites or your network.

## Licence

© 2026 Yova. Blinkr's own code is under the [MIT licence](LICENSE): use it, change it and share it, as long as the copyright and
licence notices stay with it. The Blinkr name and logo are not part of that. Please ask first if you want to use them for a changed
version or for something else.

Ad blocking uses [adblock-rust](https://github.com/brave/adblock-rust) by Brave, under the Mozilla Public License 2.0. The
filter lists belong to the uBlock Origin and EasyList projects. Blinkr downloads them and does not include them. Blinkr is
independent: Google, Brave, uBlock Origin and EasyList are not connected with it.

Parts of Blinkr follow the source of [Madify](https://github.com/madriztra/Madify-Source) by madriztra, under the MIT
licence. That and the other notices are in [`THIRD-PARTY.txt`](THIRD-PARTY.txt), and for Linux in
[`linux/THIRD-PARTY.txt`](linux/THIRD-PARTY.txt).

---

Made by [Yova](https://www.linkedin.com/in/yovaraj) · [yovaraj@gmail.com](mailto:yovaraj@gmail.com)
