<p align="center">
  <img src="docs/banner.svg" alt="Blinkr. A small, quiet browser for Windows" width="100%">
</p>

<p align="center">
  <b><a href="../../releases/latest">Download</a></b> ·
  <a href="#a-tab-that-closes-itself">Blink tabs</a> ·
  <a href="#how-it-fits-in-1-mb">How it works</a> ·
  <a href="#build-it">Build it</a> ·
  <a href="docs/GUIDE.md">Full guide</a>
</p>

Blinkr is a whole web browser in one exe of less than 1 MB. There is nothing to install. Put it in a folder or on a USB
stick, open it, and everything it remembers stays in a folder beside it.

It is written in Rust and shows websites with Microsoft Edge WebView2, the Chromium engine that Windows 11 already has.

![Blinkr's home page with the Stargaze wallpaper: tabs on the left, a clock, a search box and bookmarks](docs/home.jpg)

## A tab that closes itself

Press <kbd>Ctrl</kbd> <kbd>Shift</kbd> <kbd>B</kbd> and you get a **Blink tab**. It keeps no history and counts down in
the sidebar. After 10 minutes it is gone, and its cookies go with the last one. You can set it to 5, 10, 30 or 60 minutes.

Use it for the gift you are looking up, the one-time login, or the search you don't want suggested back to you.

![A Blink tab in the sidebar, showing 10 minutes left](docs/blink.jpg)

## Pick who looks up your sites

Every site name you open is looked up by a DNS service. In most browsers that choice is deep in the settings. In Blinkr
it is a page in the first-run tour and a shield button at the top of the window.

AdGuard is selected at first, and it blocks ads and trackers. There are 13 other services, or you can type your own
address. All of them are encrypted (DNS-over-HTTPS), and the choice affects only Blinkr. Choose System to follow Windows.

![The DNS page of the first-run tour, with AdGuard selected](docs/dns.jpg)

## Wallpapers made of maths

There is not one picture file behind these. Each wallpaper is calculated by [`src/scene.rs`](src/scene.rs), in about 230
lines, so they add almost nothing to the exe. Songket is named after the Malay cloth woven with gold thread.

| | | |
| :---: | :---: | :---: |
| ![Dusk](docs/dusk.jpg) | ![Moon dunes](docs/dunes.jpg) | ![Reef](docs/reef.jpg) |
| **Dusk** | **Moon dunes** | **Reef** |
| ![Ink](docs/ink.jpg) | ![Songket](docs/songket.jpg) | ![Tide, in light mode](docs/tide.jpg) |
| **Ink** | **Songket** | **Tide**, in light mode |

Stargaze is the one at the top of this page. Twelve theme colours go with them, in dark or light.

## What else is in there

- **Ad and tracker blocking**, on from the start, on top of what your DNS service blocks
- **Sleeping tabs** and a memory limit you set
- **Reader mode** (<kbd>F9</kbd>) and **picture-in-picture** (<kbd>Alt</kbd> <kbd>P</kbd>)
- **Private windows**, with their own folder that is deleted when you close them
- **A Home button** that opens Blinkr's page or any website you choose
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
| Ctrl+B, Ctrl+Shift+S, F11 | Small sidebar, sleep other tabs, full screen |

</details>

## Get started

1. Download the zip from [Releases](../../releases/latest) and unzip it into a folder you can write to.
2. Open `Blinkr.exe`. A four-page tour asks for a look, a DNS service, a Home page and your name.

You need 64-bit Windows 10 or 11. The exe is not code-signed, so SmartScreen may warn you the first time: choose
**More info**, then **Run anyway**.

To move Blinkr, copy the exe and its `Blinkr Data` folder together. To remove it, delete both. If you made it your default
browser, press Remove in Settings > General first.

## How it fits in 1 MB

A browser has two halves: a shell (window, tabs, menus) and an engine that turns web pages into pixels. The engine is the
enormous half, and Windows already has one. Blinkr brings only the shell.

```mermaid
flowchart LR
  subgraph exe["Blinkr.exe, under 1 MB"]
    ui["Window, tabs, menus<br>native Rust and Win32"] --> app["State and<br>one event queue"]
  end
  app <--> engine["Edge WebView2<br>already in Windows"]
  app <--> data[("Blinkr Data<br>beside the exe")]
  engine <--> web(("The web"))
```

- **No web page draws the interface.** Rust paints the tabs, menus, settings and tour straight onto the window.
- **The engine starts late.** Until you open a site, no WebView2 process is running.
- **Reopened tabs cost almost nothing.** Each is only a title and an address until you click it.

| File | Job |
| --- | --- |
| [`src/main.rs`](src/main.rs) | Start-up, window, keyboard |
| [`src/app.rs`](src/app.rs) | Tabs, state and events |
| [`src/ui.rs`](src/ui.rs) | Layout, painting, menus, settings, tour |
| [`src/web.rs`](src/web.rs) | Everything that talks to WebView2 |
| [`src/gfx.rs`](src/gfx.rs), [`src/scene.rs`](src/scene.rs) | Drawing, icons and wallpapers |
| [`src/store.rs`](src/store.rs) | Saved files, DNS list, blocked domains |
| [`src/shell.rs`](src/shell.rs) | The default browser entry in Windows |
| [`src/reader.js`](src/reader.js), [`src/float.js`](src/float.js) | Reader mode and picture-in-picture |

## Build it

On Windows, install [Rust](https://rustup.rs) with the Visual C++ build tools, then:

```sh
cargo build --release
```

On Linux (Debian or Ubuntu), build the Windows exe with MinGW:

```sh
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

The name, tagline, author and copyright are all in [`brand.txt`](brand.txt).

## Good to know

- Blinkr is young, and version 0.5.0 has been tested on a Windows emulator, not yet on many real PCs. If something
  breaks on yours, please open an issue.
- It has no extensions, accounts, sync, automatic updates or languages other than English.
- WebView2 has no official DNS setting, so Blinkr writes your choice into the engine's own file. A future WebView2 update
  could affect that, and the engine ignores the choice on company-managed PCs and with Windows parental controls.
- Private windows and Blink tabs keep traces off your PC. They don't make you anonymous to websites or your network.

## Licence

© 2026 Yova. You may use Blinkr free of charge, share unchanged copies, and read and build the source for your own use.
Please ask first if you want to sell it, publish a changed version, or use its name or logo.

Parts of Blinkr follow the source of [Madify](https://github.com/madriztra/Madify-Source) by madriztra, under the MIT
licence. That and the other notices are in [`THIRD-PARTY.txt`](THIRD-PARTY.txt).

---

Made by [Yova](https://www.linkedin.com/in/yovaraj) · [yovaraj@gmail.com](mailto:yovaraj@gmail.com)
