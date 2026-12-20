import { describe, expect, it } from 'vitest'
import { centredWithin, fitWithin, sidesFor } from './previews'

const BOX = { width: 184, height: 104 }

describe('fitWithin', () => {
  it('fills the width with a wide window', () => {
    expect(fitWithin({ width: 1920, height: 540 }, BOX)).toEqual({ width: 184, height: 51.75 })
  })

  it('fills the height with a tall window', () => {
    expect(fitWithin({ width: 520, height: 1040 }, BOX)).toEqual({ width: 52, height: 104 })
  })

  it('grows a small window to the box', () => {
    expect(fitWithin({ width: 92, height: 52 }, BOX)).toEqual(BOX)
  })

  it('takes the whole box for a window with no size', () => {
    expect(fitWithin({ width: 0, height: 0 }, BOX)).toEqual(BOX)
  })
})

describe('centredWithin', () => {
  it('centres on the icon when there is room', () => {
    expect(centredWithin(300, 200, 0, 1000)).toBe(200)
  })

  it('moves away from the left edge', () => {
    expect(centredWithin(50, 200, 0, 1000)).toBe(0)
  })

  it('moves away from the right edge', () => {
    expect(centredWithin(950, 200, 0, 1000)).toBe(800)
  })

  it('starts at the left edge when it is wider than the room', () => {
    expect(centredWithin(500, 1200, 0, 1000)).toBe(0)
  })
})

describe('sidesFor', () => {
  it('needs nothing for a panel inside the dock', () => {
    expect(sidesFor(40, 200, 400, 12)).toBe(0)
  })

  it('reaches past the left side', () => {
    expect(sidesFor(-100, 200, 400, 12)).toBe(112)
  })

  it('reaches past the right side', () => {
    expect(sidesFor(300, 200, 400, 12)).toBe(112)
  })

  it('reaches as far as the side that needs more', () => {
    expect(sidesFor(-50, 600, 400, 0)).toBe(150)
  })
})
