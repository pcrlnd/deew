# Installation and building

<p align="center"><a href="https://github.com/pcrlnd/deew/blob/main/install_build.md">English</a>
 • <a href="https://github.com/pcrlnd/deew/blob/main/install_build_hu.md">Magyar</a></p>

## Requirements
- ffmpeg
- ffprobe
- [Dolby Encoding Engine 6.7](https://customer.dolby.com/content-creation-and-delivery/dolby-encoding-engine-v670)
- [truehdd](https://github.com/truehdd/truehdd) 0.7.1 or newer (only for TrueHD Atmos sources of the Atmos formats: `ddp-atmos`, `thd-atmos`, `ac4-atmos`, `ac4-ims`; Atmos masters don't need it)
- [harletty](https://github.com/harletty/harletty-bridge) 0.9.0 or newer (only for DTS sources of `ddp-atmos`, `thd-atmos`, `ac4-atmos` and `ac4-ims`, to read and decode their DTS:X or Auro-3D, and to show Auro-3D inputs as such; builds exist for x86_64 Linux (glibc 2.35 or newer), x86_64 Windows and macOS (universal). Until my pull requests to harletty are merged, `deew -gt` downloads it from my fork [pcrlnd/harletty-bridge](https://github.com/pcrlnd/harletty-bridge): harletty's `main` plus Auro-3D from PCM (`--codec wav`, needed for Auro-3D in FLAC, PCM and TrueHD), the universal macOS build and the version in `--version`)
- [dee_shim](https://github.com/truehdd/dee-shim) 0.5.0 or newer (only for `ddp-atmos`, `thd-atmos`, TrueHD with DRC `none` or at 96 kHz, the standard profile of 7.1 DDP, 7.0 DDP, 5.0 DD and DDP and `-mo` of 7.1/7.0); deew refuses a job that needs truehdd, harletty or dee_shim when it is older, `deew -gt` replaces them with the latest
  - `ddp-atmos` and `thd-atmos` use it so DEE doesn't smooth the object positions of the TrueHD decode a second time, TrueHD with DRC `none` (the default) uses it because the TrueHD encoder has no `none` DRC preset; 96 kHz TrueHD (any DRC) is encoded through it with `--apodise off` so it stays lossless (DEE's own encoder applies its apodising filter to 96 kHz input, which changes every sample, so dee_shim is required for it)

## Where deew looks for the programs
deew looks for the programs in this order, there is nothing to set in the config:
1. next to the deew executable (the DEE tools in the `dee` folder next to it)
2. your PATH
3. on macOS also `/opt/homebrew/bin` and `/usr/local/bin` (an app started from Finder doesn't get the PATH of your terminal)

`config.toml` and the default `temp` folder are next to the deew executable too. deew-gui and deew-web look for the CLI next to themselves and use its config; the macOS `deew-gui.app` looks next to the app (the CLI is not inside it), or in `~/Library/Application Support/deew/` when it is in Applications (see below).

<details>
<summary><b>macOS: deew-gui.app in Applications</b></summary>

With `deew-gui.app` in `/Applications` (or `~/Applications`) the deew folder is `~/Library/Application Support/deew/` instead of the folder next to the app: `deew-macos`, `config.toml`, `dee/` (the DEE tools, put there by hand), ffmpeg, ffprobe, truehdd, harletty, dee_shim and `temp/` all live there. The tools are looked up there first, then in the PATH, then in `/opt/homebrew/bin` and `/usr/local/bin`.
- Utilities → Update and install all downloads `deew-macos` there if it is missing; `deew -gt` (Utilities → Download tools) downloads the tools there; `-u` from that CLI also updates `/Applications/deew-gui.app`.
- To use the CLI in a terminal run `~/Library/Application Support/deew/deew-macos`, or link it: `ln -s ~/Library/Application\ Support/deew/deew-macos /usr/local/bin/deew`.
- With `deew-gui.app` in any other folder (portable) everything stays next to the app.

</details>

`deew -v` shows what it found and where.

`deew -gt` / `deew --get-tools` downloads everything except DEE next to deew: ffmpeg, ffprobe, truehdd, harletty and dee_shim, only what is missing or out of date: it shows each tool's installed and latest version and what it does, and a tool found only in the PATH counts as not installed (ffmpeg is the latest stable GPL build from [BtbN](https://github.com/BtbN/FFmpeg-Builds) on Windows/Linux and from [martin-riedl.de](https://ffmpeg.martin-riedl.de/) on macOS). DEE can't be downloaded, install it by hand (see below).

`deew -u` / `deew --update` updates deew, and deew-gui and deew-web if they are next to it, to the latest release (it shows what will change and asks first, `-np` skips the question). `deew -u all` also installs the missing ones. On macOS it also finds deew-gui.app in /Applications (or ~/Applications).

One folder holds everything:

| | Windows | Linux | macOS |
|:--|:--|:--|:--|
| CLI | `deew.exe` | `deew` | `deew-macos` |
| GUI (optional) | `deew-gui.exe` | `deew-gui` | `deew-gui.app` (from `deew-gui-macos.zip`) |
| web UI (optional) | `deew-web.exe` | `deew-web` | `deew-web-macos` |
| tools | `ffmpeg.exe`, `ffprobe.exe`, `truehdd.exe`, `harletty.exe`, `dee_shim.exe` | `ffmpeg`, `ffprobe`, `truehdd`, `harletty`, `dee_shim` | `ffmpeg`, `ffprobe`, `truehdd`, `harletty`, `dee_shim` |

plus `config.toml`, `dee/` (`dee_ddp_encoder`, `dee_dthd_encoder`, ... `license.lic`) and `temp/`.

## Dolby Encoding Engine installation
- install [VisualCppRedist AIO](https://github.com/abbodi1406/vcredist/releases) on Windows
- install [DEE 6.7](https://customer.dolby.com/content-creation-and-delivery/dolby-encoding-engine-v670), use the version that matches your OS (Windows, Linux or macOS)
  - DEE 5.2.1 and older versions are not supported anymore
- put the folder of the DEE tools (`dee_ddp_encoder`, `dee_ac4_encoder`, ...) next to deew and name it `dee`, or put the tools in your PATH
- the Linux version of DEE doesn't include a TrueHD encoder (`dee_dthd_encoder`): [dthd-mac2linux](https://github.com/truehdd/dthd-mac2linux) can build a Linux `dee_dthd_encoder` from the macOS one, put it into the DEE folder
- on Apple silicon the macOS tools need Rosetta 2

## deew installation
### with standalone build (Windows 10-11/Linux/macOS):
- grab the latest `deew` from: [https://github.com/pcrlnd/deew/releases](https://github.com/pcrlnd/deew/releases)
- on Linux/macOS make it executable: `chmod +x deew` / `chmod +x deew-macos`
- run with: `deew.exe` / `deew` / `deew-macos`\
*(run the binary from terminal, doubleclicking it won't work)*
- on the first run it will create a config file
- run `deew -gt` to download everything next to deew (except DEE)
- updating: run `deew -u`
- GUI and Web UI: `deew -u all` downloads `deew-gui` and `deew-web` next to deew (after that `deew -u` updates them too). It also works the other way round: start with the GUI, and its Utilities → Update and install all downloads the CLI (and the Web UI)
- GUI: Linux needs the WebKitGTK runtime: `libwebkit2gtk-4.1-0` - Debian/Ubuntu, `webkit2gtk4.1` - Fedora, `webkit2gtk-4.1` - Arch (Windows 10/11 already include the needed `WebView2` runtime)

## Building
### deew CLI (Windows/Linux/macOS):
- install Rust if you don't have it already: [https://rustup.rs](https://rustup.rs)
- `cargo install deew`

### GUI:
- `cd gui && npm install && npm run tauri build -- --no-bundle` (the binary will be in `gui/target/release/`), for development use `npm run tauri dev`

### Web UI:
- `cd gui && npm install && npm run build && cargo build -p deew-web --release` (the binary will be in `gui/target/release/`)
