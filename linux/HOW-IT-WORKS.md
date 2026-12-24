# How Blinkr for Linux works

It shares its design and much of its code with Blinkr for Windows: state (`app.rs`), interface (`ui.rs`), wallpapers
(`scene.rs`), files (`store.rs`) and ad blocking (`ads.rs`). WebView2 exists only for Windows, so the engine here is
WebKitGTK, and what WebView2 did by itself is done by Blinkr: the encrypted DNS and the downloads in parts.

| File | Job |
| --- | --- |
| `src/main.rs` | Start-up, one window per data folder, addresses handed over from a second start |
| `src/desk.rs` | The window: frame, input, clipboard, menus, questions (GTK 3) |
| `src/app.rs` | State and events. Everything goes through one queue |
| `src/ui.rs`, `src/gfx.rs`, `src/scene.rs` | Layout and painting with cairo and Pango, icons, wallpapers |
| `src/web.rs` | WebKitGTK. The library is opened when the first site is, so Blinkr starts without it |
| `src/net.rs` | DNS choice and all network use of Blinkr's own |
| `src/parts.rs` | Downloads over three connections |
| `src/ads.rs` | Filter lists: download, prepare, decide |
| `src/store.rs` | Files on disk, address parser |
| `src/shell.rs` | Icon among the apps, default browser |
| `src/scriptlets.js`, `src/hide.js` | What filter rules can do inside a page |
| `src/start.js`, `src/youtube.js`, `src/note.js` | YouTube: no wait before a video, ads, the "interruptions" note |
| `src/reader.js`, `src/typed.js` | Reader mode, and whether text was typed into a page |

**DNS.** WebKitGTK has no DNS setting. With any choice but System, it is given a proxy that runs inside Blinkr on 127.0.0.1.
The proxy looks names up over HTTPS and passes the bytes on. HTTPS stays closed to it: it sees names, not contents.

**Ads.** The lists become about 120,000 of WebKit's own content rules, so the engine decides without asking Blinkr. The
`adblock` crate answers for page scripts and hiding. The scripts in `scriptlets.js` were written for Blinkr, because uBlock
Origin's own are GPL. The lists are GPL too: they are downloaded and never part of the program.

**YouTube's wait.** Its servers hold a video back for the length of the planned ads. `start.js` changes the page's request
for a video so that no ads are planned. If the delay returns, YouTube has probably changed this.

**Memory.** Each open tab has a process of its own. A sleeping tab keeps its address, history and place on the page, and its
process ends. The engine's page cache is off, so pages you left do not stay in memory.

## Make it yours

`brand.txt` holds name, author, website and copyright. Colors: `ACCENTS` and `col()` in `src/ui.rs`. DNS services: the `DNS` table
in `src/store.rs`. Icon: `assets/icon.png`.

## Build

On Ubuntu: `sudo apt install build-essential libgtk-3-dev libwebkit2gtk-4.1-0`, Rust from rustup.rs, then

    cargo build --release

The program then runs on systems with the same glibc or a newer one. The published one is built with cargo-zigbuild for
glibc 2.35, so that it also runs on Ubuntu 22.04. `/opt/lnk` holds links to this system's GTK libraries, because zig does
not search the system folders for another glibc (one `ln -s` for each `cannot find -l…` it reports):

    RUSTFLAGS="-L native=/opt/lnk -C link-arg=-Wl,--allow-shlib-undefined" \
      cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.35

`cargo test` runs the tests. `cargo build --profile fast` is quicker while working on it.
