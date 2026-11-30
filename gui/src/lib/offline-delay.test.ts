import { afterEach, beforeEach, describe, expect, it, vi } from "vitest"

import { OfflineDelay } from "./offline-delay"

describe("OfflineDelay", () => {
  let changes: boolean[]
  let delay: OfflineDelay
  beforeEach(() => {
    vi.useFakeTimers()
    changes = []
    delay = new OfflineDelay((o) => changes.push(o), 2000)
  })
  afterEach(() => {
    delay.dispose()
    vi.useRealTimers()
  })

  it("ignores a short drop", () => {
    delay.update(false)
    vi.advanceTimersByTime(1500)
    delay.update(true)
    vi.advanceTimersByTime(5000)
    expect(changes).toEqual([])
    expect(delay.isOffline).toBe(false)
  })

  it("goes offline after a long drop and online on reconnect", () => {
    delay.update(false)
    vi.advanceTimersByTime(1999)
    expect(changes).toEqual([])
    vi.advanceTimersByTime(1)
    expect(changes).toEqual([true])
    delay.update(false) // still down: nothing new
    delay.update(true)
    expect(changes).toEqual([true, false])
  })

  it("does not restart the timer on repeated disconnects", () => {
    delay.update(false)
    vi.advanceTimersByTime(1000)
    delay.update(false)
    vi.advanceTimersByTime(1000)
    expect(changes).toEqual([true])
  })

  it("delays every drop, not just the first (same instance)", () => {
    delay.update(false)
    vi.advanceTimersByTime(2000)
    delay.update(true)
    expect(changes).toEqual([true, false])
    expect(delay.isOffline).toBe(false)
    delay.update(false)
    vi.advanceTimersByTime(1999)
    expect(delay.isOffline).toBe(false)
    vi.advanceTimersByTime(1)
    expect(changes).toEqual([true, false, true])
  })
})
