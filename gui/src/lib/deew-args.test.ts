import { describe, expect, it } from "vitest"

import {
  DEFAULT_OPTIONS,
  PROGRAM_DD_FILTER_DEFAULTS,
  type DdFilterDefaults,
  buildArgs,
  formatCommand,
  quoteArg,
  type DeewOptions,
} from "./deew-args"

const opts = (patch: Partial<DeewOptions>): DeewOptions => ({
  ...DEFAULT_OPTIONS,
  ...patch,
})

describe("buildArgs", () => {
  it("omits options equal to their defaults", () => {
    expect(
      buildArgs(
        opts({
          inputs: ["a.mkv"],
          trackIndex: "0",
          format: "ddp",
          bitrate: "default",
          downmix: "none",
          drc: "none",
          dialnorm: "0",
          output: "  ",
          delay: " ",
          instances: "",
        })
      )
    ).toEqual(["-i", "a.mkv"])
  })

  it("emits every flag", () => {
    expect(
      buildArgs({
        inputs: ["a.mkv", "/b/c"],
        trackIndex: "2",
        output: "/out",
        format: "dd",
        bitrate: "640",
        downmix: "2",
        delay: "+5ms",
        drc: "speech",
        dialnorm: "-27",
        instances: "50%",
        pipe: "default",
        outputToInput: false,
        outputName: "",
        outputTemplate: null,
        ddpMode: "default",
        ddpAtmosMode: "default",
        ac4ImsMode: "default",
        disableLfe: false,
        surroundPhaseShift: null,
        lowPassFilter: null,
        surround3dbAttenuation: null,
        warpMode: "default",
        truehddBedConform: null,
        truehddFillGaps: null,
        keepTemp: true,
        keepLog: true,
        measureOnly: true,
        longArgument: true,
        noPrompt: true,
      })
    ).toEqual([
      "-i",
      "a.mkv",
      "/b/c",
      "-ti",
      "2",
      "-o",
      "/out",
      "-f",
      "dd",
      "-b",
      "640",
      "-dm",
      "2",
      "-d=+5ms",
      "-r",
      "speech",
      "-dn",
      "-27",
      "-in",
      "50%",
      "-k",
      "-kl",
      "-mo",
      "-la",
      "-np",
    ])
  })

  it("passes a negative delay in the -d=<value> form", () => {
    expect(buildArgs(opts({ delay: "-5ms" }))).toEqual(["-d=-5ms"])
    expect(buildArgs(opts({ delay: " -24@pal " }))).toEqual(["-d=-24@pal"])
    expect(buildArgs(opts({ delay: "+10@24000/1001" }))).toEqual([
      "-d=+10@24000/1001",
    ])
  })
})

describe("-on and -ot (output name)", () => {
  const single = { configTemplate: "{stem}", singleFile: true }
  const args = (o: Partial<DeewOptions>, naming = single) =>
    buildArgs(opts({ inputs: ["a.mkv"], ...o }), { naming })

  it("passes the name for a single file, after -o", () => {
    expect(args({ outputName: " Movie ", output: "/out" })).toEqual([
      "-i",
      "a.mkv",
      "-o",
      "/out",
      "-on",
      "Movie",
    ])
  })

  it("lets the name win over the template", () => {
    const o = { outputName: "Movie", outputTemplate: "{stem}.{lang}" }
    expect(args(o)).toEqual(["-i", "a.mkv", "-on", "Movie"])
  })

  it("passes the template only when it differs from the config", () => {
    expect(args({ outputTemplate: "{stem}" })).toEqual(["-i", "a.mkv"])
    expect(args({ outputTemplate: null })).toEqual(["-i", "a.mkv"])
    expect(args({ outputTemplate: "{name}" })).toEqual([
      "-i",
      "a.mkv",
      "-ot",
      "{name}",
    ])
    const config = { configTemplate: "{name}", singleFile: false }
    expect(args({ outputTemplate: "{name}" }, config)).toEqual(["-i", "a.mkv"])
    expect(args({ outputTemplate: "{stem}" }, config)).toEqual([
      "-i",
      "a.mkv",
      "-ot",
      "{stem}",
    ])
  })
})

describe("-sps, -lpf and -s3a (config-tied toggles)", () => {
  const full = (c: Partial<DdFilterDefaults>): DdFilterDefaults => ({
    ...PROGRAM_DD_FILTER_DEFAULTS,
    ...c,
  })
  const flags = (
    o: Partial<Parameters<typeof opts>[0]>,
    ddFilterDefaults?: Partial<DdFilterDefaults>
  ) =>
    buildArgs(opts(o), {
      ddFilterDefaults: ddFilterDefaults && full(ddFilterDefaults),
    })

  it("passes on/off when the toggle differs from the program default", () => {
    expect(flags({ surroundPhaseShift: false })).toEqual(["-sps", "off"])
    expect(flags({ lowPassFilter: false })).toEqual(["-lpf", "off"])
    expect(flags({ surround3dbAttenuation: true })).toEqual(["-s3a", "on"])
  })
})

describe("quoteArg / formatCommand", () => {
  it("single-quotes for POSIX", () => {
    expect(quoteArg("/m/My Movie.mkv", "posix")).toBe("'/m/My Movie.mkv'")
    expect(quoteArg("it's", "posix")).toBe(`'it'\\''s'`)
    expect(quoteArg("", "posix")).toBe("''")
    expect(quoteArg("a$b", "posix")).toBe("'a$b'")
    expect(quoteArg('say "hi"', "posix")).toBe(`'say "hi"'`)
    expect(quoteArg("-d=+1,52s", "posix")).toBe("-d=+1,52s")
    expect(quoteArg("-d=+10@24000/1001", "posix")).toBe("-d=+10@24000/1001")
  })

  it("double-quotes for Windows", () => {
    expect(quoteArg("C:\\My Movies\\a.mkv", "windows")).toBe(
      '"C:\\My Movies\\a.mkv"'
    )
    expect(quoteArg("", "windows")).toBe('""')
    expect(quoteArg('say "hi"', "windows")).toBe('"say \\"hi\\""')
    expect(quoteArg("C:\\dir with space\\", "windows")).toBe(
      '"C:\\dir with space\\\\"'
    )
    expect(quoteArg('a\\"b c', "windows")).toBe('"a\\\\\\"b c"')
    expect(quoteArg("a&b", "windows")).toBe('"a&b"')
  })

  it("formats a full command", () => {
    const args = buildArgs(
      opts({ inputs: ["/m/My Movie.mkv"], delay: "-5ms", noPrompt: true })
    )
    expect(formatCommand(args, "posix")).toBe(
      "deew -i '/m/My Movie.mkv' -d=-5ms -np"
    )
    expect(formatCommand(["-lb"], "windows")).toBe("deew -lb")
    expect(formatCommand(["-i", "C:\\My Movies\\a.mkv"], "windows")).toBe(
      'deew -i "C:\\My Movies\\a.mkv"'
    )
  })
})
