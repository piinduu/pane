import { describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import type { PageSettings } from '@/bindings/PageSettings'
import { useGlass } from './useGlass'

const windows = ref(true)
const settings = ref<PageSettings | null>(null)
vi.mock('./useRustValue', () => ({ useRustValue: () => windows }))
vi.mock('./useSettings', () => ({ useSettings: () => settings }))

describe('useGlass', () => {
  it('is off until the settings arrive', () => {
    windows.value = true
    settings.value = null

    expect(useGlass().value).toBe(false)
  })

  it('is on when Windows and the user both allow it', () => {
    windows.value = true
    settings.value = { glass: true, widgets: [] }

    expect(useGlass().value).toBe(true)
  })

  it('is off when the user turned it off', () => {
    windows.value = true
    settings.value = { glass: false, widgets: [] }

    expect(useGlass().value).toBe(false)
  })

  it('is off when Windows turned it off', () => {
    windows.value = false
    settings.value = { glass: true, widgets: [] }

    expect(useGlass().value).toBe(false)
  })
})
