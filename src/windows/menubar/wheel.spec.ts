import { describe, expect, it } from 'vitest'
import { VolumeWheel, WheelNotches } from './wheel'

const pixels = (deltaY: number) => ({ deltaY, deltaMode: WheelEvent.DOM_DELTA_PIXEL })

describe('WheelNotches', () => {
  it('counts a mouse notch per event, up away from the user', () => {
    const notches = new WheelNotches()

    expect(notches.take(pixels(-100))).toBe(1)
    expect(notches.take(pixels(100))).toBe(-1)
  })

  it('counts one notch at any scale, whether Chromium scales the delta or not', () => {
    const notches = new WheelNotches()

    for (const scale of [1.25, 1.5, 1.75, 2]) {
      expect(notches.take(pixels(-100 * scale), scale)).toBe(1)
      expect(notches.take(pixels(-100), scale)).toBe(1)
    }
  })

  it('counts a fast spin joined into one event', () => {
    expect(new WheelNotches().take(pixels(-300))).toBe(3)
    expect(new WheelNotches().take(pixels(-450), 1.5)).toBe(3)
  })

  it('counts lines and pages as Windows scrolls them', () => {
    const notches = new WheelNotches()

    expect(notches.take({ deltaY: -3, deltaMode: WheelEvent.DOM_DELTA_LINE })).toBe(1)
    expect(notches.take({ deltaY: 1, deltaMode: WheelEvent.DOM_DELTA_PAGE })).toBe(-1)
  })

  it('adds up the small deltas of a touchpad', () => {
    const notches = new WheelNotches()

    expect(notches.take(pixels(-30))).toBe(0)
    expect(notches.take(pixels(-30))).toBe(0)
    expect(notches.take(pixels(-30))).toBe(0)
    expect(notches.take(pixels(-30))).toBe(1)
    expect(notches.take(pixels(20))).toBe(0)
  })

  it('forgets what is left once reset', () => {
    const notches = new WheelNotches()
    notches.take(pixels(-40))
    notches.reset()

    expect(notches.take(pixels(-40))).toBe(0)
  })
})

describe('VolumeWheel', () => {
  const up = pixels(-100)
  const down = pixels(100)

  it('steps by 2 % per notch', () => {
    expect(new VolumeWheel().turn(up, 40, 0)).toBe(42)
    expect(new VolumeWheel().turn(down, 40, 0)).toBe(38)
  })

  it('counts a fast spin from where it asked to go, ahead of the reports', () => {
    const wheel = new VolumeWheel()

    expect([0, 10, 20].map((now) => wheel.turn(up, 40, now))).toEqual([42, 44, 46])
  })

  it('starts from the reported volume once the wheel has rested', () => {
    const wheel = new VolumeWheel()
    wheel.turn(up, 40, 0)

    expect(wheel.turn(up, 70, 600)).toBe(72)
  })

  it('stops at 0 and 100', () => {
    const wheel = new VolumeWheel()

    expect(wheel.turn(up, 99, 0)).toBe(100)
    expect(wheel.turn(up, 99, 10)).toBeNull()
    expect(new VolumeWheel().turn(down, 0, 0)).toBeNull()
  })

  it('keeps going through the reports of its own spin, in either direction', () => {
    const wheel = new VolumeWheel()
    wheel.turn(down, 50, 0)
    wheel.turn(down, 50, 10)
    wheel.report(48)
    wheel.turn(up, 48, 20)
    wheel.report(46)

    expect(wheel.turn(up, 46, 30)).toBe(50)
  })

  it('follows a change from elsewhere made in the middle of a spin', () => {
    const wheel = new VolumeWheel()
    wheel.turn(up, 40, 0)
    wheel.turn(up, 40, 10)
    wheel.report(30)

    expect(wheel.turn(up, 30, 20)).toBe(32)
  })
})
