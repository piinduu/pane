import { describe, expect, it } from 'vitest'
import type { Battery } from '@/bindings/Battery'
import { batteryLabel, isLow } from './useBattery'

function battery(percent: number, state: Partial<Battery> = {}): Battery {
  return { percent, charging: false, plugged: false, ...state }
}

describe('batteryLabel', () => {
  it('says the charge and whether it is filling up', () => {
    expect(batteryLabel(battery(57))).toBe('Battery 57%')
    expect(batteryLabel(battery(80, { charging: true, plugged: true }))).toBe(
      'Battery 80%, charging',
    )
    expect(batteryLabel(battery(100, { plugged: true }))).toBe('Battery 100%, plugged in')
  })
})

describe('isLow', () => {
  it('is low from 20% down', () => {
    expect(isLow(battery(21))).toBe(false)
    expect(isLow(battery(20))).toBe(true)
    expect(isLow(battery(3))).toBe(true)
  })

  it('is not low while plugged in', () => {
    expect(isLow(battery(10, { plugged: true }))).toBe(false)
    expect(isLow(battery(10, { charging: true, plugged: true }))).toBe(false)
  })
})
