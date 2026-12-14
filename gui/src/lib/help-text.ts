// Tooltip texts, taken from the help text of the CLI (src/help.rs).

export const HELP = {
  input: "Audio file(s) or folder(s).",
  trackIndex:
    "Select audio track of input(s): N or a:N is the Nth audio track (0 is the first), s:N is the stream with index N of the container (it has to be an audio stream).\nExamples: 0, a:1, s:3\nAtmos masters (ADM BWF, DAMF) ignore it.\nDefault: 0",
  output:
    "Specifies output directory.\nDefault: your home folder (the GUI runs deew from there).\nThe value is saved as path in the [output] section of config.toml.",
  outputToInput:
    "Save each output next to its input file.\nThis overrides the output directory (its value is kept).\nThe setting is saved as to_input in the [output] section of config.toml.",
  format:
    "Options: DD / DDP / DDP Atmos / TrueHD / TrueHD Atmos / AC4 / AC4 Atmos / AC-4 IMS / AAC (dd / ddp / ddp-atmos / thd / thd-atmos / ac4 / ac4-atmos / ac4-ims / aac).\nThe Atmos formats need a TrueHD Atmos, DTS:X or Auro-3D input or an Atmos master (ADM BWF .wav, DAMF .atmos): DDP Atmos and TrueHD Atmos use dee_shim, TrueHD Atmos sources are decoded with truehdd, DTS:X and Auro-3D sources with harletty (Auro-3D is read from 24-bit DTS-HD MA, and from 24-bit FLAC, PCM and TrueHD with a harletty that reads PCM). TrueHD Atmos has no bitrate.\nAC-4 IMS (immersive stereo, .ac4) takes a 5.1 / 5.0 / 7.0 / 7.1 or an Atmos input (TrueHD Atmos decoded with truehdd, DTS:X or Auro-3D with harletty, or a master), not both in one run.\nAtmos masters can also be rendered to DD / DDP (5.1), not to TrueHD, AC4 or AAC.\nDefault: ddp",
  bitrate:
    "Bitrates DEE can do for the selected format (see Utilities > List bitrates).\nDefault: taken from the config (see Utilities > Show config).",
  downmix:
    "Specifies downmix, only works for DD/DDP/AC4/AAC and TrueHD (not AC-4 IMS) (DD/DDP: 1.0, 2.0 or 5.1; AC4: 2.0 or 5.1; AAC: 2.0; TrueHD: 2.0 or 5.1, downmixed by ffmpeg).\nDD and AC4 will be automatically downmixed to 5.1 in case of a 7.1 source.\nAAC is always 2.0 (mono input is not supported).",
  delay:
    "Specifies delay as ms, s or frame@FPS.\nFPS can be a number, division or ntsc / pal.\nExamples: -5.1ms, +1,52s, -24@pal, +10@24000/1001\nDefault: 0ms or parsed from filename.\nNegative values are passed as -d=-0ms automatically.",
  drc: "Specifies drc profile.\nOptions: none / film_light / film_standard / music_light / music_standard / speech\nnone (default): no DRC, uses dee_shim for TrueHD; not available for AC4, which uses music_light.\nAC-4 IMS: none by default, music mode takes only music_light.\nNot used for AAC.",
  dialnorm:
    "Applied dialnorm value, between -31 and 0 (in case of 0 DEE's measurement will be used).\nDoesn't work for AAC, AC4 Atmos and AC-4 IMS.\nDefault: 0",
  instances:
    "Specifies how many encodes can run at the same time.\nExamples: 1, 4, 50%\n50% means 4 on a cpu with 8 threads. One DEE can use 2 threads so 50% can utilize all threads.\nThis option overrides the config's number. Default: 50% (see config).",
  showAdvanced:
    "Shows the options that only the full help (-fh) of the CLI lists.\nHidden options keep their values.",
  pipe: "ffmpeg's audio goes straight into DEE without a temp .wav.\nauto: the pipe, except on Windows when 2 or more encodes run at once.\nalways: always the pipe.\nnever: never the pipe, always a temp .wav.\nOnly works for DD/DDP/AC4/AAC and Measure only.\nDefault: from the config (pipe)",
  ddpMode:
    "Profile of 7.1 DDP, 5.1 and below are not affected.\nstandard: E-AC-3 only, 384-1792 kbps, uses dee_shim.\nbluray: AC-3 core + E-AC-3, 768-1664 kbps, also plays on AC-3 only devices.\nDefault: from the config's [defaults] (ddp_mode, ddp_atmos_mode, ac4_ims_mode) (see Utilities > Show config).",
  ac4ImsMode:
    "Profile of AC-4 IMS.\ngeneral: films/TV, music: no dialogue enhancement, DRC music_light.\nDefault: from the config's [defaults] (ddp_mode, ddp_atmos_mode, ac4_ims_mode) (see Utilities > Show config).",
  ddpAtmosMode:
    "Profile of DDP Atmos.\nstreaming: 5.1 with Atmos, 384-1024 kbps, the format of streaming services, best device support.\nstandard: 7.1 with Atmos, E-AC-3 only, 768-2048 kbps.\nbluray: 7.1 with Atmos, AC-3 core + E-AC-3, 1152-1664 kbps.\nDefault: from the config's [defaults] (ddp_mode, ddp_atmos_mode, ac4_ims_mode) (see Utilities > Show config).",
  disableLfe:
    "Removes the LFE channel from a 5.1 or 7.1 input. DD and DDP output real 5.0 / 7.0 (7.0 DDP needs dee_shim); TrueHD and AC4 can't leave the LFE out, so it is kept silent. Not used for AAC (always stereo), Atmos or AC-4 IMS.",
  surroundPhaseShift:
    "DEE's 90° phase shift of the surround channels (DD, DDP and DDP Atmos; no effect on mono and stereo, DDP Atmos uses dee_shim's --phase90).\nDefault: on (config: surround_phase_shift)",
  lowPassFilter:
    "DEE's 120 Hz low-pass filter on the LFE channel (DD and DDP only, not DDP Atmos).\nDefault: on (config: low_pass_filter)",
  surround3dbAttenuation:
    "3 dB attenuation of the surround channels (DD, DDP and TrueHD; TrueHD asks first because the output won't be identical to the source).\nDefault: off (config: surround_3db_attenuation)",
  warpMode:
    "Warp mode of truehdd (TrueHD Atmos sources) and harletty (DTS:X and Auro-3D sources), only used when the source has none (DDP Atmos, TrueHD Atmos, AC-4 Atmos, AC-4 IMS and Measure only).\nDefault: from the source's metadata (config: truehdd_warp_mode)",
  truehddBedConform:
    "truehdd's bed conformance, for TrueHD Atmos sources whose bed comes out as objects; DTS:X and Auro-3D sources are always conformed (DDP Atmos, TrueHD Atmos, AC-4 Atmos, AC-4 IMS and Measure only).\nDefault: off (config: truehdd_bed_conform)",
  truehddFillGaps:
    "Fills missing time in TrueHD Atmos sources with silence so they stay in sync: a remux can drop audio at a seamless branch, at most 75 ms at each place. DTS:X and Auro-3D sources are not affected (DDP Atmos, TrueHD Atmos, AC-4 Atmos, AC-4 IMS and Measure only).\nDefault: on (config: truehdd_fill_gaps)",
  outputName:
    "The name of the output file, only with a single input file (greyed out otherwise). deew adds the extension; a name with a folder is an error, use the output directory for that. The characters : * ? \" < > | become _.\nDefault: the input's name (see the template)",
  outputTemplate:
    "The name of each output file without the extension, from placeholders: {stem} (input name without extension and delay tag), {name} (with the delay tag), {format}, {codec}, {channels}, {bitrate}, {lang} and {title} (tags of the audio track), {track}. Empty values drop out with a neighbouring separator (. space _ -).\nDefault: from the config (output template), {stem}. Ignored when an output name is set.",
  keepTemp: "Keep temp files.",
  keepLog:
    "Keep TrueHD's encode log and write a .deew-log.html report next to each output.",
  measureOnly:
    "Only measures the loudness of the source with DEE, no encoding.\nThe format and the encoding options are ignored.\nTrueHD Atmos sources and Atmos masters are measured as Atmos (DTS:X and Auro-3D are decoded with ffmpeg).",
  longArgument: "Print ffmpeg and DEE arguments for each input.",
  noPrompt: "Skip confirmation questions, print them as notes and continue.",
  info: {
    "-h": "Show the help text of the CLI.",
    "-fh": "Show the full help text of the CLI, with the advanced options too.",
    "-v": "Show version.",
    "-lb": "List bitrates that DEE can do for each format.",
    "-pl": "Show all logo variants you can set in the config.",
    "-cl": "Show changelog.",
    "-c": "Show config and config location.",
    "-gc": "Generate a new config next to the deew CLI.",
    "-gt":
      "Download ffmpeg, ffprobe, truehdd, harletty and dee_shim next to the deew CLI (everything except DEE), only what is missing or out of date.",
    "-u": "Update deew, and deew-gui and deew-web next to it, to the latest release.",
    "-u all":
      "Update deew and install deew-gui and deew-web too if they are missing.",
  },
} as const
