import { describe, expect, it, vi } from 'vitest'
import { openSystemPage } from './systemPage'

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

describe('openSystemPage', () => {
  it('opens a Windows page by its name in Rust', () => {
    openSystemPage('networkSettings')

    expect(invoke).toHaveBeenCalledWith('open_system_page', { page: 'networkSettings' })
  })
})
