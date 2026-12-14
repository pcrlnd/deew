# deew config

<p align="center"><a href="https://github.com/pcrlnd/deew/blob/main/docs/config.md">English</a>
 • <a href="https://github.com/pcrlnd/deew/blob/main/docs/config_hu.md">Magyar</a></p>

The config file is `config.toml`, next to the deew executable. Everything in it is a default: every key that has a command line option is overridden by that option for one run, and the program's own default is used for every key you leave out (only `config_version`, `logo`, `summary_sections` and `[defaults]` with `[defaults.bitrates]` have to be there).

## Contents
- [Where the config is and how to handle it](#where-the-config-is-and-how-to-handle-it)
- [Top level keys](#top-level-keys): [config_version](#config_version), [logo](#logo), [summary_sections](#summary_sections)
- [\[defaults\]](#defaults):
  [pipe](#pipe), [max_instances](#max_instances), [temp_path](#temp_path), [output_path](#output_path), [output_to_input](#output_to_input), [output_template](#output_template),
  [ddp_mode](#ddp_mode), [ddp_atmos_mode](#ddp_atmos_mode), [ac4_ims_mode](#ac4_ims_mode),
  [surround_phase_shift](#surround_phase_shift), [surround_3db_attenuation](#surround_3db_attenuation), [low_pass_filter](#low_pass_filter),
  [truehdd_warp_mode](#truehdd_warp_mode), [truehdd_bed_conform](#truehdd_bed_conform), [truehdd_fill_gaps](#truehdd_fill_gaps)
- [\[defaults.bitrates\]](#defaultsbitrates)
- [\[gui_web\]](#gui_web) and [\[gui_web.web_users\]](#gui_webweb_users)

## Where the config is and how to handle it
- `config.toml` lives next to the deew executable (deew-gui and deew-web use the config of the CLI they run). On macOS, with `deew-gui.app` in Applications, it is in `~/Library/Application Support/deew/`.
- `deew -c` / `deew --config` shows the location and the current config.
- `deew -gc` / `deew --generate-config` writes a fresh default config, it asks before it overwrites an existing one (`-np` skips the question, the old file is then overwritten).
- On the first run without a config deew creates the default one and stops, so you can look at it before the first encode.
- `deew -lb` / `deew --list-bitrates` lists the bitrates DEE can do for each format (the valid values of [defaults.bitrates](#defaultsbitrates)), `deew -pl` shows the logos [logo](#logo) can select.
- A key that is missing falls back to the program's default, a key with an invalid value stops deew with an error that names it. Unknown keys are ignored.

## Top level keys

### config_version
`config_version = 2`

The layout of the file. deew reads version 2. A file without it is a v1 config and deew updates it to this layout automatically (the old file is kept as `config_v1.toml`); any other number is an error (`unsupported config_version N`). Don't change it.

### logo
`logo = 1`

The ASCII logo deew prints at the start of an encode. `1`-`3` pick a variant, `0` turns it off. Default: `1`. `deew -pl` / `deew --print-logos` shows all variants. No command line override.

### summary_sections
`summary_sections = ['input_info', 'output_info', 'other']`

Which parts of the summary table are printed before an encode starts. It is a list of names, a part is shown when its name is in the list. The sections are printed in the order of your list, a name may appear only once, an unknown name is an error. `[]` shows no summary at all.

| name | shows |
|:--|:--|
| `deew_info` | deew's version and the latest release |
| `binaries` | the programs deew found (ffmpeg, DEE, truehdd, ...) with their versions and the latest ones |
| `input_info` | the inputs: source, channels, bit depth, number of files |
| `output_info` | what will be written: format, profile, channels, bitrate, dialnorm, directory, file names |
| `other` | max instances, piping, truehdd / harletty settings, delay, temp path |

Default: `input_info`, `output_info`, `other`. No command line override.

## [defaults]
The values deew uses when you don't give the matching option.

### pipe
`pipe = 'auto'`

Whether ffmpeg's decoded audio goes straight into DEE (a pipe) or through a temp `.wav` file first. The pipe is faster and needs no temp space. It is used for DD, DDP, AC4, AAC and `-mo`.
- `'auto'` (default): the pipe on Linux and macOS always; on Windows only while fewer than 2 encodes run at once, because DEE's named pipe is much slower when several encodes run in parallel (those use the temp `.wav`).
- `'always'`: always the pipe.
- `'never'`: never the pipe, use it when the pipe causes problems with your setup.

Old configs used `true` / `false`; they still work (`true` is `'auto'`, `false` is `'never'`). Override for one run: `-p` / `--pipe auto|always|never`.

### max_instances
`max_instances = '50%'`

How many encodes run at the same time (when you give several inputs). A number (`4`) is that many encodes, a string with a percent sign (`'50%'`) is that share of your CPU threads: `'50%'` is 4 on an 8-thread CPU. One DEE can use 2 threads, so `'50%'` can use every thread. The result is limited to between 1 and your thread count. Examples: `1` (one at a time), `4`, `'50%'`, `'100%'`. Default: `'50%'`. Override for one run: `-in` / `--instances`.

### temp_path
`temp_path = ''`

The folder for the temporary files (decoded `.wav`s, DEE's work folders, logs). Empty (default) is the folder `temp` next to the deew executable. Otherwise an absolute path, or a path relative to the **current directory** you run deew from (not relative to deew or the config). The folder is created when it is missing. Put it on a fast drive with enough free space (a decoded 7.1 TrueHD can be several GB). Override for one run: `-tp` / `--temp-path DIRECTORY` (full help, `-fh`); the summary's "Temp path" row shows the path in effect.

### output_path
`output_path = ''`

The folder the encoded files are saved to. Empty (default) is the current directory (in deew-gui and deew-web: your home folder, `/home/user`, `C:\Users\user`, ...). The folder is created when it is missing. Override for one run: `-o` / `--output DIRECTORY`. [output_to_input](#output_to_input) overrides it.

### output_to_input
`output_to_input = false`

`true` saves each output next to its input file, whatever [output_path](#output_path) or `-o` says. Default: `false`. Turn it on for one run with `-oi` / `--output-to-input` (that overrides `-o` too).

### output_template
`output_template = '{stem}'`

The name of each output file without the extension (deew adds `.ec3`, `.ac3`, `.thd`, `.ac4`, `.m4a`, ...). Placeholders:

| placeholder | value |
|:--|:--|
| `{stem}` | the input's name without extension and delay tag |
| `{name}` | the input's name without extension, the delay tag kept |
| `{format}` | the format: `ddp`, `thd`, `ac4`, ... |
| `{codec}` | the codec's name: `DDP`, `TrueHD Atmos`, ... |
| `{channels}` | `2.0`, `5.1`, `7.1`, ... |
| `{bitrate}` | the bitrate in kbps, empty for TrueHD |
| `{lang}`, `{title}` | tags of the audio track |
| `{track}` | the `-ti` value |

Empty values drop out together with a neighbouring separator. Examples for the input `Movie.thd` (English track) encoded to DDP 5.1 at 1024 kbps:
- `'{stem}'` (default): `Movie`
- `'{stem}.{lang}'`: `Movie.eng`, and `Movie` when the track has no language tag
- `'{stem} [{codec} {channels}]'`: `Movie [DDP 5.1]`
- `'{stem}_{format}_{bitrate}'`: `Movie_ddp_1024`

An unknown placeholder is an error, an empty template is `{stem}`. Override for one run: `-ot` / `--output-template`, or name a single output with `-on` / `--output-name` (one input only).

### ddp_mode
`ddp_mode = 'standard'`

The profile of 7.1 DDP (5.1 and below are not affected).
- `'standard'` (default): E-AC-3 only, 384-1792 kbps, needs dee_shim.
- `'bluray'`: AC-3 core + E-AC-3, 768-1664 kbps, also plays on devices that only know AC-3.

Override for one run: `--ddp-mode`. `deew -lb` lists the exact bitrates.

### ddp_atmos_mode
`ddp_atmos_mode = 'streaming'`

The profile of `ddp-atmos` (needs truehdd or harletty, and dee_shim).
- `'streaming'` (default): 5.1 with Atmos, 384-1024 kbps, the format of streaming services, the best device support.
- `'standard'`: 7.1 with Atmos, E-AC-3 only, 768-2048 kbps.
- `'bluray'`: 7.1 with Atmos, AC-3 core + E-AC-3, 1152-1664 kbps.

Override for one run: `--ddp-atmos-mode`.

### ac4_ims_mode
`ac4_ims_mode = 'general'`

The profile of `ac4-ims` (immersive stereo for headphones and TV speakers, from 5.1 or Atmos sources).
- `'general'` (default): the normal profile.
- `'music'`: no dialogue enhancement, DRC `music_light`. DEE's music mode takes no other DRC, so `-r` can only be `music_light` with it.

Override for one run: `--ac4-ims-mode`.

### surround_phase_shift
`surround_phase_shift = true`

DEE's 90° phase shift on the surround channels, a part of how Dolby encodes surround. Works for DD, DDP and DDP Atmos. `false` turns it off. Default: `true`. Override for one run: `-sps on|off`.

### surround_3db_attenuation
`surround_3db_attenuation = false`

3 dB attenuation of the surround channels. Works for DD, DDP and TrueHD. `true` turns it on. For TrueHD deew asks before it starts, because the output is no longer identical to the source (`-np` skips the question). Default: `false`. Override for one run: `-s3a on|off`.

### low_pass_filter
`low_pass_filter = true`

DEE's 120 Hz low-pass filter on the LFE channel. Works for DD and DDP. `false` turns it off. Default: `true`. Override for one run: `-lpf on|off`.

### truehdd_warp_mode
`truehdd_warp_mode = ''`

The warp mode (how the objects are folded to speakers) for TrueHD Atmos sources (truehdd) and DTS:X / Auro-3D sources (harletty). It is only used when the source has none of its own.
- `''` (default): not passed, the source's metadata or the decoder's default decides.
- `'normal'`, `'warping'`, `'prologiciix'`, `'loro'`: the warp mode passed to the decoder.

Override for one run: `-wm` / `--warp-mode`.

### truehdd_bed_conform
`truehdd_bed_conform = false`

truehdd's bed conformance, for TrueHD Atmos sources whose bed comes out as objects. `true` turns it on. DTS:X and Auro-3D sources (harletty) are always conformed, this key does not change that. Default: `false`. Override for one run: `-bc on|off`.

### truehdd_fill_gaps
`truehdd_fill_gaps = true`

Fills missing time in TrueHD Atmos sources with silence, so the audio stays in sync with the video: a remux can drop audio at a seamless branch, and damaged frames can be skipped. At most 75 ms is filled at each place, and deew shows a warning with how much was filled. `false` turns it off: useful when unrelated streams were joined, where a join can look like a gap by chance. DTS:X and Auro-3D sources (harletty) are not affected. Default: `true`. Override for one run: `-fg on|off`.

## [defaults.bitrates]
The default bitrate (kbps) of each format and layout, used when you don't give `-b`:

| key | format |
|:--|:--|
| `dd_1_0`, `dd_2_0`, `dd_5_1` | DD |
| `ddp_1_0`, `ddp_2_0`, `ddp_5_1` | DDP |
| `ddp_7_1_standard`, `ddp_7_1_bluray` | 7.1 DDP, by [ddp_mode](#ddp_mode) |
| `ddp_atmos_streaming`, `ddp_atmos_standard`, `ddp_atmos_bluray` | DDP Atmos, by [ddp_atmos_mode](#ddp_atmos_mode) |
| `ac4_2_0`, `ac4_5_1`, `ac4_atmos` | AC4 and AC4 Atmos |
| `ac4_ims` | AC4 IMS |
| `aac_2_0` | AAC (always 2.0) |

Defaults: 128, 256, 640 for DD; 128, 256, 1024 for DDP; 1536 for both 7.1 profiles; 1024, 1536, 1536 for the Atmos profiles; 256, 448, 448 for AC4; 256 for AC4 IMS and AAC. The valid values depend on the format and profile: run `deew -lb` / `deew --list-bitrates`. A value that DEE doesn't accept is reported when the job starts. TrueHD has no bitrate. Override for one run: `-b` / `--bitrate`.

Only these 16 keys are allowed in this table.

## [gui_web]
Settings of deew-gui and deew-web. The CLI ignores this section, it only has to accept it.

- `theme = 'system'`: `'system'` follows the operating system, `'light'` or `'dark'` (deew-gui; deew-web keeps its own setting per browser).
- `scaling = '100%'`: the zoom of the deew-gui window, `'80%'` to `'150%'` (deew-web uses the browser's zoom).
- `window_size = '1100x900'`: the size of the deew-gui window in pixels (width x height), saved when the window was resized and kept its size for 2 seconds; a maximized window is not saved (deew-web ignores it).
- `use_system_font = false`: `true` uses the system's font instead of the bundled IBM Plex Sans.
- `title_bar = 'custom'`: `'custom'` draws deew-gui's own title bar, `'native'` uses the operating system's (deew-gui only, restart to apply).
- `progress = 'cli'`: `'cli'` shows the terminal output of the CLI, `'native'` shows progress bars, warnings and pop-up prompts in the window.
- `show_advanced_options = false`: `true` shows the options that only the full help (`-fh`) of the CLI lists in deew-gui and deew-web; the "Show advanced options" checkbox saves it.
- `minimum_output_height = 320`: the smallest height of the output area (CLI output, progress, utilities) in pixels, the page scrolls when the window is smaller.

## [gui_web.web_users]
The logins of deew-web (the browser version of the GUI), one `name = 'hash'` line per user. The table empty means no login is asked. The hash is an argon2 hash, never the password: generate it with

```
deew-web --hash-password
```

(it asks for the password and prints the hash). Two users:

```toml
[gui_web.web_users]
    alice = '$argon2id$v=19$m=19456,t=2,p=1$...'
    bob = '$argon2id$v=19$m=19456,t=2,p=1$...'
```

A name with spaces or dots has to be quoted: `'jane doe' = '...'`. deew-gui and the CLI ignore this table.
