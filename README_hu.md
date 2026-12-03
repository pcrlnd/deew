[![builds](https://img.shields.io/github/actions/workflow/status/pcrlnd/deew/build.yaml?logo=github&style=flat-square)](https://github.com/pcrlnd/deew/actions/workflows/build.yaml)
[![github_release](https://img.shields.io/github/v/release/pcrlnd/deew?logo=github&color=70920c&style=flat-square)](https://github.com/pcrlnd/deew/releases)
[![crates_release](https://img.shields.io/crates/v/deew?logo=rust&style=flat-square)](https://crates.io/crates/deew)
[![license](https://img.shields.io/github/license/pcrlnd/deew?color=blueviolet&style=flat-square)](https://github.com/pcrlnd/deew/blob/main/LICENSE)
\
[![telegram](https://telegram-badge.vercel.app/api/telegram-badge?channelId=@deew_supp&style=flat-square&label=Discussion+and+support)](https://t.me/deew_supp)
\
[![commits](https://img.shields.io/github/last-commit/pcrlnd/deew?color=355ab8&logo=github&style=flat-square)](https://github.com/pcrlnd/deew/commits/main)
[![open_issues](https://img.shields.io/github/issues/pcrlnd/deew?color=718bcd&logo=github&style=flat-square)](https://github.com/pcrlnd/deew/issues)
[![closed_issues](https://img.shields.io/github/issues-closed/pcrlnd/deew?color=253e80&logo=github&style=flat-square)](https://github.com/pcrlnd/deew/issues?q=is%3Aissue+is%3Aclosed)
\
[![name](https://img.shields.io/badge/platform-win%20%7C%20linux%20%7C%20osx-eeeeee?style=flat-square)](https://github.com/pcrlnd/deew)
[![name](https://img.shields.io/badge/DEE-6.7.0-green?logoColor=white&logo=data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAABAAAAAMCAYAAABr5z2BAAAA9ElEQVQokZXSzypFURQG8N89LsnEv1KGBp5CKU9wBygPIJ5AeYM7MjLAzMBAmRuYyszU3AOgG6GQpZ19OM69Tny1Wu39rVXfWt9qRcQaljCOUbygh3c/MYQJDOMZ9zhvYwEb+hG1n9aAmlaBkfzYwQo2cZUbqnGJdSxjP/eMiYi9+MRiRKjEWXzjpMZ1MnNUVORM1+R1ck6jrNa4qZJrD5irRFrUHW4aahRNJN7w2lTQpCBhBpN/VfBU4w5yTr53a1war0/BPK7zQW1lS0tsYxa7eMDcFxMRhxW7/ovjpOAUj9madMppabe/nHKyOvWkcXu4+AAd1Ju1TsOvFgAAAABJRU5ErkJggg==&color=eeeeee&style=flat-square)](https://customer.dolby.com/content-creation-and-delivery/dolby-encoding-engine-v670)
<hr>
<p align="center"><img width="400" src="https://raw.githubusercontent.com/pcrlnd/deew/main/logo/logo-text-side-by-side.svg"><br>Dolby Encoding Engine Wrapper</p>

<p align="center"><a href="https://github.com/pcrlnd/deew/blob/main/README.md">English readme</a>
 • <a href="https://github.com/pcrlnd/deew/blob/main/README_hu.md">Magyar leírás</a></p>

<p align="center"><a href="https://github.com/pcrlnd/deew/blob/main/install_build_hu.md">Telepítés és buildelés</a>
 • <a href="https://github.com/pcrlnd/deew/blob/main/config_hu.md">Config leírás</a></p>

## DDP encode-olás még sosem volt ilyen egyszerű!

![img](website/terminal.gif)

# Leírás
- a Dolby Encoding Engine 6.7 parancssori eszközeit vezérli, és a háttérben létrehozza az intermediate fájlokat, rendes felületet adva
- DD, DDP, DDP Atmos, AC4, AC4 Atmos, AC4 IMS (immersive stereo), AAC (mindig 2.0, mono inputot elutasít) és TrueHD encode-olás
- a TrueHD Atmos-t az Atmos masterből kódolja újra DDP Atmos / TrueHD Atmos / AC4 Atmos formátumba (nyers `.thd` vagy konténer, pl. mkv/mka/m2ts, a sávot a `-ti`-vel lehet kiválasztani; truehdd-vel dekódolja, a DDP Atmos és a TrueHD Atmos a dee_shim-et használja, hogy a DEE ne simítsa az objektumpozíciókat másodszor is)
- Dolby Atmos mastereket közvetlenül olvas: az ADM BWF (`.wav`/`.bwf` `chna` és `axml` chunkokkal) és a DAMF (`.atmos` az `.atmos.audio` és `.atmos.metadata` fájlokkal) a `ddp-atmos`, `thd-atmos`, `ac4-atmos` és `ac4-ims` formátumoknál egyenesen a DEE-be megy (truehdd és ffmpeg nélkül), az `-mo` megméri őket; a `dd`/`ddp` a DEE-től kap 5.1-es (vagy `-dm 2`/`1`) renderelést a masterből
- több kódolást párhuzamosan futtat batch encodingnál (lásd a `max_instances`-t a [config leírásban](https://github.com/pcrlnd/deew/blob/main/config_hu.md))
- működik Windowson, Linuxon és macOS-en
- automatikus mintavételezésiráta-konvertálás ffmpeg soxr resamplerét használva nem támogatott mintavételezési ráta esetén
  - DD/DDP/AC4 esetén a mintavételezési rátát 48 kHz-re konvertálja
  - TrueHD esetén a mintavételezési rátát 48 kHz-re konvertálja, ha a forrásé kisebb mint 72 kHz, fölötte 96 kHz-re
- automatikus csatornafelcserélés 7.1-es forrásoknál (DEE valamiért megcseréli az Ls, Rs csatornákat az Lrs, Rrs-sel)
- automatikusan kompenzálja az encoderek késleltetését: DD/DDP esetén 256, AC4 esetén 2048, AAC esetén 1710 / 1702 / 1600 minta (71 kbps-ig / 72–87 / 88 kbps-től), plusz 32, ha a downmixet a DEE végzi (a TrueHD-nél nincs)
- akár videó inputokkal is működik
- az AC4 `-dn` (hangosságmérés) nem támogat 7.1-es forrást
- sokoldalú delay opció, ami támogat ms, s and és frame@fps formát is, delay parse-olása fájlnévből szintén támogatott

A [deew tool chain](https://deew.app/tool-chain) oldal megmutatja, hogyan köti össze a deew az ffprobe-ot, az ffmpeg-et, a truehdd-t, a dee_shim-et és a DEE eszközeit, és formátumonként pontosan milyen opciókat ad át mindegyiknek.

# Telepítés és buildelés
Követelmények, hol keresi deew a programokat, a Dolby Encoding Engine telepítése, a deew telepítése (standalone build vagy `cargo install`), a buildelés forrásból, a GUI és a Web UI: [install_build_hu.md](https://github.com/pcrlnd/deew/blob/main/install_build_hu.md).

A config fájl (`config.toml`, az első futtatáskor készül) leírása: [config_hu.md](https://github.com/pcrlnd/deew/blob/main/config_hu.md).

# Használat
Az opciókat a `deew -h` mutatja, a `deew -fh` (`--full-help`) mindet, a haladókat is.

# Példák
<details>
<summary>Példák megjelenítése</summary>

`deew -i *thd`\
TrueHD -> DDP encode-olás

`deew -b 768 -i *flac`\
DDP encode-olás 768kbps-kel

`deew -f ddp-atmos -i *thd`\
TrueHD Atmos -> DDP Atmos encode-olás az Atmos masterből (truehdd-t és dee_shim-et használja)

`deew -f thd-atmos -i *thd`\
TrueHD Atmos -> TrueHD Atmos újrakódolás (16 elem, truehdd-t és dee_shim-et használja)

`deew -f ac4-atmos -b 448 -i *thd`\
TrueHD Atmos -> AC4 Atmos encode-olás 448kbps-kel

`deew -f ac4-ims -i *thd`\
TrueHD Atmos -> AC4 immersive stereo (zenéhez `--ac4-ims-mode music`)

`deew -f ddp-atmos -i master.atmos`\
DDP Atmos DAMF Atmos masterből (az ADM BWF `.wav` ugyanígy működik)

`deew -f dd -i *dts -k`\
`deew -f ddp -i *dts`\
több formátum/bitráta kódolása egy ideiglenes fájl készítésével

</details>

# Beszélgetés és support
[https://t.me/deew_supp](https://t.me/deew_supp)

# Támogatás
Ha tetszik a deew, Ko-fi-on vagy Moneróval támogathatod a mögötte álló embereket.

pcroland:
- <img src="https://deew.app/ko-fi.svg" height="14"> [Ko-fi](https://ko-fi.com/pcrlnd)
- <img src="https://deew.app/monero.svg" height="14"> Monero:
  ```
  42pcroLMNqQbs87sSuNNTk8E8XHD88NhnSAx3exA3s1mHWAAyKH1oBw7dScYVRx3VJhUZT96QZNeo9Uw2qL72kwoHxVBXmL
  ```

rainbaby (a truehdd és a dee_shim fejlesztője):
- <img src="https://deew.app/monero.svg" height="14"> Monero:
  ```
  47BgNcwYCWhSHB3WMd7CPLX3Yb4Kz8TCsGJaUmX7KqG895UKvixks6yje3GSa489XR97FLQMcUaSacAHbMbF2xWz7dvyX9U
  ```
