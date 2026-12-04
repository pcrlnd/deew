# Telepítés és buildelés

<p align="center"><a href="https://github.com/pcrlnd/deew/blob/main/install_build.md">English</a>
 • <a href="https://github.com/pcrlnd/deew/blob/main/install_build_hu.md">Magyar</a></p>

## Követelmények
- ffmpeg
- ffprobe
- [Dolby Encoding Engine 6.7](https://customer.dolby.com/content-creation-and-delivery/dolby-encoding-engine-v670)
- [truehdd](https://github.com/truehdd/truehdd) 0.7.1 vagy újabb (csak az Atmos formátumok TrueHD Atmos forrásához: `ddp-atmos`, `thd-atmos`, `ac4-atmos`, `ac4-ims`; az Atmos masterekhez nem kell)
- [dee_shim](https://github.com/truehdd/dee-shim) 0.4.0 vagy újabb (csak a `ddp-atmos`-hoz, a `thd-atmos`-hoz, a TrueHD `none` DRC-hez és 96 kHz-hez, a 7.1 DDP standard profiljához, a 7.0 DDP-hez, az 5.0 DD-hez és DDP-hez és a 7.1/7.0 `-mo`-hoz); ha régebbi, deew nem indítja el a truehdd-t vagy dee_shim-et igénylő feladatot, a `deew -gt` lecseréli őket a legújabbra
  - told a deew mellé vagy a PATH-ba
  - a `ddp-atmos` és a `thd-atmos` használja, hogy a DEE ne simítsa másodszor is a TrueHD dekódolás objektumpozícióit, a TrueHD `none` DRC-vel (ez az alapértelmezett) azért, mert a TrueHD encodernek nincs `none` DRC presetje

## Hol keresi deew a programokat
A deew ebben a sorrendben keresi a programokat, a configban nincs mit beállítani:
1. a deew futtatható fájlja mellett (a DEE eszközöket az mellette lévő `dee` mappában)
2. a PATH-ban
3. macOS-en a `/opt/homebrew/bin` és a `/usr/local/bin` mappában is (a Finderből indított app nem kapja meg a terminál PATH-ját)

A `config.toml` és az alapértelmezett `temp` mappa is a deew futtatható fájlja mellett van. A deew-gui és a deew-web a maga mellett keresi a CLI-t, és annak a configját használja; a macOS-es `deew-gui.app` az app mellett keresi (a CLI nincs benne), vagy a `~/Library/Application Support/deew/` mappában, ha az Applications mappában van (lásd lent).

<details>
<summary><b>macOS: a deew-gui.app az Applications mappában</b></summary>

Ha a `deew-gui.app` az `/Applications` (vagy a `~/Applications`) mappában van, a deew mappa az app melletti mappa helyett a `~/Library/Application Support/deew/`: itt van a `deew-macos`, a `config.toml`, a `dee/` (a DEE eszközök, kézzel told ide), az ffmpeg, az ffprobe, a truehdd, a dee_shim és a `temp/`. Az eszközöket először itt keresi, aztán a PATH-ban, aztán a `/opt/homebrew/bin` és a `/usr/local/bin` mappában.
- A Utilities → Update and install all letölti ide a `deew-macos`-t, ha hiányzik; a `deew -gt` (Utilities → Download tools) ide tölti le az eszközöket; az ebből a CLI-ből indított `-u` az `/Applications/deew-gui.app`-ot is frissíti.
- A CLI terminálból így használható: `~/Library/Application Support/deew/deew-macos`, vagy linkeld: `ln -s ~/Library/Application\ Support/deew/deew-macos /usr/local/bin/deew`.
- Ha a `deew-gui.app` bármely más mappában van (hordozható), minden az app mellett marad.

</details>

A `deew -v` megmutatja, mit talált meg és hol.

A `deew -gt` / `deew --get-tools` a DEE kivételével mindent letölt a deew mellé: az ffmpeg-et, az ffprobe-ot, a truehdd-t és a dee_shim-et (az ffmpeg a legújabb stabil GPL build, Windowson/Linuxon a [BtbN](https://github.com/BtbN/FFmpeg-Builds)-től, macOS-en a [martin-riedl.de](https://ffmpeg.martin-riedl.de/)-ről). A DEE nem tölthető le, azt kézzel kell telepíteni (lásd lent).

A `deew -u` / `deew --update` a legújabb kiadásra frissíti a deew-t, valamint a deew-gui-t és a deew-web-et, ha ott vannak mellette (megmutatja, mi változik, és előbb rákérdez, az `-np` kihagyja a kérdést). A `deew -u all` a hiányzókat is telepíti. macOS-en a deew-gui.app-ot az /Applications (vagy a ~/Applications) mappában is megtalálja.

Minden egy mappába kerül:

| | Windows | Linux | macOS |
|:--|:--|:--|:--|
| CLI | `deew.exe` | `deew` | `deew-macos` |
| GUI (opcionális) | `deew-gui.exe` | `deew-gui` | `deew-gui.app` (a `deew-gui-macos.zip`-ből) |
| web UI (opcionális) | `deew-web.exe` | `deew-web` | `deew-web-macos` |
| eszközök | `ffmpeg.exe`, `ffprobe.exe`, `truehdd.exe`, `dee_shim.exe` | `ffmpeg`, `ffprobe`, `truehdd`, `dee_shim` | `ffmpeg`, `ffprobe`, `truehdd`, `dee_shim` |

valamint a `config.toml`, a `dee/` (`dee_ddp_encoder`, `dee_dthd_encoder`, ... `license.lic`) és a `temp/`.

## Dolby Encoding Engine telepítése
- Windowson telepítsd fel a [VisualCppRedist AIO](https://github.com/abbodi1406/vcredist/releases)-t
- telepítsd fel a [DEE 6.7](https://customer.dolby.com/content-creation-and-delivery/dolby-encoding-engine-v670)-et, az operációs rendszerednek megfelelő verziót (Windows, Linux vagy macOS)
  - a DEE 5.2.1 és a régebbi verziók már nem támogatottak
- told a DEE eszközeit (`dee_ddp_encoder`, `dee_ac4_encoder`, ...) tartalmazó mappát a deew mellé `dee` néven, vagy told az eszközöket a PATH-ba
- a DEE Linux-verziója nem tartalmaz TrueHD encodert (`dee_dthd_encoder`): a [dthd-mac2linux](https://github.com/truehdd/dthd-mac2linux) a macOS-es változatból tud Linuxos `dee_dthd_encoder`-t buildelni, ezt told a DEE mappájába
- Apple silicon gépen a macOS-es eszközökhöz Rosetta 2 kell

## deew telepítése
### standalone buildet használva (Windows 10-11/Linux/macOS):
- töltsd le a legfrissebb `deew`-t innen: [https://github.com/pcrlnd/deew/releases](https://github.com/pcrlnd/deew/releases)
- Linuxon/macOS-en tedd futtathatóvá: `chmod +x deew` / `chmod +x deew-macos`
- futtasd: `deew.exe` / `deew` / `deew-macos`\
*(terminálból futtasd, duplaklikk nem fog működni)*
- az első futtatáskor készíteni fog egy config fájlt
- a `deew -gt` mindent letölt a deew mellé (a DEE kivételével)
- frissítés: futtasd a `deew -u` parancsot
- GUI és Web UI: a `deew -u all` letölti a `deew-gui`-t és a `deew-web`-et a deew mellé (utána a `deew -u` őket is frissíti). Fordítva is működik: kezdd a GUI-val, és a Utilities → Update and install all letölti a CLI-t (és a Web UI-t)
- GUI: Linuxon szükség van a WebKitGTK runtime-ra: `libwebkit2gtk-4.1-0` - Debian/Ubuntu, `webkit2gtk4.1` - Fedora, `webkit2gtk-4.1` - Arch (a Windows 10/11 már tartalmazza a szükséges `WebView2` runtime-ot)

## Buildelés
### deew CLI (Windows/Linux/macOS):
- telepítsd a Rustot, ha még nincs fent: [https://rustup.rs](https://rustup.rs)
- `cargo install deew`

### GUI:
- `cd gui && npm install && npm run tauri build -- --no-bundle` (a binárist a `gui/target/release/` mappában találod), fejlesztéshez használd: `npm run tauri dev`

### Web UI:
- `cd gui && npm install && npm run build && cargo build -p deew-web --release` (a binárist a `gui/target/release/` mappában találod)
