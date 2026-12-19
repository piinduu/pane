import type { ClockFormat } from '@/bindings/ClockFormat'

export interface ClockFormatters {
  date: (date: Date) => string
  time: (date: Date) => string
  /** The whole date and time, for screen readers. */
  full: (date: Date) => string
}

/**
 * Formatters for the user's regional format, or for the page's language until it is known.
 * The date reads like the macOS menu bar: `mié 16 dic`, `Wed Dec 16`.
 */
export function clockFormatters(format: ClockFormat | null): ClockFormatters {
  const locale = supportedLocale(format?.locale)
  const date = new Intl.DateTimeFormat(locale, {
    weekday: 'short',
    day: 'numeric',
    month: 'short',
  })
  const time = new Intl.DateTimeFormat(locale, {
    hour: 'numeric',
    minute: '2-digit',
    hourCycle: format ? (format.hour12 ? 'h12' : 'h23') : undefined,
  })

  const full = new Intl.DateTimeFormat(locale, {
    dateStyle: 'full',
    timeStyle: 'short',
    hourCycle: format ? (format.hour12 ? 'h12' : 'h23') : undefined,
  })

  return {
    date: (value) =>
      date
        .formatToParts(value)
        .map((part) => (part.type === 'literal' ? part.value.replace(',', '') : part.value))
        .join(''),
    time: (value) => time.format(value),
    full: (value) => full.format(value),
  }
}

// A tag that Windows accepts but the browser does not would throw in every formatter.
function supportedLocale(locale: string | undefined): string | undefined {
  if (!locale) {
    return undefined
  }
  try {
    return Intl.DateTimeFormat.supportedLocalesOf(locale)[0]
  } catch {
    return undefined
  }
}
