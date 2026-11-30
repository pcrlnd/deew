/** Delay before a dropped connection is shown as offline (no flicker). */
export const OFFLINE_DELAY_MS = 2000

/**
 * Turns connected / disconnected reports into an "offline" flag: it goes true
 * only after `delayMs` of continuous disconnection and false at once on
 * reconnect.
 */
export class OfflineDelay {
  private timer: ReturnType<typeof setTimeout> | undefined
  private offline = false

  private readonly onChange: (offline: boolean) => void
  private readonly delayMs: number

  constructor(
    onChange: (offline: boolean) => void,
    delayMs: number = OFFLINE_DELAY_MS
  ) {
    this.onChange = onChange
    this.delayMs = delayMs
  }

  get isOffline(): boolean {
    return this.offline
  }

  update(connected: boolean): void {
    if (connected) {
      clearTimeout(this.timer)
      this.timer = undefined
      this.set(false)
    } else if (!this.offline && this.timer === undefined) {
      this.timer = setTimeout(() => {
        this.timer = undefined
        this.set(true)
      }, this.delayMs)
    }
  }

  dispose(): void {
    clearTimeout(this.timer)
    this.timer = undefined
  }

  private set(offline: boolean): void {
    if (this.offline === offline) return
    this.offline = offline
    this.onChange(offline)
  }
}
