import { describe, expect, it } from "vitest"

import { formatSummary, summarizeProbe, type FileProbe } from "./probe"

const file = (patch: Partial<FileProbe> = {}): FileProbe => ({
  path: "a.mkv",
  channels: 6,
  sampleRate: 48000,
  bitDepth: 24,
  codec: "truehd",
  atmos: false,
  master: false,
  error: null,
  skipped: false,
  ...patch,
})

describe("summarizeProbe", () => {
  it("summarises consistent files", () => {
    const s = summarizeProbe([file(), file({ path: "b.mkv" })])
    expect(s).toEqual({
      files: 2,
      channels: 6,
      sampleRate: 48000,
      bitDepths: [24],
      codecs: ["truehd"],
      masters: [],
      onlyMasters: false,
      atmos: false,
      dtsx: false,
      auro: null,
      inputs: [
        { codec: "truehd", atmos: false, master: false, spatial: false },
      ],
      entries: [
        {
          path: "a.mkv",
          channels: 6,
          language: null,
          title: null,
          master: false,
        },
        {
          path: "b.mkv",
          channels: 6,
          language: null,
          title: null,
          master: false,
        },
      ],
      mismatches: [],
      errors: [],
      skipped: [],
    })
    expect(formatSummary(s)).toBe("5.1 - 48 kHz - 24-bit - 2 files")
  })

  it("reports mismatches like the CLI and has no common value", () => {
    const s = summarizeProbe([
      file(),
      file({ path: "b", channels: 2, sampleRate: 44100, bitDepth: 16 }),
    ])
    expect(s.mismatches).toEqual([
      "each input has to have the same sample rate: [48000, 44100]",
      "each input has to have the same channel count: [6, 2]",
    ])
    expect([s.channels, s.sampleRate]).toEqual([null, null])
    expect(formatSummary(s)).toBe("16/24-bit - 2 files")
  })

})
