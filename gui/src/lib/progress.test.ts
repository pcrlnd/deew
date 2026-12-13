import { describe, expect, it } from "vitest"

import {
  EMPTY_PROGRESS,
  isFinished,
  overallPercent,
  parseProgressEvent,
  reduceProgress,
  type JobProgress,
  type ProgressEvent,
} from "./progress"

const job = (over: Partial<JobProgress> = {}): JobProgress => ({
  file: "a.ac3",
  stage: "waiting",
  percent: 0,
  db: null,
  done: false,
  ...over,
})

describe("parseProgressEvent", () => {
  it("parses every event type", () => {
    expect(parseProgressEvent('{"type":"hello","version":"3.7.0"}')).toEqual({
      type: "hello",
      version: "3.7.0",
    })
    expect(parseProgressEvent('{"type":"jobs","files":["a","b"]}')).toEqual({
      type: "jobs",
      files: ["a", "b"],
    })
    expect(
      parseProgressEvent(
        '{"type":"progress","job":1,"stage":"measure","percent":12.5,"db":-3.2}'
      )
    ).toEqual({
      type: "progress",
      job: 1,
      stage: "measure",
      percent: 12.5,
      db: -3.2,
    })
    expect(
      parseProgressEvent(
        '{"type":"progress","job":2,"stage":"decode","percent":40,"db":null}'
      )
    ).toEqual({
      type: "progress",
      job: 2,
      stage: "decode",
      percent: 40,
      db: null,
    })
    expect(
      parseProgressEvent(
        '{"type":"progress","job":0,"stage":"ffmpeg","percent":null,"db":null}'
      )
    ).toEqual({
      type: "progress",
      job: 0,
      stage: "ffmpeg",
      percent: null,
      db: null,
    })
    expect(
      parseProgressEvent(
        '{"type":"progress","job":1,"stage":"measure","percent":null,"db":-20,"gating":"dialogue","speech":37,"program":-18.9,"lra":13.1,"true_peak":null}'
      )
    ).toEqual({
      type: "progress",
      job: 1,
      stage: "measure",
      percent: null,
      db: -20,
      gating: "dialogue",
      speech: 37,
      program: -18.9,
      lra: 13.1,
    })
    expect(parseProgressEvent('{"type":"done","job":2}')).toEqual({
      type: "done",
      job: 2,
    })
    expect(parseProgressEvent('{"type":"warning","text":"w"}')).toEqual({
      type: "warning",
      text: "w",
    })
    expect(parseProgressEvent('{"type":"error","text":"e"}')).toEqual({
      type: "error",
      text: "e",
    })
    expect(parseProgressEvent('{"type":"prompt","text":"Sure?"}')).toEqual({
      type: "prompt",
      text: "Sure?",
    })
    expect(parseProgressEvent('{"type":"answered","extra":1}')).toEqual({
      type: "answered",
    })
  })

  it("rejects invalid and unknown lines", () => {
    for (const line of [
      "",
      "nope",
      "42",
      "null",
      '{"type":"nope"}',
      '{"type":"hello"}',
      '{"type":"jobs","files":[1]}',
      '{"type":"progress","job":-1,"stage":"encode","percent":1,"db":null}',
      '{"type":"progress","job":0,"stage":"bogus","percent":1,"db":null}',
      '{"type":"progress","job":0,"stage":"encode","percent":"1","db":null}',
      '{"type":"done"}',
      '{"type":"warning"}',
      '{"type":"prompt","text":1}',
    ])
      expect(parseProgressEvent(line)).toBeNull()
  })
})

describe("reduceProgress", () => {
  const apply = (events: ProgressEvent[], from = EMPTY_PROGRESS) =>
    events.reduce(reduceProgress, from)

  it("follows a run", () => {
    const state = apply([
      { type: "hello", version: "1" },
      { type: "jobs", files: ["a", "b"] },
    ])
    expect(state.cliReports).toBe(true)
    expect(state.jobs).toEqual([job({ file: "a" }), job({ file: "b" })])
    const next = apply(
      [
        {
          type: "progress",
          job: 0,
          stage: "encode",
          percent: 40,
          db: -2,
        },
        { type: "done", job: 1 },
      ],
      state
    )
    expect(next.jobs[0]).toEqual(
      job({ file: "a", stage: "encode", percent: 40, db: -2 })
    )
    expect(next.jobs[1]).toEqual(job({ file: "b", percent: 100, done: true }))
  })
})

describe("done events", () => {
  const apply = (events: ProgressEvent[], from = EMPTY_PROGRESS) =>
    events.reduce(reduceProgress, from)

  it("stores the outcome; failed and stopped keep their percent", () => {
    const base = apply([
      { type: "jobs", files: ["a", "b", "c"] },
      { type: "progress", job: 1, stage: "encode", percent: 40, db: -25 },
    ])
    const state = apply(
      [
        { type: "done", job: 0, result: "finished", took: 5 },
        { type: "done", job: 1, result: "failed", took: 9, error: "oops" },
        { type: "done", job: 2 },
      ],
      base
    )
    expect(state.jobs[0]).toMatchObject({ done: true, percent: 100, took: 5 })
    expect(state.jobs[1]).toMatchObject({
      done: true,
      percent: 40,
      result: "failed",
      error: "oops",
    })
    expect(state.jobs[2]).toMatchObject({ done: true, percent: 100 })
    expect(state.jobs.map(isFinished)).toEqual([true, false, true])
    expect(overallPercent(state.jobs)).toBeCloseTo((100 + 40 + 100) / 3)
  })
})
