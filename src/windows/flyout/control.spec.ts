import { beforeEach, describe, expect, it, vi } from 'vitest'
import { closeFlyoutAndHiddenIcons, toggleFlyout, toggleHiddenIcons } from './control'

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

function widget(left: number, width: number): Element {
  const element = document.createElement('button')
  vi.spyOn(element, 'getBoundingClientRect').mockReturnValue(
    DOMRect.fromRect({ x: left, y: 4, width, height: 24 }),
  )
  return element
}

describe('control', () => {
  beforeEach(() => {
    invoke.mockClear()
  })

  it('opens a panel under the widget that asks for it', () => {
    toggleFlyout('volume', widget(1700, 28))

    expect(invoke).toHaveBeenCalledWith('toggle_flyout', {
      panel: 'volume',
      left: 1700,
      right: 1728,
    })
  })

  it("opens the taskbar's hidden icons under the widget that asks for them", () => {
    toggleHiddenIcons(widget(1200, 28))

    expect(invoke).toHaveBeenCalledWith('toggle_hidden_icons', { left: 1200, right: 1228 })
  })

  it('does nothing without a widget to open under', () => {
    toggleHiddenIcons(null)

    expect(invoke).not.toHaveBeenCalled()
  })

  it('logs when Rust cannot open the hidden icons', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    invoke.mockRejectedValueOnce('the taskbar has no hidden icons')

    toggleHiddenIcons(widget(1200, 28))
    await Promise.resolve()
    await Promise.resolve()

    expect(error).toHaveBeenCalledWith(
      'the hidden icons could not be opened:',
      'the taskbar has no hidden icons',
    )
    error.mockRestore()
  })

  it('closes the flyout and the hidden icons together', () => {
    closeFlyoutAndHiddenIcons()

    expect(invoke).toHaveBeenCalledWith('close_flyout_and_hidden_icons')
  })
})
