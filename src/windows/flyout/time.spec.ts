import { describe, expect, it } from 'vitest'
import { formatTime } from './time'

describe('formatTime', () => {
  it('writes minutes and seconds', () => {
    expect(formatTime(0)).toBe('0:00')
    expect(formatTime(72_900)).toBe('1:12')
    expect(formatTime(200_000)).toBe('3:20')
  })

  it('adds hours to long tracks', () => {
    expect(formatTime(3_725_000)).toBe('1:02:05')
  })

  it('never goes below zero', () => {
    expect(formatTime(-500)).toBe('0:00')
  })
})
