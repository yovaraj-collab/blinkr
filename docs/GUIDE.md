# Blinkr guide

This guide is about Blinkr for Windows. What is different elsewhere is at the end, in [Blinkr for Linux](#blinkr-for-linux) and
[Blinkr for Android](#blinkr-for-android).

**Small enough for a floppy disk, smart enough to skip YouTube ads.** A portable browser with DNS on the toolbar and
multithreaded downloads, for Windows 10 and 11
(64-bit). One exe of about 3 MB, nothing to install. Keep it in a folder
or on a USB stick and take it with you. The window, tabs and pages of its
own are native Rust. Websites are drawn by the Microsoft Edge WebView2 runtime that Windows 11 already includes
(most Windows 10 PCs have it too).

Made by Yova, https://www.linkedin.com/in/yovaraj

## Use it anywhere

Put `Blinkr.exe` in any folder you can write to and open it. It creates one folder beside itself, `Blinkr Data`,
with your bookmarks, history, settings, open tabs and the engine's cookies and cache. Nothing is installed and
nothing is written to the registry, unless you use Make default (see below). To move it, copy the exe and the folder together. To remove it, delete both.

- If the folder is read-only (for example Program Files), it uses `%LOCALAPPDATA%\Blinkr` instead.
- Cookies and saved passwords are locked by the engine to one Windows account. On another PC your bookmarks,
  history and tabs come along, but you will need to sign in to sites again.
- The exe is signed with the maker's own certificate, which Windows does not know, so SmartScreen may warn the first
  time. More info > Run anyway.

## First start

A four-page tour asks for a look, a DNS service, what the Home button opens, and a name for the greeting. It can also
copy bookmarks from Chrome, Edge, Brave, Vivaldi or Opera. Nothing is loaded from the web until it ends. To see it
again: Settings > About > Play again.

## What it can do

- **Tabs** run across the top. Settings > Appearance > Tabs moves them to a sidebar. A new tab shows Blinkr's own page.
- **Home button.** Opens google.com at first. Settings > Home page changes it to any website or to Blinkr's own page.
  The same page opens at start when there are no tabs to reopen. You can also open a site and choose "Use this page as home" in the menu.
- **Look.** Eight wallpapers, twelve theme colors, light and dark, bookmarks bar on or off. The wallpapers are
  calculated, not image files, which keeps the exe small.
- **Blink tab** (Ctrl+Shift+B). A private tab that closes itself after 5 minutes to 1 hour. It leaves no history, and
  its cookies go when the last one closes.
- **Reader mode** (F9) shows just the text of an article. **Picture-in-picture** (Alt+P) floats a video over
  other windows.
- **Memory.** Idle tabs sleep. Above the memory limit other tabs sleep at once. Idle tabs can also be dropped from
  memory; they load again when you open them, but text typed into forms is lost.
  The meter beside the address box shows what Blinkr and the web engine use. Click it to put other tabs to sleep.
- **Ad blocking, the way Brave does it.** Blinkr uses Brave's open-source engine (`adblock`, MPL-2.0) with the public
  filter lists of uBlock Origin and EasyList. It stops requests to ads and trackers, hides what they leave behind, and
  takes the ads out of YouTube. The lists are downloaded from GitHub (`raw.githubusercontent.com`) after the tour, kept
  in `Blinkr Data\Filters`, and checked every six hours while Blinkr is open, so most fixes need no new version. Until
  they are there, a small built-in list is used. Settings > Privacy has a switch for ads and trackers, one for YouTube,
  and Update now.
- **YouTube's note** "Experiencing interruptions?" is its answer to a blocked ad. Blinkr hides it and leaves its other
  messages (`src/note.js`). It knows the note by its English words, or by the help page it links to.
- **Multithreaded downloads:** a large file comes over up to three connections at once when its server allows that. It helps most with sites
  that limit the speed of each connection. A small card in the corner says when a file is ready, with Open and Show in
  folder. It goes away by itself.
- **YouTube** works against ad blockers and changes often. An ad can get through, a video can start late, or YouTube can
  show a warning. If that happens, press Update now first, then try with "Skip ads on YouTube" off.
- **Make default** (Settings > General) adds Blinkr to the browser list in Windows, for your account only, and opens
  the Windows page where you choose it. This is the one thing that writes to the registry. Remove takes it out again,
  so press Remove before you delete Blinkr, and Make default again if you move it.

## DNS

The shield button at the top shows the DNS service in use and changes it. AdGuard is chosen at first, which also
blocks ads and trackers. The same choice is in Settings > DNS. Only this browser uses the choice, and every choice except System
is encrypted (DNS-over-HTTPS). After a change, open pages reload.

System, Cloudflare, Google, Quad9, OpenDNS, AdGuard, NextDNS, Control D, CleanBrowsing, AliDNS, Yandex, DNS.SB, Gcore,
Cloudflare Family, CleanBrowsing Family, and Custom for any other DNS-over-HTTPS address.

- Comodo Secure DNS, Verisign (now UltraDNS) and Alternate DNS are not in the list: no working DNS-over-HTTPS address
  was found for them, and the web engine cannot be given a plain DNS IP. To use one, set its IP in Windows and keep
  System here.
- If the chosen server cannot be reached, sites do not open. There is no quiet fallback to the Windows DNS. The shield
  changes color when a site is not found.
- The engine turns encrypted DNS off on PCs that are joined to a company domain, have Edge policies set, or have
  Windows parental controls on. The Windows DNS is then used.
- WebView2 has no official DNS setting. The choice is written into the engine's own `Local State` file, so a future
  WebView2 update could stop it from working.
- To add or change a provider, edit the `DNS` table in `src/store.rs`.

## Keys

| Keys | Action |
| --- | --- |
| Ctrl+T, Ctrl+W, Ctrl+Shift+T | New tab, close, reopen |
| Ctrl+Tab, Ctrl+1 to 9 | Switch tab |
| Ctrl+L | Address box |
| Ctrl+D, Ctrl+Shift+O | Bookmark this page, all bookmarks |
| Ctrl+H, Ctrl+J, Ctrl+comma | History, downloads, settings |
| Ctrl+B | Bookmarks bar on or off. With tabs at the side: small sidebar |
| Ctrl+Shift+S | Put other tabs to sleep |
| Ctrl+Shift+N, Ctrl+Shift+B | Private window, Blink tab |
| F9, Alt+P | Reader mode, picture-in-picture |
| Alt+Home | Home |
| Ctrl+F, Ctrl+P, Ctrl+plus, Ctrl+minus | Find, print, zoom (on a page) |
| Alt+Left, Alt+Right, F5, F11 | Back, forward, reload, full screen |

Middle-click closes a tab. Drag tabs to reorder them. Right-click a tab for more.

## Make it yours

- **Name, author, website, copyright:** edit `brand.txt`. It feeds the title, the About section, the data folder
  name and the exe's Properties.
- **Icon:** replace `assets/app.ico`. The mark in the sidebar is `Canvas::logo` in `src/gfx.rs`.
- **Colors:** `ACCENTS` and `col()` in `src/ui.rs`.
- **Wallpapers:** `src/scene.rs`. The words on the Chola empire one open the inscriptions of Rajaraja I in the
  Thanjavur temple, and are kept as letter outlines in `assets/verse.txt`.

## Build

On Windows: install Rust from rustup.rs with the Visual C++ build tools, then

    cargo build --release

On Linux: `apt install mingw-w64`, `rustup target add x86_64-pc-windows-gnu`, then

    cargo build --release --target x86_64-pc-windows-gnu

The Linux build carries Microsoft's `WebView2Loader.dll` inside the exe and writes it to the data folder.
The Visual C++ build links it in directly.

## Not included

Extensions, accounts, sync, automatic updates, other languages.

## Blinkr for Linux

A 2.2 MB download for 64-bit PCs with Ubuntu 22.04, Debian 12, Mint 21 or newer, and other systems of that age. Tabs, tour, DNS, ad
blocking, Blink tabs, wallpapers and keys are as described above, except for the points here. Its source is in `linux/`, with a
`HOW-IT-WORKS.md` about the parts and the build.

- **Start:** unpack the tar.gz into any folder and double-click `blinkr`, or type `./blinkr` in a terminal there. To update, replace
  that file and keep `Blinkr Data`.
- **Web engine:** WebKitGTK, which Linux systems provide. Ubuntu usually lacks parts for common video formats too. One command
  brings what is missing, and Blinkr shows it when it is needed:

| Linux | Command |
| --- | --- |
| Ubuntu, Debian, Mint | `sudo apt install libwebkit2gtk-4.1-0 gstreamer1.0-plugins-bad gstreamer1.0-libav` |
| Fedora | `sudo dnf install webkit2gtk4.1 gstreamer1-plugins-bad-free gstreamer1-plugin-openh264` |
| Arch, Manjaro | `sudo pacman -S webkit2gtk-4.1 gst-plugins-good gst-plugins-bad gst-libav` |
| openSUSE | `sudo zypper install libwebkit2gtk-4_1-0 gstreamer-plugins-bad gstreamer-plugins-libav` |

- **Data** is in `Blinkr Data` beside the program, or in `~/.local/share/blinkr` if that place is read-only. Cookies are not encrypted
  there, so take care of the folder.
- **DNS** runs through a small proxy inside Blinkr. If the computer itself is set to use a network proxy, the choice has no effect,
  and Blinkr says so.
- **Downloads** of 4 MB or more use three connections when the site allows it.
- **Sleeping tabs** give their memory back and load again when you open them. A tab in which you typed something stays awake.
- **Default browser** (Settings > General) adds Blinkr's icon to your apps and can make it the browser that opens links. Press
  Remove there before you delete Blinkr.
- **Not in the Linux version:** picture-in-picture, saved passwords, and sites with copy protection such as Netflix. Video calls do
  not work on most systems. It also uses more memory than the Windows version.

## Blinkr for Android

A 2.8 MB app for phones and tablets with Android 10 or newer. Its source is in `android/`, with a README about how it is made
and built.

- **Install:** open the APK on the phone and allow installs from your browser when Android asks. Install a newer APK over the
  old one to update. Bookmarks, tabs and settings stay.
- **Web engine:** Android System WebView, which every phone has. Keep it up to date in the Play Store. Skipping YouTube ads,
  private tabs and the DNS choice need a recent version, and Blinkr says so once if yours is too old.
- **DNS:** the shield beside the address box. The choices are the same as on Windows, and System follows Android.
- **Tabs:** the number at the bottom right opens all tabs. New tab, Blink tab and Private are at the bottom of that page.
- **Menu:** bookmark, share, find, reader mode, history, downloads, desktop site, install app, home page and settings.
- **Background play:** music and the sound of videos go on when you leave Blinkr, use another tab or turn the screen off. The buttons are
  in the notification, on the lock screen and on headphones. **Settings > Music and videos** turns it off, and pages then go quiet
  when you leave Blinkr. Private tabs never show what they play. Some sites, YouTube among them, may work against background play.
- **Android Auto** shows what is playing, with Pause, Play and Next on the car screen. Ask for music by voice, and the open
  page that fits plays. The car gets no video. As Blinkr is not from the Play
  Store, allow it once: in the Android Auto settings on the phone tap **Version**, then tap **Version and permission info** ten times,
  open the menu at the top, choose **Developer settings** and turn on **Unknown sources**.
- **Default browser:** Blinkr asks at the first start, and once more a week later if you say no. You can change it in Settings > General.
- **Install app** puts the site you are on on your Home screen, with its own name and icon. It opens in a window of its own, without
  the address box, and has its own card among the recent apps. Blocked ads, DNS, sign-ins and downloads work as in the browser. Pull
  down to reload. When the site leads to another one, a bar on top shows the address, with a button that takes you back. **Add
  shortcut** in the same place opens the page in a normal tab instead. To remove an installed site, remove its icon.
  - Icons come from the site itself. A site without one gets its first letter.
  - The Home screen may add a small Blinkr mark to the icon.
  - Installed sites cannot send notifications, because Android System WebView has no support for that.
  - If no icon appears, allow **Home screen shortcuts** for Blinkr in Android's settings. Some phones ask for that.
  - Pulling down to reload needs a recent Android System WebView.
- **YouTube:** ads are skipped on the phone site, and a video starts without the wait that YouTube sets for a blocked ad. If
  that wait comes back, press Update now in Settings > Privacy, and look for a new version of Blinkr.
- **Data** is kept in the app's private storage and is not part of the Google backup. Uninstalling the app deletes it. Files you
  downloaded stay in the Downloads folder.
- **Not in the Android version:** the memory meter, sidebar tabs, bookmark import and saved passwords.
