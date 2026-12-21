import { mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'
import PaneFlyout from './PaneFlyout.vue'

const powerAction = vi.hoisted(() => vi.fn())
const quitPane = vi.hoisted(() => vi.fn())
const shown = vi.hoisted(() => ({ callback: undefined as (() => void) | undefined }))
vi.mock('@/composables/power', () => ({ powerAction, quitPane }))
vi.mock('./control', () => ({
  onPanelShown: (callback: () => void) => {
    shown.callback = callback
    return () => {}
  },
}))
vi.mock('./useWallpaperGlass', () => ({
  useWallpaperGlass: () => ({ classes: ref([]), style: ref({}) }),
}))

describe('PaneFlyout', () => {
  let wrapper: VueWrapper | undefined

  function mountMenu() {
    wrapper = mount(PaneFlyout, { attachTo: document.body })
    return wrapper
  }

  function item(label: string) {
    const found = wrapper?.findAll('[role="menuitem"]').find((entry) => entry.text() === label)
    if (!found) {
      throw new Error(`no menu item "${label}"`)
    }
    return found
  }

  beforeEach(() => {
    vi.clearAllMocks()
  })

  afterEach(() => {
    wrapper?.unmount()
    wrapper = undefined
  })

  it('lists the entries in order, with the ones that ask first marked', () => {
    mountMenu()

    expect(wrapper?.findAll('[role="menuitem"]').map((entry) => entry.text())).toEqual([
      'Lock',
      'Sleep',
      'Restart…',
      'Shut down…',
      'Sign out…',
      'Quit Pane',
    ])
    expect(wrapper?.findAll('hr')).toHaveLength(2)
  })

  it('locks and sleeps at once', async () => {
    mountMenu()

    await item('Lock').trigger('click')
    await item('Sleep').trigger('click')

    expect(powerAction.mock.calls).toEqual([['lock'], ['sleep']])
  })

  it('quits Pane at once', async () => {
    mountMenu()

    await item('Quit Pane').trigger('click')

    expect(quitPane).toHaveBeenCalledOnce()
    expect(powerAction).not.toHaveBeenCalled()
  })

  it.each([
    ['Restart…', 'restart', 'Restart the computer?', 'Restart'],
    ['Shut down…', 'shutDown', 'Shut down the computer?', 'Shut down'],
    ['Sign out…', 'signOut', 'Sign out of Windows?', 'Sign out'],
  ])('asks before %s and does it only when confirmed', async (label, action, question, confirm) => {
    mountMenu()

    await item(label).trigger('click')

    expect(powerAction).not.toHaveBeenCalled()
    expect(wrapper?.get('[role="alertdialog"]').text()).toContain(question)
    const answers = wrapper?.findAll('.pane-menu__answer') ?? []
    expect(answers.map((answer) => answer.text())).toEqual(['Cancel', confirm])

    await answers[1]?.trigger('click')

    expect(powerAction).toHaveBeenCalledWith(action)
  })

  it('gives the focus to Cancel, so that Enter does not end the session', async () => {
    mountMenu()

    await item('Shut down…').trigger('click')
    await nextTick()

    expect(document.activeElement?.textContent?.trim()).toBe('Cancel')
  })

  it('goes back to the list on Cancel without doing anything', async () => {
    mountMenu()
    await item('Restart…').trigger('click')

    await wrapper?.get('.pane-menu__answer').trigger('click')

    expect(powerAction).not.toHaveBeenCalled()
    expect(wrapper?.find('[role="alertdialog"]').exists()).toBe(false)
    expect(wrapper?.find('[role="menu"]').exists()).toBe(true)
  })

  it('forgets a question left open when the panel is shown again', async () => {
    mountMenu()
    await item('Shut down…').trigger('click')

    shown.callback?.()
    await nextTick()

    expect(wrapper?.find('[role="alertdialog"]').exists()).toBe(false)
    expect(powerAction).not.toHaveBeenCalled()
  })

  it('forgets a question left open when the page is hidden', async () => {
    mountMenu()
    await item('Sign out…').trigger('click')
    const hidden = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden')

    document.dispatchEvent(new Event('visibilitychange'))
    await nextTick()
    hidden.mockRestore()

    expect(wrapper?.find('[role="alertdialog"]').exists()).toBe(false)
    expect(powerAction).not.toHaveBeenCalled()
  })

  it('keeps the question when the page becomes visible', async () => {
    mountMenu()
    await item('Sign out…').trigger('click')

    document.dispatchEvent(new Event('visibilitychange'))
    await nextTick()

    expect(wrapper?.find('[role="alertdialog"]').exists()).toBe(true)
  })

  it('focuses nothing on its own, so that a click does not leave a ring on the first entry', () => {
    mountMenu()

    expect(
      wrapper
        ?.findAll('[role="menuitem"]')
        .some((entry) => entry.element === document.activeElement),
    ).toBe(false)
  })

  it('picks an entry with the first arrow key and moves round the ends', () => {
    mountMenu()
    const press = (key: string) => window.dispatchEvent(new KeyboardEvent('keydown', { key }))
    const focused = () => document.activeElement?.textContent?.trim()

    press('ArrowDown')
    expect(focused()).toBe('Lock')

    press('ArrowDown')
    expect(focused()).toBe('Sleep')

    press('End')
    expect(focused()).toBe('Quit Pane')

    press('ArrowDown')
    expect(focused()).toBe('Lock')

    press('ArrowUp')
    expect(focused()).toBe('Quit Pane')
  })

  it('starts from the last entry when the first arrow key is Up', () => {
    mountMenu()

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp' }))

    expect(document.activeElement?.textContent?.trim()).toBe('Quit Pane')
  })

  it('leaves the arrow keys alone while a question is open', async () => {
    mountMenu()
    await item('Shut down…').trigger('click')
    await nextTick()

    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown' }))

    expect(document.activeElement?.textContent?.trim()).toBe('Cancel')
  })
})
