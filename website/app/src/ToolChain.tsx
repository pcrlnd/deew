import {
  Children,
  isValidElement,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react"
import {
  AudioWaveformIcon,
  BlocksIcon,
  BoxIcon,
  CopyIcon,
  CpuIcon,
  FileAudioIcon,
  FileCheckIcon,
  FileInputIcon,
  FileJsonIcon,
  GaugeIcon,
  PackageOpenIcon,
  PuzzleIcon,
  Rows3Icon,
  ScanSearchIcon,
  SlidersHorizontalIcon,
  TerminalIcon,
  WorkflowIcon,
  type LucideIcon,
} from "lucide-react"

import { AnchorHeading } from "@/components/anchor-heading"
import { chains, loudnessTrees } from "./tool-chain/chains"
import { Chip } from "./tool-chain/chip"
import "./tool-chain/tool-chain.css"

const ICON_SIZE = 14
const ICON_GAP = 5
// Must match the font-size of `.diagram .t-name` in tool-chain/tool-chain.css.
const NAME_FONT_SIZE = 13

// Orthogonal polyline with small rounded corners (radius r, clipped to half
// of each adjoining segment).
function ortho(pts: number[][], r = 8): string {
  let d = `M${pts[0][0]},${pts[0][1]}`
  for (let i = 1; i < pts.length - 1; i++) {
    const [px, py] = pts[i - 1]
    const [cx, cy] = pts[i]
    const [nx, ny] = pts[i + 1]
    const lin = Math.hypot(cx - px, cy - py)
    const lout = Math.hypot(nx - cx, ny - cy)
    const rr = Math.min(r, lin / 2, lout / 2)
    const ax = cx - ((cx - px) / lin) * rr
    const ay = cy - ((cy - py) / lin) * rr
    const bx = cx + ((nx - cx) / lout) * rr
    const by = cy + ((ny - cy) / lout) * rr
    d += ` L${ax},${ay} Q${cx},${cy} ${bx},${by}`
  }
  const last = pts[pts.length - 1]
  return `${d} L${last[0]},${last[1]}`
}

/**
 * A node of the overview diagram: the block's own shapes, its name and a
 * lucide icon placed in front of the name. Icon + name are centred together
 * on the original x. The first render uses an estimated name width (IBM Plex
 * Mono glyphs are exactly 0.6em wide), so the icon shows up immediately; once
 * fonts are loaded the name is measured and the position refined.
 */
function DiagramNode({
  kind,
  icon: Icon,
  textClass,
  x,
  y,
  name,
  children,
}: {
  kind: string
  icon: LucideIcon
  textClass: string
  x: number
  y: number
  name: string
  children?: ReactNode
}) {
  const nameRef = useRef<SVGTextElement>(null)
  const estimatedWidth = name.length * NAME_FONT_SIZE * 0.6
  const [start, setStart] = useState(
    x - (ICON_SIZE + ICON_GAP + estimatedWidth) / 2
  )

  useEffect(() => {
    let cancelled = false
    const place = () => {
      const el = nameRef.current
      if (cancelled || !el) return
      const width = el.getComputedTextLength()
      const measured = x - (ICON_SIZE + ICON_GAP + width) / 2
      // Synthetic bold can be slightly wider (Firefox); ignore tiny changes.
      setStart((cur) => (Math.abs(measured - cur) > 0.5 ? measured : cur))
    }
    if (document.fonts) void document.fonts.ready.then(place)
    else place()
    return () => {
      cancelled = true
    }
  }, [x, name])

  // Keep the original DOM order: shape, name, sub texts.
  const kids = Children.toArray(children)
  const hasShape = isValidElement(kids[0]) && kids[0].type === "rect"
  const shape = hasShape ? kids[0] : null
  const subs = hasShape ? kids.slice(1) : kids

  return (
    <g className={"node " + kind}>
      {shape}
      <text
        ref={nameRef}
        className={textClass + " t-name"}
        x={start + ICON_SIZE + ICON_GAP}
        y={y}
        textAnchor="start"
      >
        {name}
      </text>
      {subs}
      <Icon
        className="ico"
        x={start}
        y={y - ICON_SIZE + 2}
        width={ICON_SIZE}
        height={ICON_SIZE}
      />
    </g>
  )
}

function ChainList() {
  return (
    <div className="chains">
      {chains.map((c) => (
        <div className="chain" key={c.title}>
          <div className="when">
            <b>{c.title}</b>
            <small>{c.note}</small>
          </div>
          <div className="flow">
            {c.flow.map((item, i) => (
              <Chip key={i} item={item} />
            ))}
          </div>
        </div>
      ))}
    </div>
  )
}

function LoudnessTree() {
  return (
    <div className="ltrees">
      {loudnessTrees.map((t) => (
        <div className="ltree" key={t.option}>
          <div className="lt-root">
            <Chip item={{ type: "chip", kind: "step", text: t.option }} />
          </div>
          <div className="lt-rows">
            {t.rows.map((r) => (
              <div className="lt-row" key={r.cond}>
                <div className="lt-cond">{r.cond}</div>
                <div className="flow">
                  {r.flow.map((item, i) => (
                    <Chip key={i} item={item} />
                  ))}
                </div>
                {r.note && <div className="lt-note">{r.note}</div>}
              </div>
            ))}
          </div>
        </div>
      ))}
    </div>
  )
}

export default function ToolChain() {
  return (
    <div>
      <div className="tc">
        <div className="wrap">
          <header>
            <div className="eyebrow">
              deew {__DEEW_VERSION__} - how the tools are wired
            </div>
            <h1>deew tool chain</h1>
            <p className="lede">
              deew itself never touches audio. It probes the input, then chains
              ffmpeg, truehdd, harletty, dee_shim and the DEE command line tools
              through pipes and temp files, with the options shown below.
              Placeholders are in capitals: <code>IN</code>, <code>TI</code>{" "}
              (track index), <code>TEMP/NAME</code>, <code>OUT</code>,{" "}
              <code>B</code> (bitrate), <code>P</code> (DRC profile).{" "}
              <code>OUT</code> is named after the input (<code>{"{stem}"}</code>
              , the template default) unless you set <code>-on</code> or{" "}
              <code>-ot</code>.
            </p>
            <div className="legend" aria-label="Legend">
              <span>
                <i className="sw tool" />
                external tool
              </span>
              <span>
                <i className="sw file" />
                file / data
              </span>
              <span>
                <i className="sw step" />
                deew
              </span>
              <span>
                <i className="sw opt" />
                only in some cases
              </span>
            </div>
          </header>

          <section id="the-whole-chain">
            <div className="sec-head">
              <AnchorHeading
                as="h2"
                target="the-whole-chain"
                label="The whole chain"
              >
                <WorkflowIcon />
                The whole chain
              </AnchorHeading>
              <p>
                Three lanes: probing (always), the channel path (DD, DDP,
                TrueHD, AC4, AC4 IMS, AAC) and the Atmos path (ddp-atmos,
                thd-atmos, ac4-atmos, and ac4-ims from an Atmos source: TrueHD
                Atmos, DTS:X or Auro-3D). Both paths end in one DEE encoder,
                wrapped in dee_shim when the format needs it. A DTS:X or Auro-3D
                source is decoded by harletty instead of truehdd. An Atmos
                master (ADM BWF, DAMF) skips ffprobe, ffmpeg, truehdd and
                harletty: DEE reads it as it is.
              </p>
            </div>
            <div className="diagram">
              <svg
                className="dg"
                viewBox="0 0 1080 587"
                role="img"
                aria-label="Block diagram: input file to ffprobe; input to ffmpeg, whose raw PCM goes through a pipe (NAME.wav for TrueHD, AC4 IMS, pipe = false and, on Windows, pipe = 'auto' with 2 or more encodes at once) to the DEE encoder, and to an optional dee_measure_loudness and loudness.json; a raw .thd (Atmos) goes directly into truehdd and a raw .dts (DTS:X / Auro-3D) directly into harletty; input through an optional ffmpeg copy pipe to truehdd decode to NAME.atmos, then to the DEE encoder; harletty decodes DTS:X and Auro-3D to NAME.atmos as an alternative to truehdd (for Auro-3D, ffmpeg first decodes the track to a 24-bit wav); dee_shim optionally wraps the encoder; the encoder writes the output."
              >
                <defs>
                  <marker
                    id="ah"
                    viewBox="0 0 10 10"
                    refX="9"
                    refY="5"
                    markerWidth="7"
                    markerHeight="7"
                    orient="auto-start-reverse"
                  >
                    <path className="arrowhead" d="M0,0 L10,5 L0,10 z" />
                  </marker>
                </defs>
                <path
                  className="wire"
                  markerEnd="url(#ah)"
                  d={ortho([
                    [130, 237],
                    [154, 237],
                    [154, 45],
                    [178, 45],
                  ])}
                />
                <g transform="translate(0 52)">
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d="M130,205 L178,205"
                  />
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d={ortho([
                      [105, 240],
                      [105, 335],
                      [366, 335],
                    ])}
                  />
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d={ortho([
                      [75, 240],
                      [75, 415],
                      [178, 415],
                    ])}
                  />
                </g>
                <path
                  className="wire"
                  markerEnd="url(#ah)"
                  d="M320,45 L368,45"
                />
                <path
                  className="wire"
                  markerEnd="url(#ah)"
                  d="M500,45 L548,45"
                />
                <g transform="translate(0 52)">
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d="M320,205 L368,205"
                  />
                </g>
                <path
                  className="wire opt"
                  markerEnd="url(#ah)"
                  d={ortho([
                    [500, 244],
                    [519, 244],
                    [519, 140],
                    [538, 140],
                  ])}
                />
                <path
                  className="wire opt"
                  markerEnd="url(#ah)"
                  d="M635,160 L635,208"
                />
                <path
                  className="wire opt"
                  markerEnd="url(#ah)"
                  d="M700,230 L878,230"
                />
                <g transform="translate(0 52)">
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d="M500,212 L878,212"
                  />
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d={ortho([
                      [320, 408],
                      [343, 408],
                      [343, 355],
                      [366, 355],
                    ])}
                  />
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d={ortho([
                      [500, 355],
                      [534, 355],
                      [534, 408],
                      [568, 408],
                    ])}
                  />
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d={ortho([
                      [740, 415],
                      [830, 415],
                      [830, 250],
                      [878, 250],
                    ])}
                  />
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d={ortho([
                      [320, 423],
                      [343, 423],
                      [343, 475],
                      [368, 475],
                    ])}
                  />
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d={ortho([
                      [45, 240],
                      [45, 500],
                      [368, 500],
                    ])}
                  />
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d={ortho([
                      [500, 475],
                      [534, 475],
                      [534, 423],
                      [568, 423],
                    ])}
                  />
                  <path
                    className="wire"
                    markerEnd="url(#ah)"
                    d="M1010,270 L1010,378"
                  />
                </g>
                <text className="lbl" x="344" y="36" textAnchor="middle">
                  JSON
                </text>
                <g transform="translate(0 52)">
                  <text className="lbl" x="344" y="196" textAnchor="middle">
                    PCM
                  </text>
                  <text className="lbl" x="510" y="228" textAnchor="start">
                    -i /dev/stdin
                  </text>
                  <text className="lbl" x="510" y="244" textAnchor="start">
                    (Windows: named_pipe://\\.\pipe\deew-PID-JOB)
                  </text>
                  <text className="lbl" x="526" y="419" textAnchor="end">
                    writes
                  </text>
                  <text className="lbl" x="352" y="419" textAnchor="start">
                    pipe
                  </text>
                  <text className="lbl" x="820" y="335" textAnchor="end">
                    -i NAME.atmos
                  </text>
                  <text className="lbl" x="236" y="327" textAnchor="middle">
                    raw .thd (Atmos): read directly
                  </text>
                  <text className="lbl" x="215" y="492" textAnchor="middle">
                    raw .dts (DTS:X / Auro-3D): read directly
                  </text>
                  <text className="lbl" x="128" y="407" textAnchor="middle">
                    container
                  </text>
                  <text className="lbl" x="1022" y="330" textAnchor="start">
                    -o
                  </text>
                </g>

                <g transform="translate(0 52)">
                  <DiagramNode
                    kind="file"
                    icon={FileInputIcon}
                    textClass="t-file"
                    x={75}
                    y={198}
                    name="IN"
                  >
                    <rect
                      className="b-file"
                      x="20"
                      y="170"
                      width="110"
                      height="70"
                    />
                    <text
                      className="t-file t-sub"
                      x="75"
                      y="216"
                      textAnchor="middle"
                    >
                      wav, flac, ac3,
                    </text>
                    <text
                      className="t-file t-sub"
                      x="75"
                      y="230"
                      textAnchor="middle"
                    >
                      thd, mkv, m2ts…
                    </text>
                  </DiagramNode>
                </g>

                <DiagramNode
                  kind="tool"
                  icon={ScanSearchIcon}
                  textClass="t-tool"
                  x={250}
                  y={42}
                  name="ffprobe"
                >
                  <rect
                    className="b-tool"
                    x="180"
                    y="20"
                    width="140"
                    height="50"
                  />
                  <text
                    className="t-tool t-sub"
                    x="250"
                    y="59"
                    textAnchor="middle"
                  >
                    every input
                  </text>
                </DiagramNode>
                <DiagramNode
                  kind="file"
                  icon={FileJsonIcon}
                  textClass="t-file"
                  x={435}
                  y={42}
                  name="stream info"
                >
                  <rect
                    className="b-file"
                    x="370"
                    y="20"
                    width="130"
                    height="50"
                  />
                  <text
                    className="t-file t-sub"
                    x="435"
                    y="59"
                    textAnchor="middle"
                  >
                    codec, channels, rate
                  </text>
                </DiagramNode>
                <DiagramNode
                  kind="step"
                  icon={TerminalIcon}
                  textClass="t-step"
                  x={635}
                  y={42}
                  name="deew"
                >
                  <rect
                    className="b-step"
                    x="550"
                    y="20"
                    width="170"
                    height="50"
                  />
                  <text
                    className="t-step t-sub"
                    x="635"
                    y="59"
                    textAnchor="middle"
                  >
                    checks, builds every command
                  </text>
                </DiagramNode>

                <g transform="translate(0 52)">
                  <DiagramNode
                    kind="tool"
                    icon={AudioWaveformIcon}
                    textClass="t-tool"
                    x={250}
                    y={198}
                    name="ffmpeg"
                  >
                    <rect
                      className="b-tool"
                      x="180"
                      y="170"
                      width="140"
                      height="70"
                    />
                    <text
                      className="t-tool t-sub"
                      x="250"
                      y="216"
                      textAnchor="middle"
                    >
                      pan / downmix /
                    </text>
                    <text
                      className="t-tool t-sub"
                      x="250"
                      y="230"
                      textAnchor="middle"
                    >
                      resample → PCM
                    </text>
                  </DiagramNode>
                  <DiagramNode
                    kind="file"
                    icon={FileAudioIcon}
                    textClass="t-file"
                    x={435}
                    y={202}
                    name="PCM pipe"
                  >
                    <rect
                      className="b-file"
                      x="370"
                      y="180"
                      width="130"
                      height="50"
                    />
                    <text
                      className="t-file t-sub"
                      x="435"
                      y="219"
                      textAnchor="middle"
                    >
                      or NAME.wav
                    </text>
                  </DiagramNode>
                </g>
                <a href="#loudness">
                  <DiagramNode
                    kind="tool"
                    icon={GaugeIcon}
                    textClass="t-tool"
                    x={635}
                    y={139}
                    name="dee_measure_loudness"
                  >
                    <rect
                      className="b-tool dash"
                      x="540"
                      y="120"
                      width="190"
                      height="40"
                    />
                    <text
                      className="t-tool t-sub"
                      x="635"
                      y="154"
                      textAnchor="middle"
                    >
                      -mo / AC4 -dn - see Loudness
                    </text>
                  </DiagramNode>
                </a>
                <DiagramNode
                  kind="file"
                  icon={FileJsonIcon}
                  textClass="t-file"
                  x={635}
                  y={229}
                  name="loudness.json"
                >
                  <rect
                    className="b-file dash"
                    x="570"
                    y="210"
                    width="130"
                    height="40"
                  />
                  <text
                    className="t-file t-sub"
                    x="635"
                    y="244"
                    textAnchor="middle"
                  >
                    → --input-manifest
                  </text>
                </DiagramNode>

                <g transform="translate(0 52)">
                  <DiagramNode
                    kind="tool"
                    icon={CopyIcon}
                    textClass="t-tool"
                    x={250}
                    y={408}
                    name="ffmpeg"
                  >
                    <rect
                      className="b-tool"
                      x="180"
                      y="380"
                      width="140"
                      height="70"
                    />
                    <text
                      className="t-tool t-sub"
                      x="250"
                      y="426"
                      textAnchor="middle"
                    >
                      copy track TI (mkv,
                    </text>
                    <text
                      className="t-tool t-sub"
                      x="250"
                      y="440"
                      textAnchor="middle"
                    >
                      mka, m2ts) or → wav
                    </text>
                  </DiagramNode>
                  <DiagramNode
                    kind="tool"
                    icon={PackageOpenIcon}
                    textClass="t-tool"
                    x={435}
                    y={348}
                    name="truehdd"
                  >
                    <rect
                      className="b-tool"
                      x="370"
                      y="320"
                      width="130"
                      height="70"
                    />
                    <text
                      className="t-tool t-sub"
                      x="435"
                      y="366"
                      textAnchor="middle"
                    >
                      decode
                    </text>
                    <text
                      className="t-tool t-sub"
                      x="435"
                      y="380"
                      textAnchor="middle"
                    >
                      presentation 3
                    </text>
                  </DiagramNode>
                  <DiagramNode
                    kind="tool"
                    icon={PackageOpenIcon}
                    textClass="t-tool"
                    x={435}
                    y={468}
                    name="harletty"
                  >
                    <rect
                      className="b-tool"
                      x="370"
                      y="440"
                      width="130"
                      height="70"
                    />
                    <text
                      className="t-tool t-sub"
                      x="435"
                      y="486"
                      textAnchor="middle"
                    >
                      decode
                    </text>
                    <text
                      className="t-tool t-sub"
                      x="435"
                      y="500"
                      textAnchor="middle"
                    >
                      DTS:X / Auro-3D
                    </text>
                  </DiagramNode>
                  <DiagramNode
                    kind="file"
                    icon={BoxIcon}
                    textClass="t-file"
                    x={655}
                    y={412}
                    name="NAME.atmos"
                  >
                    <rect
                      className="b-file"
                      x="570"
                      y="390"
                      width="170"
                      height="50"
                    />
                    <text
                      className="t-file t-sub"
                      x="655"
                      y="429"
                      textAnchor="middle"
                    >
                      + .metadata + .audio (DAMF)
                    </text>
                  </DiagramNode>

                  <g transform="translate(-40 0)">
                    <rect
                      className="b-frame"
                      x="900"
                      y="88"
                      width="200"
                      height="252"
                    />
                    <DiagramNode
                      kind="tool"
                      icon={CpuIcon}
                      textClass="t-tool"
                      x={1000}
                      y={178}
                      name="DEE encoder"
                    >
                      <rect
                        className="b-tool"
                        x="920"
                        y="150"
                        width="160"
                        height="120"
                      />
                      <text
                        className="t-tool t-sub"
                        x="1000"
                        y="198"
                        textAnchor="middle"
                      >
                        dee_ddp_encoder
                      </text>
                      <text
                        className="t-tool t-sub"
                        x="1000"
                        y="213"
                        textAnchor="middle"
                      >
                        dee_ddpjoc_encoder
                      </text>
                      <text
                        className="t-tool t-sub"
                        x="1000"
                        y="228"
                        textAnchor="middle"
                      >
                        dee_dthd_encoder
                      </text>
                      <text
                        className="t-tool t-sub"
                        x="1000"
                        y="243"
                        textAnchor="middle"
                      >
                        dee_ac4(ajoc|ims)_encoder
                      </text>
                      <text
                        className="t-tool t-sub"
                        x="1000"
                        y="258"
                        textAnchor="middle"
                      >
                        dee_aac_encoder
                      </text>
                    </DiagramNode>
                    <DiagramNode
                      kind="shim"
                      icon={PuzzleIcon}
                      textClass="t-shim"
                      x={975}
                      y={300}
                      name="dee_shim"
                    >
                      <text
                        className="t-shim t-sub"
                        x="975"
                        y="318"
                        textAnchor="middle"
                      >
                        wraps it when needed
                      </text>
                    </DiagramNode>

                    <DiagramNode
                      kind="file"
                      icon={FileCheckIcon}
                      textClass="t-file"
                      x={1000}
                      y={402}
                      name="OUT"
                    >
                      <rect
                        className="b-file"
                        x="900"
                        y="380"
                        width="200"
                        height="50"
                      />
                      <text
                        className="t-file t-sub"
                        x="1000"
                        y="419"
                        textAnchor="middle"
                      >
                        .ac3 .ec3 .eb3 .thd .ac4 .aac
                      </text>
                    </DiagramNode>
                  </g>
                </g>
              </svg>
            </div>
          </section>
          <section id="which-blocks-each-format-uses">
            <div className="sec-head">
              <AnchorHeading
                as="h2"
                target="which-blocks-each-format-uses"
                label="Which blocks each format uses"
              >
                <Rows3Icon />
                Which blocks each format uses
              </AnchorHeading>
              <p>
                Left to right, as data flows. Dashed blocks only appear in the
                case noted.
              </p>
            </div>
            <ChainList />
          </section>
          <section id="loudness">
            <div className="sec-head">
              <AnchorHeading
                as="h2"
                target="loudness"
                label="Loudness: -mo and -dn"
              >
                <GaugeIcon />
                Loudness: -mo and -dn
              </AnchorHeading>
              <p>
                What deew runs for <code>-mo</code> (measure only) and{" "}
                <code>-dn</code> (custom dialnorm), by channel count and format.
                <code>-mo</code> measures the source and ignores <code>-f</code>
                , <code>-dm</code>, <code>-r</code> and <code>-dn</code>. It
                takes any Atmos master (ADM BWF, DAMF) as it is.
              </p>
            </div>
            <LoudnessTree />
            <p className="lt-foot">
              <code>-dn</code> is an error for AAC, AC4 Atmos and AC4 IMS.{" "}
              <code>-dn 0</code> keeps the default: DEE measures while it
              encodes.
            </p>
          </section>
          <section id="ddp-profiles">
            <div className="sec-head">
              <AnchorHeading as="h2" target="ddp-profiles" label="DDP profiles">
                <SlidersHorizontalIcon />
                DDP profiles
              </AnchorHeading>
              <p>
                <code>--ddp-mode</code> picks the profile of 7.1 DDP (5.1 and
                below are not affected), <code>--ddp-atmos-mode</code> the
                profile of ddp-atmos. Without the option deew uses the config's{" "}
                <code>[defaults]</code>.
              </p>
            </div>
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Option</th>
                    <th>Mode</th>
                    <th>Encoder</th>
                    <th>
                      <code>--layout</code>
                    </th>
                    <th>
                      <code>-e</code> mode
                    </th>
                    <th>Coded as</th>
                    <th>Bitrates</th>
                    <th>Ext</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <td rowSpan={4}>
                      <code>--ddp-mode</code>
                    </td>
                    <td>
                      <code>standard</code> (default)
                    </td>
                    <td>dee_shim ddp_encoder</td>
                    <td>
                      <code>7.1/eac3</code>
                    </td>
                    <td>
                      <code>ddp</code>
                    </td>
                    <td>E-AC-3 independent + dependent</td>
                    <td>384–1792</td>
                    <td>.ec3</td>
                  </tr>
                  <tr>
                    <td>
                      <code>bluray</code>
                    </td>
                    <td>dee_ddp_encoder</td>
                    <td>—</td>
                    <td>
                      <code>bluray</code>
                    </td>
                    <td>AC-3 core + E-AC-3 dependent</td>
                    <td>768–1664</td>
                    <td>.eb3</td>
                  </tr>
                  <tr>
                    <td>
                      <code>standard</code>, 7.0
                    </td>
                    <td>dee_shim ddp_encoder</td>
                    <td>
                      <code>7.0/eac3</code>
                    </td>
                    <td>
                      <code>ddp</code>
                    </td>
                    <td>E-AC-3 independent + dependent</td>
                    <td>384–1792</td>
                    <td>.ec3</td>
                  </tr>
                  <tr>
                    <td>
                      <code>bluray</code>, 7.0
                    </td>
                    <td>dee_shim ddp_encoder</td>
                    <td>
                      <code>7.0</code>
                    </td>
                    <td>
                      <code>bluray</code>
                    </td>
                    <td>AC-3 core + E-AC-3 dependent</td>
                    <td>768–1664</td>
                    <td>.eb3</td>
                  </tr>
                  <tr>
                    <td rowSpan={3}>
                      <code>--ddp-atmos-mode</code>
                    </td>
                    <td>
                      <code>streaming</code> (default)
                    </td>
                    <td>dee_shim ddpjoc_encoder</td>
                    <td>
                      <code>5.1</code>
                    </td>
                    <td>
                      <code>ddpjoc</code>
                    </td>
                    <td>5.1 E-AC-3 + JOC</td>
                    <td>384–1024</td>
                    <td>.ec3</td>
                  </tr>
                  <tr>
                    <td>
                      <code>standard</code>
                    </td>
                    <td>dee_shim ddpjoc_encoder</td>
                    <td>
                      <code>7.1/eac3</code>
                    </td>
                    <td>
                      <code>bluray</code>
                    </td>
                    <td>7.1 E-AC-3 independent + dependent, Atmos</td>
                    <td>768–2048</td>
                    <td>.ec3</td>
                  </tr>
                  <tr>
                    <td>
                      <code>bluray</code>
                    </td>
                    <td>dee_shim ddpjoc_encoder</td>
                    <td>
                      <code>7.1</code>
                    </td>
                    <td>
                      <code>bluray</code>
                    </td>
                    <td>7.1 AC-3 core + E-AC-3 dependent, Atmos</td>
                    <td>1152–1664</td>
                    <td>.eb3</td>
                  </tr>
                </tbody>
              </table>
            </div>
            <div className="table-wrap">
              <table>
                <thead>
                  <tr>
                    <th>Column / term</th>
                    <th>Meaning</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <td>Encoder</td>
                    <td>
                      The program deew runs. <code>dee_shim …_encoder</code>{" "}
                      loads the DEE encoder through dee_shim,{" "}
                      <code>dee_ddp_encoder</code> runs DEE directly (no
                      dee_shim needed).
                    </td>
                  </tr>
                  <tr>
                    <td>
                      <code>--layout</code>
                    </td>
                    <td>
                      dee_shim's option, before the <code>--</code>: the output
                      channel layout and how it is coded. <code>/eac3</code>{" "}
                      means an E-AC-3 independent substream instead of an AC-3
                      core; <code>7.0</code> drops the LFE. <code>—</code>: not
                      run through dee_shim, so there is no <code>--layout</code>
                      .
                    </td>
                  </tr>
                  <tr>
                    <td>
                      <code>-e</code> mode
                    </td>
                    <td>
                      DEE's own encoder mode, after the <code>--</code>: the
                      part before <code>:drc_profile=P</code>. <code>ddp</code>{" "}
                      is plain E-AC-3, <code>bluray</code> is DEE's Blu-ray
                      mode, <code>ddpjoc</code> is E-AC-3 with Atmos objects.
                    </td>
                  </tr>
                  <tr>
                    <td>AC-3 core + E-AC-3 dependent</td>
                    <td>
                      The Blu-ray structure: a 5.1 AC-3 (Dolby Digital) stream
                      that every Dolby decoder can play, plus an E-AC-3 stream
                      with the extra channels for DDP decoders.
                    </td>
                  </tr>
                  <tr>
                    <td>E-AC-3 independent + dependent</td>
                    <td>
                      No AC-3 core: the 5.1 base is E-AC-3 too, plus a dependent
                      E-AC-3 stream with the extra channels. Needs a DDP
                      decoder, but allows lower bitrates.
                    </td>
                  </tr>
                  <tr>
                    <td>JOC</td>
                    <td>
                      Joint Object Coding: Atmos objects carried inside a 5.1
                      E-AC-3 stream, the format of streaming services.
                    </td>
                  </tr>
                  <tr>
                    <td>.ec3 / .eb3</td>
                    <td>
                      <code>.ec3</code> is an E-AC-3 stream; <code>.eb3</code>{" "}
                      marks the Blu-ray structure with an AC-3 core.
                    </td>
                  </tr>
                  <tr>
                    <td>7.0</td>
                    <td>
                      A 7.1 input with <code>-dl</code>, or a 7.0 input. It goes
                      through dee_shim in both modes.
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
            <p className="lede" style={{ fontSize: "13px" }}>
              The default bitrate of each profile is set in the config (
              <code>ddp_7_1_standard</code>, <code>ddp_7_1_bluray</code>,{" "}
              <code>ddp_atmos_streaming</code>, <code>ddp_atmos_standard</code>,{" "}
              <code>ddp_atmos_bluray</code>), <code>deew -lb</code> lists every
              allowed bitrate.
            </p>
          </section>
          <section id="every-block-and-its-options">
            <div className="sec-head">
              <AnchorHeading
                as="h2"
                target="every-block-and-its-options"
                label="Every block and its options"
              >
                <BlocksIcon />
                Every block and its options
              </AnchorHeading>
              <p>
                The exact argument lists deew builds, in order. <code>-la</code>{" "}
                prints the same commands with your real paths.
              </p>
            </div>
            <div className="modules">
              <article className="module">
                <div className="module-head">
                  <AnchorHeading as="h3" id="ffprobe" label="ffprobe">
                    <ScanSearchIcon />
                    ffprobe
                  </AnchorHeading>
                  <span className="tag">
                    external - every input but Atmos masters
                  </span>
                  <p>
                    Runs once per input before anything else. Its JSON decides
                    the layout, the bitrate table, the Atmos checks and the
                    progress total. An Atmos master (ADM BWF: a wave file with{" "}
                    <code>chna</code> and <code>axml</code> chunks; DAMF:{" "}
                    <code>.atmos</code> with its <code>.atmos.audio</code> and{" "}
                    <code>.atmos.metadata</code>) is recognised by deew from its
                    headers and is not probed, <code>-ti</code> doesn't apply to
                    it.
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>In</h4>
                    <ul>
                      <li>
                        the input file (<code>-i</code> takes files, folders and
                        wildcard patterns, deew expands them)
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Out → deew</h4>
                    <ul>
                      <li>
                        audio stream <code>TI</code> (<code>N</code> or{" "}
                        <code>a:N</code>: the Nth audio track, <code>s:N</code>:
                        the stream with index N of the container, which has to
                        be audio): codec, profile (Atmos?), channels, channel
                        layout, sample rate, bit depth
                      </li>
                      <li>duration (progress total, decode length check)</li>
                    </ul>
                  </div>
                </div>
                <div className="module-body">
                  <pre className="argv">
                    <span className="p">{"ffprobe"}</span>
                    {" -v error -print_format json -show_format -show_streams "}
                    <span className="v">{"IN"}</span>
                  </pre>
                </div>
              </article>
              <article className="module">
                <div className="module-head">
                  <AnchorHeading
                    as="h3"
                    id="ffmpeg-convert"
                    label="ffmpeg - convert"
                  >
                    <AudioWaveformIcon />
                    ffmpeg - convert
                  </AnchorHeading>
                  <span className="tag">external - channel formats</span>
                  <p>
                    Turns track <code>TI</code> into the PCM DEE reads, in DEE's
                    channel order. With <code>pipe = 'auto'</code> (the default)
                    the raw samples go straight into DEE (AC4 <code>-dn</code>{" "}
                    runs ffmpeg twice, once for the measurement and once for the
                    encode). On Windows 'auto' pipes only when fewer than 2
                    encodes run at once, otherwise it writes the wav; Linux and
                    macOS always pipe. <code>pipe = 'always'</code> forces the
                    pipe, <code>pipe = false</code> turns it off. TrueHD and AC4
                    IMS always write an RF64 wav (their encoders don't read the
                    pipe), which is skipped when it is already in TEMP from a
                    run with <code>-k</code>. The <code>Piping</code> row of the
                    summary shows what was decided.
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>In</h4>
                    <ul>
                      <li>
                        <code>IN</code>, any format ffmpeg reads
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Out</h4>
                    <ul>
                      <li>
                        raw PCM on <b>stdout → DEE</b> (the pipe); on Windows it
                        is written to DEE's named pipe{" "}
                        <code>\\.\pipe\deew-PID-JOB</code> (only with fewer than
                        2 encodes at once)
                      </li>
                      <li>
                        or <code>TEMP/NAME[.variant].wav</code>, RF64
                      </li>
                      <li>
                        stderr <code>time=</code> → progress bar
                      </li>
                    </ul>
                  </div>
                </div>
                <div className="module-body">
                  <pre className="argv">
                    <span className="p">{"ffmpeg"}</span>
                    {" -y -drc_scale 0 -i "}
                    <span className="v">{"IN"}</span>
                    {"\n       "}
                    <span className="c">{"-map 0:a:TI"}</span>
                    {"                                   "}
                    <span className="m">
                      {"# when no filter is needed (-ti s:N: -map 0:N, [0:N])"}
                    </span>
                    {"\n       -c pcm_s"}
                    <span className="v">{"16|24|32"}</span>
                    {"le                           "}
                    <span className="m">
                      {"# input bit depth, 32 when resampling"}
                    </span>
                    {"\n       "}
                    <span className="c">{"-filter_complex '[a:TI]PAN'"}</span>
                    {"                   "}
                    <span className="m">
                      {"# reorder / silent LFE / TrueHD downmix"}
                    </span>
                    {"\n       "}
                    <span className="c">
                      {"-filter_complex '[a:TI]PAN,aresample=resampler=soxr'"}
                    </span>
                    {"\n       "}
                    <span className="c">
                      {
                        "  -ar 48000|96000 -precision 28 -cutoff 1 -dither_scale 0"
                      }
                    </span>
                    {"   "}
                    <span className="m">{"# rate change"}</span>
                    {"\n       -rf64 always "}
                    <span className="v">{"TEMP/NAME.wav"}</span>
                    {"\n       "}
                    <span className="m">
                      {
                        "# piped: -c pcm_s24le … -f s24le - replaces the -c and -rf64 parts (pcm_f32le / f32le for a 32 bit plan); Windows: \\\\.\\pipe\\deew-PID-JOB instead of -"
                      }
                    </span>
                  </pre>
                  <div className="table-wrap">
                    <table>
                      <thead>
                        <tr>
                          <th>Case</th>
                          <th>Filter (PAN)</th>
                          <th>wav name</th>
                        </tr>
                      </thead>
                      <tbody>
                        <tr>
                          <td>mono, stereo, plain 5.1</td>
                          <td>
                            none, <code>-map 0:a:TI</code>
                          </td>
                          <td>
                            <code>NAME.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>7.1 (ffmpeg has back before side)</td>
                          <td className="wrapcode">
                            <code>
                              pan=7.1|c0=c0|c1=c1|c2=c2|c3=c3|c4=c6|c5=c7|c6=c4|c7=c5
                            </code>
                          </td>
                          <td>
                            <code>NAME.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>5.0 input, DD/DDP through the pipe</td>
                          <td className="wrapcode">
                            <code>
                              pan=5.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c3|c5=c4
                            </code>
                          </td>
                          <td>
                            <code>NAME.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>7.0 input</td>
                          <td className="wrapcode">
                            <code>
                              pan=7.1|c0=c0|c1=c1|c2=c2|c3=0*c0|c4=c5|c5=c6|c6=c3|c7=c4
                            </code>
                          </td>
                          <td>
                            <code>NAME.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>
                            5.0 input, DD/DDP written to a wav: 5.0 layout of
                            dee_shim, no LFE slot, 5 channels
                          </td>
                          <td className="wrapcode">
                            <code>pan=5.0|c0=c0|c1=c1|c2=c2|c3=c3|c4=c4</code>
                          </td>
                          <td>
                            <code>NAME.5ch.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>
                            7.0 DDP layouts of dee_shim (7.0 input, or 7.1 with{" "}
                            <code>-dl</code>), written to a wav: no LFE slot, 7
                            channels
                          </td>
                          <td className="wrapcode">
                            <code>
                              pan=7.0|c0=c0|c1=c1|c2=c2|c3=c5|c4=c6|c5=c3|c6=c4
                            </code>{" "}
                            (7.0 input),{" "}
                            <code>
                              pan=7.0|c0=c0|c1=c1|c2=c2|c3=c6|c4=c7|c5=c4|c6=c5
                            </code>{" "}
                            (7.1 input)
                          </td>
                          <td>
                            <code>NAME.7ch.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>
                            <code>-dl</code> on TrueHD / AC4 (LFE kept silent)
                          </td>
                          <td className="wrapcode">
                            LFE slot becomes <code>0*c0</code>
                          </td>
                          <td>
                            <code>NAME.dl.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>
                            TrueHD <code>-dm 6</code> from 7.1, AC4 IMS from 7.x
                            (always 5.1)
                          </td>
                          <td className="wrapcode">
                            <code>
                              aformat=sample_fmts=dbl,pan=5.1|…|c4=0.5*c4+0.5*c6|c5=0.5*c5+0.5*c7
                            </code>
                          </td>
                          <td>
                            <code>NAME.dm6.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>
                            TrueHD <code>-dm 2</code>
                          </td>
                          <td className="wrapcode">
                            <code>
                              aformat=sample_fmts=dbl,pan=stereo|c0=c0+0.7071*c2+…
                            </code>{" "}
                            → per-channel{" "}
                            <code>
                              alimiter=limit=0.98855:level=0:latency=1
                            </code>{" "}
                            → <code>join</code>
                          </td>
                          <td>
                            <code>NAME.dm2.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>not 48 kHz (DD, DDP, AC4, AC4 IMS, AAC)</td>
                          <td>soxr to 48000</td>
                          <td>
                            <code>NAME.wav</code>
                          </td>
                        </tr>
                        <tr>
                          <td>TrueHD, not 48 / 96 kHz</td>
                          <td>soxr to 48000 (below 72 kHz) or 96000</td>
                          <td>
                            <code>NAME.thd.wav</code>
                          </td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                </div>
              </article>
              <article className="module">
                <div className="module-head">
                  <AnchorHeading
                    as="h3"
                    id="ffmpeg-copy-to-pipe"
                    label="ffmpeg - copy to pipe"
                  >
                    <CopyIcon />
                    ffmpeg - copy to pipe
                  </AnchorHeading>
                  <span className="tag">external - Atmos from a container</span>
                  <p>
                    truehdd only reads raw TrueHD and harletty raw DTS, so for
                    mkv / mka / m2ts ffmpeg copies the track unchanged and
                    streams it into their stdin (also into harletty's
                    detection). Not used for a raw <code>.thd</code> or{" "}
                    <code>.dts</code>. For Auro-3D in 24-bit 5.1 / 7.1 FLAC, PCM
                    and TrueHD without Atmos, harletty reads PCM instead (
                    <code>--codec wav</code>): ffmpeg decodes the track to a
                    24-bit wav (no resampling, no filter, no dither, so the
                    samples stay bit-exact; TrueHD with{" "}
                    <code>-drc_scale 0</code>) and streams it into harletty.
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>In</h4>
                    <ul>
                      <li>
                        <code>IN</code> container, track <code>TI</code>
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Out</h4>
                    <ul>
                      <li>
                        raw TrueHD on <b>stdout → truehdd stdin</b>, raw DTS (or
                        a 24-bit wav) on <b>stdout → harletty stdin</b>
                      </li>
                      <li>
                        only the exit code counts (timestamp warnings are
                        ignored)
                      </li>
                    </ul>
                  </div>
                </div>
                <div className="module-body">
                  <pre className="argv">
                    <span className="p">{"ffmpeg"}</span>
                    {" -v error -nostdin -i "}
                    <span className="v">{"IN"}</span>
                    {" -map 0:a:"}
                    <span className="v">{"TI"}</span>
                    {" -c copy -f truehd "}
                    <span className="v">{"-"}</span>
                    {"   "}
                    <span className="m">{"# -ti s:N: -map 0:N"}</span>
                    {"\n"}
                    <span className="p">{"ffmpeg"}</span>
                    {" -v error -nostdin -i "}
                    <span className="v">{"IN"}</span>
                    {" -map 0:a:"}
                    <span className="v">{"TI"}</span>
                    {" -c copy -f dts "}
                    <span className="v">{"-"}</span>
                    {"   "}
                    <span className="m">
                      {"# DTS:X / Auro-3D, see harletty"}
                    </span>
                    {"\n"}
                    <span className="p">{"ffmpeg"}</span>
                    {" -v error -nostdin [-drc_scale 0] -i "}
                    <span className="v">{"IN"}</span>
                    {" -map 0:a:"}
                    <span className="v">{"TI"}</span>
                    {" -c:a pcm_s24le -f wav "}
                    <span className="v">{"-"}</span>
                    {"   "}
                    <span className="m">
                      {"# Auro-3D in FLAC / PCM / TrueHD, harletty --codec wav"}
                    </span>
                  </pre>
                </div>
              </article>
              <article className="module">
                <div className="module-head">
                  <AnchorHeading as="h3" id="truehdd" label="truehdd">
                    <PackageOpenIcon />
                    truehdd
                  </AnchorHeading>
                  <span className="tag">
                    external - TrueHD Atmos sources of the Atmos formats and
                    ac4-ims
                  </span>
                  <p>
                    Decodes the Atmos presentation into a DAMF master: the
                    object audio plus its metadata. Afterwards deew checks the{" "}
                    <code>--json</code> result: an Atmos presentation was found;
                    the stream doesn't change its format (truehdd writes a part
                    per change and lists them as segments: more than one
                    segment, an Atmos presentation that starts late, or another
                    presentation next to it fails the job, which lists the parts
                    with their times); it decoded frames and as much audio as
                    ffprobe's duration says (±1 s). Damage (access units
                    replaced with silence or skipped, invalid branch points)
                    becomes a warning.
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>In</h4>
                    <ul>
                      <li>
                        <code>IN</code> (raw <code>.thd</code>) or{" "}
                        <code>-</code> (stdin from ffmpeg)
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Out</h4>
                    <ul>
                      <li>
                        <code>TEMP/NAME.fg.atmos</code>,{" "}
                        <code>.atmos.metadata</code>, <code>.atmos.audio</code>
                      </li>
                      <li>
                        with <code>-wm</code> / <code>-bc</code> / fill gaps (on
                        by default) the name has a variant (
                        <code>NAME.fg.atmos</code>,{" "}
                        <code>NAME.wm-loro.bc.fg.atmos</code>; with{" "}
                        <code>-fg off</code> <code>NAME.atmos</code>,{" "}
                        <code>NAME.bc.atmos</code>), so a kept decode (
                        <code>-k</code>) is only reused with the same options
                      </li>
                      <li>
                        <code>NAME.caf</code> instead when there is no Atmos
                        (the job fails)
                      </li>
                      <li>
                        a format change makes truehdd write one part per change
                        (<code>NAME_&lt;access unit&gt;.*</code>), the job fails
                      </li>
                      <li>
                        the <code>--json</code> result on <b>stdout</b> →
                        presentations, segments, frames / samples, damage; the
                        silence it filled (<code>filledSamples</code>) is shown
                        as a warning
                      </li>
                      <li>
                        the JSON log on <b>stderr</b> (
                        <code>--log-format json</code>) → progress records (time
                        / length, about every second), the error that ends it,
                        and warnings, grouped by code: bed conform problems
                        (late metadata, a bed larger than decoded, a bed that
                        differs from the stream header, objects without
                        metadata) and trailing bytes are shown, the rest go to
                        the log only
                      </li>
                    </ul>
                  </div>
                </div>
                <div className="module-body">
                  <pre className="argv">
                    <span className="p">{"truehdd"}</span>
                    {
                      " --log-format json decode --presentation 3 --json --progress "
                    }
                    <span className="c">
                      {"[--warp-mode M] [--bed-conform] [--fill-gaps]"}
                    </span>
                    {" --output-path "}
                    <span className="v">{"TEMP/NAME"}</span>{" "}
                    <span className="v">{"IN|-"}</span>
                    {"\n       "}
                    <span className="m">
                      {
                        "# -wm (or truehdd_warp_mode in the config) adds --warp-mode, -bc (or truehdd_bed_conform = true) adds --bed-conform; --fill-gaps is passed by default and left out with -fg off (or truehdd_fill_gaps = false); TEMP/NAME is then NAME.wm-MODE and/or NAME.bc and/or NAME.fg, e.g. NAME.wm-loro.bc.fg.atmos"
                      }
                    </span>
                  </pre>
                </div>
              </article>
              <article className="module">
                <div className="module-head">
                  <AnchorHeading as="h3" id="harletty" label="harletty">
                    <PackageOpenIcon />
                    harletty
                  </AnchorHeading>
                  <span className="tag">
                    external - DTS:X and Auro-3D sources of the Atmos formats
                    and ac4-ims
                  </span>
                  <p>
                    Only for DTS sources of <code>ddp-atmos</code>,{" "}
                    <code>thd-atmos</code>, <code>ac4-atmos</code> and{" "}
                    <code>ac4-ims</code> (DTS:X, or Auro-3D in 24-bit DTS-HD MA,
                    or in 24-bit 5.1 / 7.1 FLAC, PCM and TrueHD without Atmos
                    through a wav pipe, <code>--codec wav</code>, with a
                    harletty that reads PCM; an older one is ignored for those).{" "}
                    <code>info</code> tells whether the track is DTS:X or
                    Auro-3D, which makes it an Atmos source; a DTS track without
                    either is refused by the Atmos formats, and is a 5.1 / 7.1
                    channel source for <code>ac4-ims</code> (which asks harletty
                    only when it is found, or when ffprobe says DTS:X).{" "}
                    <code>decode</code> then writes a DAMF master that goes into
                    DEE like the truehdd decode of a TrueHD Atmos source. The
                    bed is always conformed (the corner heights become static
                    objects). Every other format and <code>-mo</code> decode DTS
                    with ffmpeg.
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>In</h4>
                    <ul>
                      <li>
                        <code>IN</code> (raw <code>.dts</code>) or{" "}
                        <code>-</code> (stdin from ffmpeg)
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Out</h4>
                    <ul>
                      <li>
                        <code>TEMP/NAME.bc.atmos</code>,{" "}
                        <code>.atmos.metadata</code>, <code>.atmos.audio</code>{" "}
                        (<code>NAME.wm-loro.bc.atmos</code> with{" "}
                        <code>-wm</code>)
                      </li>
                      <li>
                        <code>info</code>: one JSON line on stdout
                      </li>
                      <li>JSON log lines → progress</li>
                    </ul>
                  </div>
                </div>
                <div className="module-body">
                  <pre className="argv">
                    <span className="p">{"harletty"}</span>
                    {" --loglevel off info --json "}
                    <span className="v">{"IN|-"}</span>
                    {"\n"}
                    <span className="p">{"harletty"}</span>
                    {
                      " --log-format json --loglevel info decode --codec dts --bed-conform "
                    }
                    <span className="c">{"[--warp-mode M]"}</span>
                    {" --output-path "}
                    <span className="v">{"TEMP/NAME"}</span>{" "}
                    <span className="v">{"IN|-"}</span>
                    {"\n       "}
                    <span className="m">
                      {
                        "# -wm (or truehdd_warp_mode in the config) adds --warp-mode; TEMP/NAME is then NAME.wm-MODE.bc, e.g. NAME.wm-loro.bc.atmos"
                      }
                    </span>
                  </pre>
                </div>
              </article>
              <article className="module">
                <div className="module-head">
                  <AnchorHeading
                    as="h3"
                    id="atmos-masters"
                    label="Atmos masters"
                  >
                    <BoxIcon />
                    Atmos masters
                  </AnchorHeading>
                  <span className="tag">no tool - read by DEE</span>
                  <p>
                    ADM BWF and DAMF masters go to DEE as they are: no ffprobe,
                    no ffmpeg, no truehdd, no harletty and nothing in TEMP (the
                    master is your file, deew never removes it). They are inputs
                    of <code>ddp-atmos</code>, <code>thd-atmos</code>,{" "}
                    <code>ac4-atmos</code> and <code>ac4-ims</code>;{" "}
                    <code>dd</code> and <code>ddp</code> get a 5.1 render of the
                    master from DEE (<code>-dm 2</code> / <code>1</code>: stereo
                    / mono); <code>-mo</code> measures them. <code>thd</code>,{" "}
                    <code>ac4</code> and <code>aac</code> reject them. The
                    summary names the source "ADM BWF Atmos master" or "DAMF
                    Atmos master".
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>In</h4>
                    <ul>
                      <li>
                        ADM BWF: a wave file with <code>chna</code> and{" "}
                        <code>axml</code> chunks, found by its headers
                      </li>
                      <li>
                        DAMF: <code>.atmos</code> with <code>.atmos.audio</code>{" "}
                        and <code>.atmos.metadata</code>; in a folder the two
                        parts are not inputs of their own, a missing part is an
                        error
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Out → DEE</h4>
                    <ul>
                      <li>
                        <code>--input-format atmos_mezz -i IN</code>
                      </li>
                      <li>
                        a DAMF's duration comes from <code>atmos_info</code> (a
                        DEE tool, if it is there); without it the duration is
                        unknown
                      </li>
                    </ul>
                  </div>
                </div>
              </article>
              <article className="module">
                <div className="module-head">
                  <AnchorHeading
                    as="h3"
                    id="dee-measure-loudness"
                    label="dee_measure_loudness"
                  >
                    <GaugeIcon />
                    dee_measure_loudness
                  </AnchorHeading>
                  <span className="tag">DEE - -mo / AC4 -dn</span>
                  <p>
                    A separate loudness pass, used by <code>-mo</code> and AC4{" "}
                    <code>-dn</code> (see <a href="#loudness">Loudness</a>).
                    Doesn't take 7.1 (deew runs it through{" "}
                    <code>dee_shim measure_loudness --layout 7.1</code>), and
                    has no <code>--temp-dir</code>.
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>In</h4>
                    <ul>
                      <li>
                        the PCM pipe (<code>PIPE</code>; for AC4{" "}
                        <code>-dn</code> ffmpeg feeds it before the encode too),
                        or <code>TEMP/NAME.wav</code> without the pipe
                      </li>
                      <li>
                        <code>TEMP/NAME.atmos</code> of a TrueHD Atmos source
                        with <code>-mo</code> (
                        <code>--input-format atmos_mezz</code>), or an Atmos
                        master itself
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Out</h4>
                    <ul>
                      <li>
                        <code>TEMP/NAME.loudness.json</code>
                      </li>
                      <li>its own 0–100% progress step, measured dB</li>
                    </ul>
                  </div>
                </div>
                <div className="module-body">
                  <pre className="argv">
                    <span className="p">{"dee_measure_loudness"}</span>
                    {" --progress 1 --overwrite 1 --input-format "}
                    <span className="v">{"PCMFMT"}</span>
                    {" -i "}
                    <span className="v">{"PIPE"}</span>
                    {"\n                     --output-manifest "}
                    <span className="v">{"TEMP/NAME.loudness.json"}</span>
                  </pre>
                </div>
              </article>
              <article className="module">
                <div className="module-head">
                  <AnchorHeading as="h3" id="dee-encoders" label="DEE encoders">
                    <CpuIcon />
                    DEE encoders
                  </AnchorHeading>
                  <span className="tag">DEE 6.7 - from the dee folder</span>
                  <p>
                    Every encode starts with{" "}
                    <code>--progress 1 --overwrite 1</code> and ends with the
                    delay and temp options. DEE's <code>[===&gt;] N %</code>{" "}
                    lines drive the bar; <code>[Source loudness]</code> shows
                    the measured dB. DD, DDP, AC4, AAC and <code>-mo</code> read
                    ffmpeg's PCM from the pipe (<code>pipe = 'auto'</code>, see
                    ffmpeg - convert): <code>PIPE</code> is{" "}
                    <code>/dev/stdin</code> (Windows:{" "}
                    <code>named_pipe://\\.\pipe\deew-PID-JOB</code>, which DEE
                    creates before ffmpeg is started) and <code>PCMFMT</code> is{" "}
                    <code>
                      pcm_s24le:sample_rate=R:channels=N:streaming=1:sample_count=C
                    </code>{" "}
                    (<code>pcm_f32le</code> for a 32 bit plan). Without the pipe
                    (<code>pipe = false</code>, or <code>'auto'</code> on
                    Windows with 2 or more encodes at once) they read{" "}
                    <code>--input-format wav -i TEMP/NAME.wav</code> instead, as
                    TrueHD and AC4 IMS always do. An Atmos master is read as{" "}
                    <code>--input-format atmos_mezz -i IN</code> by every format
                    that takes it. With <code>-dn</code> (not AC4) the loudness
                    option is <code>--loudness-management skip:dialnorm=N</code>{" "}
                    instead of <code>measure_only</code>.
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>In</h4>
                    <ul>
                      <li>
                        the PCM pipe, <code>NAME.wav</code> or{" "}
                        <code>NAME.atmos</code>
                      </li>
                      <li>
                        <code>loudness.json</code> with AC4 <code>-dn</code>
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Out</h4>
                    <ul>
                      <li>
                        <code>OUT</code> in the output folder, named by{" "}
                        <code>-ot</code> (config: <code>output.template</code>,
                        default <code>{"{stem}"}</code>: the input name without
                        extension and DELAY tag) or, for one input file, by{" "}
                        <code>-on</code>; deew adds the extension
                      </li>
                      <li>
                        AC4: <code>TEMP/NAME.ac4.json</code> manifest
                      </li>
                      <li>
                        TrueHD: <code>.mll</code> / <code>.thd.log.html</code>{" "}
                        (removed, log kept with <code>-kl</code>)
                      </li>
                    </ul>
                  </div>
                </div>
                <div className="module-body">
                  <h4>DD / DDP (≤ 5.1, and 7.1 with --ddp-mode bluray)</h4>
                  <p className="lede" style={{ fontSize: "13px" }}>
                    From an Atmos master the same command reads{" "}
                    <code>--input-format atmos_mezz -i IN</code>, with{" "}
                    <code>-c 5.1</code> (<code>stereo</code> / <code>mono</code>{" "}
                    with <code>-dm 2</code> / <code>1</code>) as DEE's render.
                  </p>
                  <pre className="argv">
                    <span className="p">{"dee_ddp_encoder"}</span>
                    {" --progress 1 --overwrite 1 --input-format "}
                    <span className="v">{"PCMFMT"}</span>
                    {" -i "}
                    <span className="v">{"PIPE"}</span>
                    {" -o "}
                    <span className="v">{"OUT"}</span>
                    {"\n                -e "}
                    <span className="v">{"dd|ddp|bluray"}</span>
                    {":drc_profile="}
                    <span className="v">{"P"}</span>
                    <span className="c">{"[:lfe_on=0]"}</span>
                    <span className="c">
                      {"[:surround_90deg_phase_shift=0]"}
                    </span>
                    <span className="c">{"[:lfe_filter=0]"}</span>
                    <span className="c">{"[:surround_3dB_attenuation=1]"}</span>
                    {" --data-rate "}
                    <span className="v">{"B"}</span>
                    {"\n                "}
                    <span className="c">{"-c mono|stereo|5.1"}</span>
                    {"                      "}
                    <span className="m">
                      {"# DEE downmixes (-dm, or 7.1 → 5.1 for DD)"}
                    </span>
                    {"\n                --loudness-management measure_only "}
                    <span className="c">
                      {"[--input-manifest TEMP/NAME.loudness.json]"}
                    </span>
                    {"\n                "}
                    <span className="c">
                      {"[--start S | --add-silence S:0]"}
                    </span>
                    {" --temp-dir "}
                    <span className="v">{"TEMP/dee-PID-INDEX"}</span>
                    {"\n                "}
                    <span className="m">
                      {
                        "# -sps off (or surround_phase_shift = false in the config) adds :surround_90deg_phase_shift=0 to -e (DDP Atmos: dee_shim --phase90 off)"
                      }
                    </span>
                    {"\n                "}
                    <span className="m">
                      {
                        "# -lpf off (low_pass_filter = false) adds :lfe_filter=0, only with an LFE channel in the output"
                      }
                    </span>
                    {"\n                "}
                    <span className="m">
                      {
                        "# -s3a on (surround_3db_attenuation = true) adds :surround_3dB_attenuation=1, only with surround channels (5.1 and up)"
                      }
                    </span>
                  </pre>
                  <h4>AC4</h4>
                  <pre className="argv">
                    <span className="p">{"dee_ac4_encoder"}</span>
                    {" --progress 1 --overwrite 1 --input-format "}
                    <span className="v">{"PCMFMT"}</span>
                    {" -i "}
                    <span className="v">{"PIPE"}</span>
                    {" -o "}
                    <span className="v">{"OUT"}</span>
                    {"\n                --output-manifest "}
                    <span className="v">{"TEMP/NAME.ac4.json"}</span>
                    {" --data-rate "}
                    <span className="v">{"B"}</span>
                    {" -e drc_profile="}
                    <span className="v">{"P"}</span>
                    {"\n                "}
                    <span className="c">{"-c stereo|5.1"}</span>
                    {" --loudness-management measure_only "}
                    <span className="c">{"[--input-manifest …]"}</span>
                    {"\n                "}
                    <span className="c">
                      {"[--start S | --add-silence S:0]"}
                    </span>
                    {" --temp-dir "}
                    <span className="v">{"TEMP/dee-PID-INDEX"}</span>
                  </pre>
                  <h4>AC4 IMS</h4>
                  <pre className="argv">
                    <span className="p">{"dee_ac4ims_encoder"}</span>
                    {" --progress 1 --overwrite 1 --input-format "}
                    <span className="v">{"wav|atmos_mezz"}</span>
                    {" -i "}
                    <span className="v">
                      {"TEMP/NAME.wav|TEMP/NAME[.bc][.fg].atmos|IN"}
                    </span>
                    {"\n                -o "}
                    <span className="v">{"OUT"}</span>
                    {" --data-rate "}
                    <span className="v">{"B"}</span>
                    {" -e "}
                    <span className="v">{"drc_profile=P"}</span>
                    {"\n                --loudness-management measure_only"}
                    {"\n                "}
                    <span className="c">
                      {"[--start S | --add-silence S:0]"}
                    </span>
                    {"          "}
                    <span className="m">
                      {"# no --temp-dir, no manifest, no -c"}
                    </span>
                    {"\n                "}
                    <span className="m">
                      {
                        "# --ac4-ims-mode music (or ac4_ims_mode = 'music' in [defaults]): -e mode=music:drc_profile=music_light and --loudness-management measure_only:dialogue_intelligence=0"
                      }
                    </span>
                    {"\n                "}
                    <span className="m">
                      {
                        "# input: the 5.1 wav of ffmpeg, the .atmos of truehdd (TrueHD Atmos) or the Atmos master itself (atmos_mezz)"
                      }
                    </span>
                  </pre>
                  <h4>AAC</h4>
                  <pre className="argv">
                    <span className="p">{"dee_aac_encoder"}</span>
                    {" --progress 1 --overwrite 1 --input-format "}
                    <span className="v">{"PCMFMT"}</span>
                    {" -i "}
                    <span className="v">{"PIPE"}</span>
                    {" -o "}
                    <span className="v">{"OUT"}</span>
                    {"\n                -e aaclc --data-rate "}
                    <span className="v">{"B"}</span>
                    {" --loudness-management skip     "}
                    <span className="m">{"# DEE downmixes to 2.0 itself"}</span>
                    {"\n                "}
                    <span className="c">
                      {"[--start S | --add-silence S:0]"}
                    </span>
                    {" --temp-dir "}
                    <span className="v">{"TEMP/dee-PID-INDEX"}</span>
                  </pre>
                  <h4>TrueHD (DRC other than none)</h4>
                  <pre className="argv">
                    <span className="p">{"dee_dthd_encoder"}</span>
                    {" --progress 1 --overwrite 1 --presentation "}
                    <span className="v">{"2ch|6ch|8ch"}</span>
                    {":drc_profile="}
                    <span className="v">{"P"}</span>
                    <span className="c">{"[:surround_3dB_attenuation=1]"}</span>
                    {"\n                 --input-format wav -i "}
                    <span className="v">{"TEMP/NAME.wav"}</span>
                    {" -o "}
                    <span className="v">{"OUT"}</span>
                    {"\n                 "}
                    <span className="c">
                      {"[--start S | --add-silence S:0]"}
                    </span>
                    {" --temp-dir "}
                    <span className="v">{"TEMP/dee-PID-INDEX"}</span>
                  </pre>
                  <h4>AC4 Atmos</h4>
                  <pre className="argv">
                    <span className="p">{"dee_ac4ajoc_encoder"}</span>
                    {" --progress 1 --overwrite 1 -i "}
                    <span className="v">{"TEMP/NAME.atmos"}</span>
                    {" -o "}
                    <span className="v">{"OUT"}</span>
                    {"\n                    --output-manifest "}
                    <span className="v">{"TEMP/NAME.ac4.json"}</span>
                    {" --level 3 --data-rate "}
                    <span className="v">{"B"}</span>
                    {" -e drc_profile="}
                    <span className="v">{"P"}</span>
                    {"\n                    "}
                    <span className="c">
                      {"[--start S | --add-silence S:0]"}
                    </span>
                    {"          "}
                    <span className="m">{"# no --temp-dir"}</span>
                  </pre>
                  <h4>-mo, TrueHD Atmos</h4>
                  <pre className="argv">
                    <span className="p">{"dee_measure_loudness"}</span>
                    {
                      " --progress 1 --overwrite 1 --input-format atmos_mezz -i "
                    }
                    <span className="v">{"TEMP/NAME.atmos"}</span>
                    {"\n"}
                    <span className="m">
                      {
                        "# exits on its own; deew shows the multichannel block, not the binaural one"
                      }
                    </span>
                  </pre>
                  <h4>-mo, 7.1</h4>
                  <pre className="argv">
                    <span className="p">{"dee_shim"}</span>
                    {" measure_loudness --binary "}
                    <span className="v">{"dee/dee_measure_loudness"}</span>
                    {" --layout 7.1 "}
                    <span className="s">{"--"}</span>
                    {"\n         --progress 1 --overwrite 1 --input-format "}
                    <span className="v">{"PCMFMT"}</span>
                    {" -i "}
                    <span className="v">{"PIPE"}</span>
                    {"\n         --output-manifest "}
                    <span className="v">{"TEMP/NAME.loudness.json"}</span>
                    {"   "}
                    <span className="m">
                      {
                        "# exits on its own; 7.0 is padded to 7.1 with a silent LFE (not measured)"
                      }
                    </span>
                  </pre>
                  <div className="table-wrap">
                    <table>
                      <thead>
                        <tr>
                          <th>
                            Delay trim added to <code>-d</code>
                          </th>
                          <th>Samples</th>
                          <th>at 48 kHz</th>
                        </tr>
                      </thead>
                      <tbody>
                        <tr>
                          <td>DD, DDP, DDP Atmos</td>
                          <td>256</td>
                          <td>
                            <code>--start 0.005333</code>
                          </td>
                        </tr>
                        <tr>
                          <td>AC4, AC4 Atmos, AC4 IMS</td>
                          <td>2048</td>
                          <td>
                            <code>--start 0.042667</code>
                          </td>
                        </tr>
                        <tr>
                          <td>AAC up to 71 kbps</td>
                          <td>1710</td>
                          <td>
                            <code>--start 0.035625</code>
                          </td>
                        </tr>
                        <tr>
                          <td>AAC 72–87 kbps</td>
                          <td>1702</td>
                          <td>
                            <code>--start 0.035458</code>
                          </td>
                        </tr>
                        <tr>
                          <td>AAC from 88 kbps</td>
                          <td>1600</td>
                          <td>
                            <code>--start 0.033333</code>
                          </td>
                        </tr>
                        <tr>
                          <td>TrueHD, TrueHD Atmos</td>
                          <td>0</td>
                          <td>
                            only your <code>-d</code>
                          </td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                  <p className="lede" style={{ fontSize: "13px" }}>
                    A downmix done by DEE (DD/DDP <code>-dm</code>, DD from 7.1,
                    AAC from 5.1/7.1) adds 32 samples (0.000667 s) to the trim.
                    TrueHD and AC4 IMS are downmixed by ffmpeg, which adds
                    nothing.
                  </p>
                </div>
              </article>
              <article className="module">
                <div className="module-head">
                  <AnchorHeading as="h3" id="dee-shim" label="dee_shim">
                    <PuzzleIcon />
                    dee_shim
                  </AnchorHeading>
                  <span className="tag">
                    external - in front of a DEE encoder
                  </span>
                  <p>
                    Loads the untouched DEE encoder (<code>--binary</code>) into
                    its own process and patches it in memory. Shim options go
                    before <code>--</code>, DEE's own options after it. deew
                    removes <code>DSHIM_LOG</code>, <code>DSHIM_LOG_LEVEL</code>
                    , <code>DSHIM_LOG_FORMAT</code>, <code>RUST_LOG</code> and{" "}
                    <code>DEE_SHIM_*</code> from its environment.
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>Needed for</h4>
                    <ul>
                      <li>ddp-atmos, thd-atmos</li>
                      <li>TrueHD with DRC none, 96 kHz TrueHD (all DRC)</li>
                      <li>7.1 DDP standard profile, 7.0 DDP</li>
                      <li>5.0 DD and DDP (a 5.0 source, not downmixed)</li>
                      <li>
                        <code>-mo</code> of 7.1 and 7.0 (
                        <code>measure_loudness</code>)
                      </li>
                      <li>
                        dee_shim 0.5.0 or newer (deew checks it, and truehdd
                        0.8.0 or newer, <code>-gt</code> downloads the latest)
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Errors</h4>
                    <ul>
                      <li>
                        exit 2: usage error, 3: lever not applicable (nothing
                        written)
                      </li>
                      <li>
                        deew shows its first <code>error:</code> line
                      </li>
                    </ul>
                  </div>
                </div>
                <div className="module-body">
                  <h4>DDP Atmos</h4>
                  <pre className="argv">
                    <span className="p">{"dee_shim"}</span>
                    {" ddpjoc_encoder --binary "}
                    <span className="v">{"dee/dee_ddpjoc_encoder"}</span>
                    {" --layout "}
                    <span className="v">{"5.1|7.1/eac3|7.1"}</span>
                    {" --oamd-as-is on --bitrate "}
                    <span className="v">{"B"}</span>{" "}
                    <span className="c">{"[--phase90 off]"}</span>{" "}
                    <span className="s">{"--"}</span>
                    {"\n         --progress 1 --overwrite 1 -e "}
                    <span className="v">{"ddpjoc|bluray"}</span>
                    {":drc_profile="}
                    <span className="v">{"P"}</span>
                    {"\n         --input-format atmos_mezz -i "}
                    <span className="v">{"TEMP/NAME.atmos"}</span>
                    {" -o "}
                    <span className="v">{"OUT"}</span>{" "}
                    <span className="c">
                      {"[--start S | --add-silence S:0]"}
                    </span>
                    {"\n         "}
                    <span className="m">
                      {
                        "# -sps off adds --phase90 off (dee_shim turns the filter off in the coded backbone)"
                      }
                    </span>
                  </pre>
                  <h4>TrueHD Atmos</h4>
                  <pre className="argv">
                    <span className="p">{"dee_shim"}</span>
                    {" dthd_encoder --binary "}
                    <span className="v">{"dee/dee_dthd_encoder"}</span>
                    {" --oamd-as-is on --as-is on --drc "}
                    <span className="v">{"P"}</span>{" "}
                    <span className="s">{"--"}</span>
                    {
                      "\n         --progress 1 --overwrite 1 --presentation atmos:number_of_elements=16:legacy_authoring=0\n         --input-format atmos_mezz -i "
                    }
                    <span className="v">{"TEMP/NAME.atmos"}</span>
                    {" -o "}
                    <span className="v">{"OUT"}</span>
                    {"\n         "}
                    <span className="c">
                      {"[--start S | --add-silence S:0]"}
                    </span>
                    {" --temp-dir "}
                    <span className="v">{"TEMP/dee-PID-INDEX"}</span>
                  </pre>
                  <h4>TrueHD, DRC none / 96 kHz</h4>
                  <pre className="argv">
                    <span className="p">{"dee_shim"}</span>
                    {" dthd_encoder --binary "}
                    <span className="v">{"dee/dee_dthd_encoder"}</span>{" "}
                    <span className="c">{"[--drc none]"}</span>{" "}
                    <span className="c">{"[--apodise off]"}</span>{" "}
                    <span className="s">{"--"}</span>
                    {"\n         "}
                    <span className="m">
                      {
                        "# 96 kHz: --apodise off (DEE's apodising filter would change every sample); dee_shim is then used with any DRC"
                      }
                    </span>
                    {"\n         --progress 1 --overwrite 1 --presentation "}
                    <span className="v">{"2ch|6ch|8ch"}</span>
                    {":drc_profile=film_light|P   "}
                    <span className="m">
                      {
                        "# film_light is a placeholder with --drc none, the shim's --drc wins"
                      }
                    </span>
                    {"\n         --input-format wav -i "}
                    <span className="v">{"TEMP/NAME.wav"}</span>
                    {" -o "}
                    <span className="v">{"OUT"}</span>{" "}
                    <span className="c">
                      {"[--start S | --add-silence S:0]"}
                    </span>
                    {" --temp-dir "}
                    <span className="v">{"TEMP/dee-PID-INDEX"}</span>
                  </pre>
                  <h4>7.1 DDP standard / 7.0 DDP / 5.0 DD/DDP</h4>
                  <pre className="argv">
                    <span className="p">{"dee_shim"}</span>
                    {" ddp_encoder --binary "}
                    <span className="v">{"dee/dee_ddp_encoder"}</span>
                    {" --layout "}
                    <span className="v">
                      {"7.1/eac3|7.0/eac3|7.0|5.0"}
                    </span>{" "}
                    <span className="c">{"[--mode dd]"}</span>{" "}
                    <span className="c">{"[--unpadded]"}</span>
                    {" --bitrate "}
                    <span className="v">{"B"}</span>{" "}
                    <span className="s">{"--"}</span>
                    {"\n         --progress 1 --overwrite 1 -e "}
                    <span className="v">{"ddp|dd|bluray"}</span>
                    {":drc_profile="}
                    <span className="v">{"P"}</span>
                    {"\n         --input-format "}
                    <span className="v">{"PCMFMT"}</span>
                    {" -i "}
                    <span className="v">{"PIPE"}</span>
                    {" -o "}
                    <span className="v">{"OUT"}</span>
                    {" --loudness-management measure_only\n         "}
                    <span className="c">
                      {
                        "[--input-manifest TEMP/NAME.loudness.json] [--start S | --add-silence S:0]"
                      }
                    </span>
                    {" --temp-dir "}
                    <span className="v">{"TEMP/dee-PID-INDEX"}</span>
                    {"\n         "}
                    <span className="m">
                      {
                        "# -sps off adds :surround_90deg_phase_shift=0 to -e, -lpf off :lfe_filter=0, -s3a on :surround_3dB_attenuation=1"
                      }
                    </span>
                    {"\n         "}
                    <span className="m">
                      {
                        "# --unpadded: the wav or the raw PCM of the pipe holds just the layout's channels, no LFE slot (7 for 7.0, 5 for 5.0 DD/DDP); 7.1 (all 8 slots) only gets it for a wav. 5.0 DD/DDP: -e ddp|dd:drc_profile=P:lfe_on=0"
                      }
                    </span>
                  </pre>
                  <div className="table-wrap">
                    <table>
                      <thead>
                        <tr>
                          <th>Case</th>
                          <th>
                            <code>--layout</code>
                          </th>
                          <th>
                            <code>-e</code> mode
                          </th>
                          <th>Coded as</th>
                          <th>Ext</th>
                        </tr>
                      </thead>
                      <tbody>
                        <tr>
                          <td>7.1 standard</td>
                          <td>
                            <code>7.1/eac3</code>
                          </td>
                          <td>
                            <code>ddp</code>
                          </td>
                          <td>E-AC-3 independent + dependent</td>
                          <td>.ec3</td>
                        </tr>
                        <tr>
                          <td>
                            7.0 standard (<code>-dl</code> or 7.0 input)
                          </td>
                          <td>
                            <code>7.0/eac3</code>
                          </td>
                          <td>
                            <code>ddp</code>
                          </td>
                          <td>E-AC-3 independent + dependent</td>
                          <td>.ec3</td>
                        </tr>
                        <tr>
                          <td>
                            7.0 with <code>--ddp-mode bluray</code>
                          </td>
                          <td>
                            <code>7.0</code>
                          </td>
                          <td>
                            <code>bluray</code>
                          </td>
                          <td>AC-3 core + E-AC-3 dependent</td>
                          <td>.eb3</td>
                        </tr>
                        <tr>
                          <td>5.0 DDP (5.0 source, no downmix)</td>
                          <td>
                            <code>5.0</code>
                          </td>
                          <td>
                            <code>ddp:lfe_on=0</code>
                          </td>
                          <td>E-AC-3 independent</td>
                          <td>.ec3</td>
                        </tr>
                        <tr>
                          <td>
                            5.0 DD (<code>--mode dd</code>)
                          </td>
                          <td>
                            <code>5.0</code>
                          </td>
                          <td>
                            <code>dd:lfe_on=0</code>
                          </td>
                          <td>AC-3</td>
                          <td>.ac3</td>
                        </tr>
                        <tr>
                          <td>DDP Atmos streaming</td>
                          <td>
                            <code>5.1</code>
                          </td>
                          <td>
                            <code>ddpjoc</code>
                          </td>
                          <td>E-AC-3 + JOC</td>
                          <td>.ec3</td>
                        </tr>
                        <tr>
                          <td>DDP Atmos standard</td>
                          <td>
                            <code>7.1/eac3</code>
                          </td>
                          <td>
                            <code>bluray</code>
                          </td>
                          <td>E-AC-3 independent + dependent, Atmos</td>
                          <td>.ec3</td>
                        </tr>
                        <tr>
                          <td>DDP Atmos bluray</td>
                          <td>
                            <code>7.1</code>
                          </td>
                          <td>
                            <code>bluray</code>
                          </td>
                          <td>AC-3 core + E-AC-3 dependent, Atmos</td>
                          <td>.eb3</td>
                        </tr>
                      </tbody>
                    </table>
                  </div>
                </div>
              </article>
              <article className="module">
                <div className="module-head">
                  <AnchorHeading
                    as="h3"
                    id="deew-between-the-blocks"
                    label="deew between the blocks"
                  >
                    <TerminalIcon />
                    deew between the blocks
                  </AnchorHeading>
                  <span className="tag step">deew</span>
                  <p>
                    What deew does with the files and output streams that pass
                    through it.
                  </p>
                </div>
                <div className="ports">
                  <div className="port">
                    <h4>Reads</h4>
                    <ul>
                      <li>ffprobe JSON</li>
                      <li>
                        the headers of ADM BWF / DAMF Atmos masters (no ffprobe)
                      </li>
                      <li>
                        ffmpeg stderr (<code>time=</code>), truehdd's JSON log
                        (stderr) and result, harletty JSON lines, DEE stdout (
                        <code>N %</code>, <code>measured_loudness</code>)
                      </li>
                      <li>each tool's exit code and last stderr line</li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Writes</h4>
                    <ul>
                      <li>
                        the dialnorm into <code>loudness.json</code> (AC4{" "}
                        <code>-dn</code>)
                      </li>
                      <li>
                        progress events to <code>DEEW_EVENTS_FILE</code> (GUI,
                        web)
                      </li>
                      <li>
                        <code>NAME.deew-log.html</code> with <code>-kl</code>
                      </li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Removes</h4>
                    <ul>
                      <li>
                        <code>TEMP/dee-PID-INDEX</code> after every job
                      </li>
                      <li>
                        wav / atmos / json temp files unless <code>-k</code>
                      </li>
                      <li>partial output on Ctrl-C</li>
                    </ul>
                  </div>
                  <div className="port">
                    <h4>Keeps awake</h4>
                    <ul>
                      <li>
                        no sleep while it encodes or measures: Windows{" "}
                        <code>SetThreadExecutionState</code>, Linux a{" "}
                        <code>systemd-inhibit</code> that ends with deew, macOS{" "}
                        <code>caffeinate</code>
                      </li>
                    </ul>
                  </div>
                </div>
              </article>
            </div>
          </section>
          <footer>
            Built from the deew source on 2026-12-12 ({__DEEW_VERSION__}):
            src/commands.rs, src/probe.rs, src/pipeline.rs, src/encode.rs,
            src/plan.rs, src/master.rs, src/pipe.rs, src/awake.rs,
            src/config.rs. Tool lookup: next to deew (DEE in the{" "}
            <code>dee</code> folder), then PATH.
          </footer>
        </div>
      </div>
    </div>
  )
}
