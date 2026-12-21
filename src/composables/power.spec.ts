import { beforeEach, describe, expect, it, vi } from 'vitest'
import { powerAction, quitPane } from './power'

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

describe('power', () => {
  beforeEach(() => {
    invoke.mockClear()
  })

  it('sends the action to Rust by name', () => {
    powerAction('shutDown')

    expect(invoke).toHaveBeenCalledWith('power_action', { action: 'shutDown' })
  })

  it('asks Rust to quit', () => {
    quitPane()

    expect(invoke).toHaveBeenCalledWith('quit_pane')
  })

  it('logs a failure instead of throwing', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    invoke.mockRejectedValueOnce('no')

    powerAction('lock')
    await vi.waitFor(() => expect(error).toHaveBeenCalled())
    error.mockRestore()
  })
})
