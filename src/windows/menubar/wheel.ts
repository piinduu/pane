/** What a mouse reports for one notch of its wheel, in CSS pixels at 100 % scale. */
const NOTCH = 100
/** Windows scrolls 3 lines per notch unless the user changes it. */
const LINES_PER_NOTCH = 3
/** Percent per notch. */
const STEP = 2
/** After this long without turning, the next turn starts from the reported volume. */
const SETTLE = 500

/** The parts of a `WheelEvent` that say how far it turned. */
export interface WheelTurn {
  deltaY: number
  deltaMode: number
}

/**
 * Turns wheel events into notches, positive away from the user. A mouse sends about a notch per
 * event (more when Chromium joins a fast spin into one), a touchpad many small deltas that only
 * count once they add up to a notch.
 */
export class WheelNotches {
  private rest = 0

  /** `scale` is the page's `devicePixelRatio`: Chromium may report a notch in device pixels. */
  take({ deltaY, deltaMode }: WheelTurn, scale = 1): number {
    if (deltaMode === WheelEvent.DOM_DELTA_PAGE) {
      return -Math.sign(deltaY)
    }
    const pixels =
      deltaMode === WheelEvent.DOM_DELTA_LINE ? (deltaY * NOTCH) / LINES_PER_NOTCH : deltaY / scale
    if (Math.abs(pixels) >= NOTCH / 2) {
      this.rest = 0
      return -Math.sign(pixels) * Math.max(1, Math.round(Math.abs(pixels) / NOTCH))
    }
    this.rest -= pixels
    const notches = Math.trunc(this.rest / NOTCH)
    this.rest -= notches * NOTCH
    return notches
  }

  reset(): void {
    this.rest = 0
  }
}

/**
 * The volume a wheel asks for, 2 % per notch. A fast spin runs ahead of the reports, so it
 * counts from where it asked to go and not from the last report, or it would lose steps.
 */
export class VolumeWheel {
  private readonly notches = new WheelNotches()
  private target: number | null = null
  // Every level between these was on the way of this spin, in either direction.
  private low = 0
  private high = 0
  private lastTurn = -Infinity

  /** The level to ask for, or `null` when this turn changes nothing. */
  turn(turn: WheelTurn, reported: number, now: number, scale = 1): number | null {
    if (now - this.lastTurn > SETTLE) {
      this.target = null
      this.notches.reset()
    }
    this.lastTurn = now
    const notches = this.notches.take(turn, scale)
    if (notches === 0) {
      return null
    }
    const current = this.target ?? reported
    const next = Math.min(Math.max(current + notches * STEP, 0), 100)
    if (next === current) {
      return null
    }
    if (this.target === null) {
      this.low = this.high = reported
    }
    this.low = Math.min(this.low, next)
    this.high = Math.max(this.high, next)
    this.target = next
    return next
  }

  /** A report off the way of the spin came from elsewhere, such as the volume keys, so it wins. */
  report(level: number): void {
    if (this.target !== null && (level < this.low || level > this.high)) {
      this.target = null
    }
  }
}
