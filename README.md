<p align="center">
  <img src="docs/banner.svg" alt="Blinkr. Small enough for a floppy disk. Smart enough to skip [Y]Tube ads." width="100%">
</p>

<p align="center">
  <b><a href="https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.2.zip">Windows</a></b> ·
  <b><a href="https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.3.apk">Android</a></b> ·
  <a href="#portable-take-it-with-you">Portable</a> ·
  <a href="#[Y]tube-without-the-ads">[Y]Tube ads</a> ·
  <a href="#change-your-dns-from-the-toolbar">DNS</a> ·
  <a href="#one-file-three-lanes">Fast downloads</a> ·
  <a href="#on-your-phone-too">On your phone</a> ·
  <a href="#how-it-fits-in-3-mb">How it works</a> ·
  <a href="docs/GUIDE.md">Full guide</a>
</p>

**Small enough for a floppy disk. Smart enough to skip [Y]Tube ads.** Blinkr is a tiny web browser for Windows, where it is portable,
and for Android 10 and newer.

- **Floppy-disk small.** The whole Windows download is 1.4 MB. A floppy disk held 1.44. The Android app is 2.7 MB.
- **Pocket portable.** One exe, nothing to install. It lives in any folder or on a USB stick.
- **Skips [Y]Tube ads.** On from the first start, using Brave's open-source engine and lists that update by themselves.
- **DNS on the toolbar.** 16 options behind one button. The change applies to Blinkr only, not to the rest of your PC or phone.
- **Multithreaded downloads.** Up to three connections pull one large file, when the site allows it.

It is written in Rust, with Kotlin for the Android screens. Websites are shown by the Chromium engine that is already on your
device: Microsoft Edge WebView2 on Windows, Android System WebView on Android.

![Blinkr's home page with the Stargaze wallpaper: tabs across the top, a clock, a search box and bookmarks](docs/home.jpg)

## Portable: take it with you

```text
Any folder or USB stick
├── Blinkr.exe      the whole browser
└── Blinkr Data     your bookmarks, history, tabs and settings
```

- **No installer and no administrator rights.** Unzip and open.
- **To move it,** copy both to another folder, stick or PC.
- **To remove it,** delete both. The Windows registry is not touched unless you make Blinkr your default browser.

On another PC you will need to sign in to websites again, because the engine locks cookies to one Windows account. If the
folder can't be written to, Blinkr keeps its data in `%LOCALAPPDATA%\Blinkr` instead.

## On your phone too

| | | |
| :---: | :---: | :---: |
| ![The list of DNS services on Android, with AdGuard selected](docs/android-dns.jpg) | ![The home page on Android with the Chola empire wallpaper](docs/android-chola.jpg) | ![The home page on Android with the Dusk wallpaper](docs/android-dusk.jpg) |
| **DNS behind the shield** | **Chola empire** | **Dusk** |

[Blinkr for Android](https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.3.apk) is a 2.7 MB app for Android 10 and newer.

- **[Y]Tube without the ads, and without the wait.** [Y]Tube holds a video back for the length of the ads it planned, even when
  they are blocked. Blinkr asks for the video without ads from the start ([`start.js`](android/core/src/start.js)).
- **The same 16 DNS options** for Blinkr only, all encrypted except System.
- **Three connections per file** for big downloads, with a notification when they are ready.
- **Private and Blink tabs** that stay out of screenshots.
- **Reader mode, find in page, desktop site, bookmarks, history** and the same calculated wallpapers.

The memory meter, sidebar tabs, bookmark import and saved passwords are only in the Windows version. The complete source is in
[`android/`](android).

## [Y]tube without the ads

Blinkr takes the ads out before the video starts, so you press play and watch. There is nothing to add or set up.

It works the way Brave does. The engine is [Brave's own open-source one](https://github.com/brave/adblock-rust), and the
rules are the public lists of uBlock Origin and EasyList. The lists update by themselves, so when [Y]Tube changes
something, the fix can reach you without a new version of Blinkr. The same lists block ads and trackers on other sites.
[Y]Tube's "Experiencing interruptions?" note, its answer to a blocked ad, is hidden too.

Both parts have a switch in Settings > Privacy. [Y]tube works against ad blockers, so an ad may still get through at times
(see [Good to know](#good-to-know)).

![Privacy settings with switches for blocking ads and trackers and for skipping ads on [Y]tube](docs/privacy.jpg)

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
| What Windows uses | **System** |

Every option but System is encrypted (DNS-over-HTTPS), and the choice affects only Blinkr. Open pages reload when you change it.

![The DNS page of the first-run tour, with AdGuard selected](docs/dns.jpg)

## One file, three lanes

Many sites limit the speed of each connection. Blinkr opens up to three for one large file, collects a part through each, and
puts them together on your device. This is on from the start and works when the site allows it.

| 24 MB file, server limited to 3 MB/s per connection | Time |
| --- | --- |
| One connection | 8.5 s |
| Three connections | **2.9 s** |

That was a lab test of the technique in the Chromium engine. A site that already fills your line will not get faster.

When a file is ready, a small card tells you, with a button to open it.

## A tab that closes itself

Press <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>B</kbd> on Windows, or the button on the main page, and you get a **Blink tab**. A Blink tab keeps no history and counts down on the tab itself. After 10 minutes it is gone, and its cookies go with the last one. You can set it to 5, 10, 30 or 60 minutes.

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

## What else is in the Windows version

- **A memory meter** beside the address box. Click it to put other tabs to sleep
- **Sleeping tabs** and a memory limit you set
- **Tabs across the top**, or in a sidebar if you prefer
- **Reader mode** (<kbd>F9</kbd>) and **picture-in-picture** (<kbd>Alt</kbd> <kbd>P</kbd>)
- **Private windows**, with their own folder that is deleted when you close them
- **A Home button** that opens google.com at first, and any website or Blinkr's own page if you change it
- **Bookmark import** from Chrome, Edge, Brave, Vivaldi and Opera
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
| F9, Alt+P | Reader mode, picture-in-picture |
| Ctrl+B, Ctrl+Shift+S, F11 | Bookmarks bar, sleep other tabs, full screen |

</details>

## Get started

### On Windows

1. Download [blinkr-0.6.2.zip](https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.2.zip) and unzip it into a folder you can write to.
2. Open `Blinkr.exe`. A four-page tour asks for a look, a DNS service, a Home page and your name.

You need 64-bit Windows 10 or 11. The exe is signed with my own certificate, which Windows does not know, so
SmartScreen may warn you the first time: choose **More info**, then **Run anyway**.

To check that your download is the original, run `Get-FileHash blinkr-0.6.2.zip` in PowerShell and compare the result:

```text
b2196a16d7a737746d8f532e3d6e5d41e7b627f6f2779b7f3535c538b696304a
```

If you made Blinkr your default browser, press Remove in Settings > General before you delete it.

### On Android

1. On your phone, download [blinkr-0.6.3.apk](https://github.com/yovaraj-collab/blinkr/releases/download/blinkr/blinkr-0.6.3.apk) and open the file.
2. Android asks you to allow installs from your browser the first time. Allow it, then press **Install**.

You need Android 10 or newer, on a phone or tablet with an ARM processor, which nearly all have. The app is not in the Play
Store, so Play Protect may offer to check it. Keep **Android System WebView** up to date in the Play Store, because skipping
ads and private tabs need a recent version.

To update, install the new file over the old app. Your bookmarks, tabs and settings stay. The SHA-256 of this version is:

```text
588b0edb74e49d91813d0e8ae5be3057c7221ba1acb69750daad3aa32682b10e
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

The Android app works the same way. It shares the Rust code for ad rules, addresses and wallpapers, draws its own screens in
Kotlin, and leaves the pages to Android System WebView. Its DNS choice runs through a small proxy inside the app. See
[`android/README.md`](android/README.md) for the parts and how to build it.


## Good to know

- Blinkr is young, and has not been tried on many different PCs and phones yet. If something breaks on yours, please open an
  issue.
- It has no extensions, accounts, sync, automatic updates or languages other than English. That is the same on both systems.
- [Y]Tube works against ad blockers and does not allow skipping its ads. It changes often, so an ad may get through, a video may
  start late, or [Y]tube may show a warning. In Settings > Privacy you can update the lists or turn the feature off.
- The filter lists come from GitHub after the first start and are checked every six hours. uBlock Origin's lists can change
  how scripts on a site run, [Y]Tube for example. That is how fixes arrive quickly, and it means trusting that project.
- WebView2 has no official DNS setting, so Blinkr writes your choice into the engine's own file. A future WebView2 update
  could affect that, and the engine ignores the choice on company-managed PCs and with Windows parental controls.
- Private windows and tabs and Blink tabs keep traces off your device. They don't make you anonymous to websites or your network.

## Licence

© 2026 Yova. You may use Blinkr free of charge, share unchanged copies, and read and build the source for your own use.
Please ask first if you want to sell it, publish a changed version, or use its name or logo.

Ad blocking uses [adblock-rust](https://github.com/brave/adblock-rust) by Brave, under the Mozilla Public License 2.0. The
filter lists belong to the uBlock Origin and EasyList projects. Blinkr downloads them and does not include them. Blinkr is
independent: Google, Brave, uBlock Origin and EasyList are not connected with it.

Parts of Blinkr follow the source of [Madify](https://github.com/madriztra/Madify-Source) by madriztra, under the MIT
licence. That and the other notices are in [`THIRD-PARTY.txt`](THIRD-PARTY.txt).

---

Made by [Yova](https://www.linkedin.com/in/yovaraj) · [yovaraj@gmail.com](mailto:yovaraj@gmail.com)
