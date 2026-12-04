export type Feature = {
  text: string
  sub?: string[]
  /** A link shown after the text. */
  link?: { label: string; href: string }
}

export const features: Feature[] = [
  {
    text: "drives the command line tools of Dolby Encoding Engine 6.7 and creates the intermediate files in the background, giving you a proper tool",
  },
  {
    text: "encodes DD / DDP / DDP Atmos / TrueHD / TrueHD Atmos / AC4 / AC4 Atmos / AC4 IMS / AAC",
  },
  {
    text: "encodes Dolby Atmos masters / TrueHD Atmos / DTS:X / Auro-3D to DDP Atmos / TrueHD Atmos / AC4 Atmos / AC4 IMS using truehdd and harletty",
  },
  {
    text: "runs multiple encodes in parallel for batch encoding, see the",
    link: {
      label: "config documentation",
      href: "https://github.com/pcrlnd/deew/blob/main/config.md",
    },
  },
  { text: "works on Windows, Linux and macOS" },
  {
    text: "automatic sample rate conversion using ffmpeg's soxr resampler in case of an unsupported sample rate",
  },
  {
    text: "automatic channel swapping for 7.1 sources (DEE swaps Ls Rs with Lrs Rrs for some reason)",
  },
  { text: "automatically compensates for the delay of the encoders" },
  { text: "works even with video inputs" },
  {
    text: "versatile delay option that supports ms, s and also frame@fps formats, parsing delay from filenames also supported",
  },
  {
    text: "the tool chain page shows how deew connects ffprobe, ffmpeg, truehdd, harletty, dee_shim and the DEE tools, with the exact options it passes to each one for every format:",
    link: { label: "deew.app/tool-chain", href: "/tool-chain" },
  },
]
