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

<p align="center"><a href="https://github.com/pcrlnd/deew/blob/main/install_build.md">Installation and building</a>
 • <a href="https://github.com/pcrlnd/deew/blob/main/config.md">Config documentation</a></p>

## DDP encoding has never been so easy!

![img](website/terminal.gif)

# Description
- drives the command line tools of Dolby Encoding Engine 6.7 and creates the intermediate files in the background, giving you a proper tool
- encodes DD, DDP, DDP Atmos, TrueHD, TrueHD Atmos, AC4, AC4 Atmos, AC4 IMS (immersive stereo) and AAC (always 2.0, mono inputs are rejected)
- re-encodes TrueHD Atmos to DDP Atmos / TrueHD Atmos / AC4 Atmos from the Atmos master (raw `.thd` or a container like mkv/mka/m2ts, use `-ti` to select the track; decoded with truehdd, DDP Atmos and TrueHD Atmos use dee_shim to stop DEE smoothing the object positions a second time)
- encodes DTS:X and Auro-3D (in 24-bit DTS-HD MA, or in 24-bit FLAC, PCM and TrueHD with a harletty that reads PCM, `--codec wav`; ffmpeg pipes the decoded wav, bit-exact) to DDP Atmos / TrueHD Atmos / AC4 Atmos / AC4 IMS (raw `.dts` or a container): harletty decodes them into an Atmos master, which goes into DEE like a TrueHD Atmos source; harletty's DTS:X decoding is based on reverse engineering, some DTS:X layouts are marked experimental (deew warns about them), check the result. Every other format decodes DTS with ffmpeg as before (the DTS:X / Auro-3D track as its 5.1 / 7.1 bed)
- reads Dolby Atmos masters directly: ADM BWF (`.wav`/`.bwf` with `chna` and `axml` chunks) and DAMF (`.atmos` with its `.atmos.audio` and `.atmos.metadata`) go straight into DEE for `ddp-atmos`, `thd-atmos`, `ac4-atmos` and `ac4-ims` (no truehdd, no ffmpeg), and `-mo` measures them; `dd`/`ddp` get a 5.1 (or `-dm 2`/`1`) render of the master from DEE
- runs multiple encodes in parallel for batch encoding (see `max_instances` in the [config documentation](https://github.com/pcrlnd/deew/blob/main/config.md))
- works on Windows, Linux and macOS
- automatic sample rate conversion using ffmpeg's soxr resampler in case of an unsupported sample rate
  - for DD/DDP/AC4 unsupported rates will be converted to 48 kHz
  - for TrueHD unsupported rates will be converted to 48 kHz if source sample rate is lower than 72 kHz, otherwise will be converted to 96 kHz
- automatic channel swapping for 7.1 sources (DEE swaps Ls Rs with Lrs Rrs for some reason)
- automatically compensates for the delay of the encoders: 256 samples for DD/DDP, 2048 for AC4, 1710 / 1702 / 1600 for AAC (up to 71 / 72–87 / from 88 kbps), 32 more when DEE does the downmix (TrueHD has none)
- works even with video inputs
- AC4 `-dn` (loudness measurement) doesn't support 7.1 sources
- versatile delay option that supports ms, s and also frame@fps formats, parsing delay from filenames also supported

The [deew tool chain](https://deew.app/tool-chain) page shows how deew connects ffprobe, ffmpeg, truehdd, harletty, dee_shim and the DEE tools, with the exact options it passes to each one for every format.

# Installation and building
Requirements, where deew looks for the programs, installing Dolby Encoding Engine, installing deew (standalone build or `cargo install`), building from source, the GUI and the Web UI: [install_build.md](https://github.com/pcrlnd/deew/blob/main/install_build.md).

The config file (`config.toml`, created on the first run) is documented in [config.md](https://github.com/pcrlnd/deew/blob/main/config.md).

# Usage
Run `deew -h` to see the options, `deew -fh` (`--full-help`) shows all of them, including the advanced ones.

# Examples
<details>
<summary>Show examples</summary>

`deew -i *thd`\
TrueHD -> DDP encoding

`deew -b 768 -i *flac`\
DDP encoding at 768kbps

`deew -f ddp-atmos -i *thd`\
TrueHD Atmos -> DDP Atmos encoding from the Atmos master (uses truehdd and dee_shim)

`deew -f thd-atmos -i *thd`\
TrueHD Atmos -> TrueHD Atmos re-encode (16 elements, uses truehdd and dee_shim)

`deew -f ac4-atmos -b 448 -i *thd`\
TrueHD Atmos -> AC4 Atmos encoding at 448kbps

`deew -f ddp-atmos -i *mkv`\
DTS:X or Auro-3D (DTS-HD MA, FLAC, PCM, TrueHD) -> DDP Atmos encoding (uses harletty and dee_shim)

`deew -f ac4-ims -i *thd`\
TrueHD Atmos -> AC4 immersive stereo (`--ac4-ims-mode music` for music)

`deew -f ddp-atmos -i master.atmos`\
DDP Atmos from a DAMF Atmos master (ADM BWF `.wav` works the same way)

`deew -f dd -i *dts -k`\
`deew -f ddp -i *dts`\
encode multiple formats/bitrates while creating the temp file only once

</details>

# Discussion and Support
[https://t.me/deew_supp](https://t.me/deew_supp)

# Donate
If you like deew, you can support the people behind it on Ko-fi or with Monero.

pcroland:
- <img src="https://deew.app/ko-fi.svg" height="14"> [Ko-fi](https://ko-fi.com/pcrlnd)
- <img src="https://deew.app/monero.svg" height="14"> Monero:
  ```
  42pcroLMNqQbs87sSuNNTk8E8XHD88NhnSAx3exA3s1mHWAAyKH1oBw7dScYVRx3VJhUZT96QZNeo9Uw2qL72kwoHxVBXmL
  ```

rainbaby (developer of truehdd and dee_shim):
- <img src="https://deew.app/monero.svg" height="14"> Monero:
  ```
  47BgNcwYCWhSHB3WMd7CPLX3Yb4Kz8TCsGJaUmX7KqG895UKvixks6yje3GSa489XR97FLQMcUaSacAHbMbF2xWz7dvyX9U
  ```
