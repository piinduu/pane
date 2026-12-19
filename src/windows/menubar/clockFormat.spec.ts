import { describe, expect, it } from 'vitest'
import { clockFormatters } from './clockFormat'

const afternoon = new Date(2026, 11, 16, 14, 32)

describe('clockFormatters', () => {
  it('writes the date without commas', () => {
    const { date } = clockFormatters({ locale: 'es-ES', hour12: false })

    expect(date(afternoon)).toBe('mié 16 dic')
  })

  it('follows the regional format in English too', () => {
    const { date } = clockFormatters({ locale: 'en-US', hour12: true })

    expect(date(afternoon)).toBe('Wed Dec 16')
  })

  it('writes the whole date and time for screen readers', () => {
    const { full } = clockFormatters({ locale: 'en-US', hour12: false })

    expect(full(afternoon)).toBe('Wednesday, December 16, 2026 at 14:32')
  })

  it('uses 24 hours when Windows does', () => {
    const { time } = clockFormatters({ locale: 'en-US', hour12: false })

    expect(time(afternoon)).toBe('14:32')
  })

  it('uses 12 hours when Windows does', () => {
    const { time } = clockFormatters({ locale: 'es-ES', hour12: true })

    expect(time(afternoon)).toMatch(/^2:32\sp\.\sm\.$/)
  })

  it('falls back to the page language for a tag the browser rejects', () => {
    const { date, time } = clockFormatters({ locale: 'not a locale', hour12: false })

    expect(date(afternoon)).not.toBe('')
    expect(time(afternoon)).toContain('32')
  })

  it('works before the format is known', () => {
    const { time } = clockFormatters(null)

    expect(time(afternoon)).toContain('32')
  })
})
