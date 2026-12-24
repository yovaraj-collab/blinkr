# Blinkr for Linux

The portable browser that skips YouTube ads, with a choice of DNS on the toolbar and downloads in several parts at once.
One program of about 5 MB in one folder. Nothing is installed by it. The window, tabs and pages of its own are native
Rust. Websites are drawn by WebKitGTK, the web engine that Linux systems provide.

Made by Yova, https://www.linkedin.com/in/yovaraj

## Start it

1. Unpack `blinkr-0.6.3-linux-x86_64.tar.gz` into any folder of yours, or onto a USB stick.
2. Double-click `blinkr`. If your file manager only shows it, open a terminal in the folder and type `./blinkr`.

It needs a 64-bit Intel or AMD computer and Ubuntu 22.04, Debian 12, Linux Mint 21, or another Linux of that age or newer.

## If it asks for WebKitGTK, or videos do not play

Many desktops have the engine already. If not, Blinkr says so and shows the command for your Linux. Ubuntu usually lacks
the parts for common video formats, so there YouTube says "Your browser can't play this video" until you add them.

| Linux | Engine and video parts |
| --- | --- |
| Ubuntu, Debian, Mint | `sudo apt install libwebkit2gtk-4.1-0 gstreamer1.0-plugins-bad gstreamer1.0-libav` |
| Fedora | `sudo dnf install webkit2gtk4.1 gstreamer1-plugins-bad-free gstreamer1-plugin-openh264` |
| Arch, Manjaro | `sudo pacman -S webkit2gtk-4.1 gst-plugins-good gst-plugins-bad gst-libav` |
| openSUSE | `sudo zypper install libwebkit2gtk-4_1-0 gstreamer-plugins-bad gstreamer-plugins-libav` |

Close Blinkr and open it again afterwards.

## Use it anywhere

Blinkr creates one folder beside itself, `Blinkr Data`, with your bookmarks, history, settings, open tabs, cookies and
cache. To move it, copy the program and that folder together. To remove it, delete both.

- If the folder is read-only, it uses `~/.local/share/blinkr` instead.
- Some USB sticks are set up so that programs cannot be started from them. Copy the folder to your home folder then.
- Settings > General > Default browser adds Blinkr's icon to your apps and can make it the browser that opens links. That
  is the one thing it writes outside its folder. Press Remove there before you delete Blinkr.

## What it can do

- **A tour** at the first start: look, DNS, Home button, a name for the greeting, and bookmarks from another browser.
- **DNS on the toolbar.** The shield shows the service in use and changes it. AdGuard is chosen at first. Only this browser
  uses the choice, and every choice except System is encrypted (DNS-over-HTTPS). If the service cannot be reached, sites
  do not open. There is no quiet fallback.
- **Ad blocking** with Brave's open-source engine (`adblock`) and the public filter lists of uBlock Origin and EasyList. They
  are downloaded from GitHub and refreshed every six hours while Blinkr is open. YouTube ads are skipped, and its note
  "Experiencing interruptions?" is hidden.
- **Downloads in parts.** A file of 4 MB or more comes over three connections when the site allows it, and can be paused. A small
  card says when it is ready.
- **Blink tab** (Ctrl+Shift+B): a private tab that closes itself after 5 minutes to 1 hour.
- **Memory meter** beside the address box. Idle tabs sleep, which gives their memory back, and load again when you open
  them. A tab in which you typed something stays awake.
- **Tabs on top or at the side**, eight calculated wallpapers, twelve colors, light and dark, reader mode (F9).
- **Sandbox.** Web pages run without access to your files where the system has `bwrap` (bubblewrap). Settings > Privacy
  shows whether it is on.

YouTube works against ad blockers and changes often. If an ad gets through or a video starts late, press Settings > Privacy
> Update now first, then try with "Skip ads on YouTube" off.

## What it cannot do

- Netflix, Spotify and others that need DRM do not play.
- Video calls depend on how your Linux builds WebKitGTK. Most leave them out.
- Unlike on Windows, there is no picture-in-picture, and passwords are not saved.
- If the computer is set to go through a proxy, the DNS choice is not used. Blinkr says so.
- Video files on your own disk do not play inside it. Open those in a video player.
- No extensions, sync or automatic updates.

## Keys

| Keys | Action |
| --- | --- |
| Ctrl+T, Ctrl+W, Ctrl+Shift+T | New tab, close, reopen |
| Ctrl+Tab, Ctrl+1 to 9 | Switch tab |
| Ctrl+L | Address box |
| Ctrl+D, Ctrl+Shift+O | Bookmark this page, all bookmarks |
| Ctrl+H, Ctrl+J, Ctrl+comma | History, downloads, settings |
| Ctrl+Shift+S | Put other tabs to sleep |
| Ctrl+Shift+N, Ctrl+Shift+B | Private window, Blink tab |
| F9, F11 | Reader mode, full screen |
| Ctrl+F, Ctrl+P, Ctrl+plus, Ctrl+minus | Find, print, zoom |

In a terminal: `./blinkr address` opens a tab, `./blinkr --private` a private window.
