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

## DDP encoding has never been so easy!

![img](website/terminal.gif)

## Contents
- [Description](#description)
- [Installation, building, config](#installation-building-config)
- [Usage](#usage)
- [Examples](#examples)
- [Discussion and support](#discussion-and-support)
- [Donate](#donate)

# Description
- drives the command line tools of Dolby Encoding Engine 6.7 and creates the intermediate files in the background, giving you a proper tool
- encodes DD / DDP / DDP Atmos / TrueHD / TrueHD Atmos / AC4 / AC4 Atmos / AC4 IMS / AAC
- encodes Dolby Atmos masters / TrueHD Atmos / DTS:X / Auro-3D to DDP Atmos / TrueHD Atmos / AC4 Atmos / AC4 IMS using truehdd and harletty
- runs multiple encodes in parallel for batch encoding (see [config documentation](https://github.com/pcrlnd/deew/blob/main/docs/config.md))
- automatic sample rate conversion using ffmpeg's soxr resampler in case of an unsupported sample rate
- automatic channel swapping for 7.1 sources (DEE swaps Ls Rs with Lrs Rrs for some reason)
- automatically compensates for the delay of the encoders
- works even with video inputs, select the audio track with `-ti`
- versatile delay option that supports ms, s and also frame@fps formats, parsing delay from filenames also supported

The [deew tool chain](https://deew.app/tool-chain) page shows how deew connects ffprobe, ffmpeg, truehdd, harletty, dee_shim and the DEE tools, with the exact options it passes to each one for every format.

# Installation, building, config
Install or update to the latest release:

Windows (PowerShell):
```powershell
irm https://deew.app/install.ps1 | iex
```

Linux / macOS:
```sh
curl -fsSL https://deew.app/install | sh
```

Adds deew to PATH, for the GUI it creates Desktop/Start Menu shortcuts on Windows, app menu entry on Linux, the app in Applications on macOS. The GUI and the Web UI are optional.

Requirements, where deew looks for the programs, installing Dolby Encoding Engine, installing deew, GUI and Web UI, building from source: [install_build.md](https://github.com/pcrlnd/deew/blob/main/docs/install_build.md).

The config file (`config.toml`, created on the first run) is documented in [config.md](https://github.com/pcrlnd/deew/blob/main/docs/config.md).

# Usage
CLI: Run `deew -h` to see the options, `deew -fh` (`--full-help`) shows all of them, including the advanced ones.

Web UI (`deew-web`):
- run it and open [http://127.0.0.1:8765](http://127.0.0.1:8765), use `--host 0.0.0.0` to make it reachable from other machines
- login: run the `deew-web --hash-password` command and add it to your config (see [config.md](https://github.com/pcrlnd/deew/blob/main/docs/config.md))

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

# Discussion and support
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
