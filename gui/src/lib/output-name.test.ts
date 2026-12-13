import { readFileSync } from "node:fs"
import { resolve } from "node:path"
import { describe, expect, it } from "vitest"

import { DEFAULT_OPTIONS } from "./deew-args"
import {
  literalTemplate,
  parseTemplate,
  previewNames,
  renderName,
  type NameContext,
  type NameInput,
  type NameValues,
  type Template,
} from "./output-name"

interface Vector {
  text: string
  literal?: boolean
  ext?: string
  values: NameValues
  expected?: string
  error?: string
}

// the vectors of the CLI's Rust test (src/output_name.rs)
const vectors: Vector[] = JSON.parse(
  readFileSync(
    resolve(import.meta.dirname, "../../../tests/fixtures/output_names.json"),
    "utf8"
  )
)

describe("shared output name vectors", () => {
  it("renders every vector", () => {
    for (const v of vectors) {
      let template: Template
      if (v.literal === true) {
        template = literalTemplate(v.text)
      } else {
        const parsed = parseTemplate(v.text)
        if ("error" in parsed) {
          expect(v.error).toBeDefined()
          expect(parsed.error).toContain(v.error)
          continue
        }
        template = parsed.template
      }
      const rendered = renderName(template, v.values, v.ext ?? "ec3")
      if (v.expected !== undefined) {
        expect(rendered).toEqual({ name: v.expected })
      } else {
        expect(rendered).toHaveProperty("error")
        expect("error" in rendered && rendered.error).toContain(v.error)
      }
    }
  })
})

describe("previewNames", () => {
  const file = (patch: Partial<NameInput> = {}): NameInput => ({
    path: "/in/Movie DELAY -5ms.mkv",
    channels: 6,
    language: "eng",
    title: null,
    master: false,
    ...patch,
  })
  const ctx = (
    options: Partial<NameContext["options"]> = {},
    patch: Partial<NameContext> = {}
  ): NameContext => ({
    options: { ...DEFAULT_OPTIONS, ...options },
    configTemplate: "{stem}",
    atmosMode: "streaming",
    ddp71Bluray: false,
    bitrate: 1024,
    track: "0",
    ...patch,
  })
  const names = (
    files: NameInput[],
    c: NameContext,
    single = files.length === 1
  ) =>
    previewNames(files, c, single).map((p) =>
      "name" in p.result ? p.result.name : `error: ${p.result.error}`
    )

  it("uses the name for a single file and the template otherwise", () => {
    const c = ctx({ outputName: "Name", outputTemplate: "{name}" })
    expect(names([file()], c)).toEqual(["Name.ec3"])
    expect(names([file(), file({ path: "/in/b.mkv" })], c)).toEqual([
      "Movie DELAY -5ms.ec3",
      "b.ec3",
    ])
  })

})
