import { config, enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, ref, shallowRef, nextTick } from 'vue'
import type { BackdropImage } from '@/bindings/BackdropImage'
import type { DockApp } from '@/bindings/DockApp'
import type { WindowPreview } from '@/bindings/WindowPreview'
import type { Size } from '@/composables/useElementSize'
import AppDock from './AppDock.vue'

const apps = ref<DockApp[] | null>(null)
const size = shallowRef<Size | null>(null)
const backdrop = ref<BackdropImage | null>(null)
const glassAllowed = ref(true)
const launchApp = vi.hoisted(() => vi.fn())
const activateApp = vi.hoisted(() => vi.fn())
const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()))
vi.mock('@/composables/useDockApps', () => ({
  useDockApps: () => apps,
  activateApp,
  launchApp,
}))
vi.mock('@/composables/useElementSize', () => ({ useElementSize: () => size }))
vi.mock('@/composables/useBackdrop', () => ({ useBackdrop: () => backdrop }))
vi.mock('@/composables/useGlass', () => ({ useGlass: () => glassAllowed }))
vi.mock('@/composables/useDockScale', () => ({ useDockScale: () => {} }))
vi.mock('@/composables/useDockGlide', () => ({
  useDockGlide: () => size,
  markLeaving: () => {},
  isLeaving: () => false,
  GLIDE_MS: 200,
}))
const inSight = ref(true)
vi.mock('@/composables/useInSight', () => ({ useInSight: () => inSight }))
const moving = ref(false)
let moveDock: () => void
vi.mock('@/composables/useDockMove', () => ({
  useDockMove: (onMove: () => void) => {
    moveDock = onMove
    return moving
  },
}))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
const windowListeners = vi.hoisted(() => new Map<string, () => void>())
vi.mock('@tauri-apps/api/webviewWindow', () => ({
  getCurrentWebviewWindow: () => ({
    listen: (event: string, callback: () => void) => {
      windowListeners.set(event, callback)
      return Promise.resolve(() => windowListeners.delete(event))
    },
  }),
}))

const EDGE: DockApp = {
  id: 'MSEdge',
  name: 'Microsoft Edge',
  icon: 'data:image/png;base64,AAAA',
  pinned: true,
  running: false,
}
const TERMINAL: DockApp = {
  id: 'Microsoft.WindowsTerminal_8wekyb3d8bbwe!App',
  name: 'Terminal',
  icon: null,
  pinned: true,
  running: true,
}
const CODE: DockApp = {
  id: 'C:\\Program Files\\Microsoft VS Code\\Code.exe',
  name: 'Visual Studio Code',
  icon: 'data:image/png;base64,BBBB',
  pinned: false,
  running: true,
}

enableAutoUnmount(afterEach)

// What leaves is gone at once: there is no transition to wait for here.
config.global.stubs = {
  TransitionGroup: defineComponent({
    props: { tag: { type: String, default: null }, name: { type: String, default: '' } },
    emits: ['beforeLeave', 'afterLeave'],
    setup:
      (props, { slots }) =>
      () =>
        props.tag ? h(props.tag, slots.default?.()) : slots.default?.(),
  }),
}

type Wrapper = ReturnType<typeof mount>
/** How many areas past the dock the page showed, each time it changed them. */
function shownCounts(): number[] {
  return (invoke.mock.calls as unknown as [string, { areas: unknown[] }][])
    .filter(([command]) => command === 'set_dock_shown')
    .map(([, { areas }]) => areas.length)
}
const lastShown = () => shownCounts().at(-1)

const appButtons = (wrapper: Wrapper) => wrapper.findAll('button[data-index]')

describe('AppDock', () => {
  beforeEach(() => {
    apps.value = [EDGE, TERMINAL]
    size.value = null
    backdrop.value = null
    glassAllowed.value = true
    moving.value = false
    vi.clearAllMocks()
    invoke.mockImplementation(() => Promise.resolve())
  })

  it('shows nothing until the apps have been read', () => {
    apps.value = null
    const wrapper = mount(AppDock)

    expect(wrapper.find('nav').exists()).toBe(false)
  })

  it('renders an accessible navigation landmark', () => {
    const wrapper = mount(AppDock)

    expect(wrapper.get('nav').attributes('aria-label')).toBe('Dock')
  })

  it('shows every pinned app by name, in order', () => {
    const wrapper = mount(AppDock)

    const buttons = appButtons(wrapper)
    expect(buttons.map((button) => button.attributes('aria-label'))).toEqual([
      'Microsoft Edge',
      'Terminal',
    ])
  })

  it('shows the icon of each app', () => {
    const wrapper = mount(AppDock)

    expect(wrapper.get('img').attributes('src')).toBe(EDGE.icon)
  })

  it('shows the initial of an app without an icon', () => {
    const wrapper = mount(AppDock)

    expect(appButtons(wrapper)[1]!.text()).toBe('T')
  })

  it('keeps an app that is pinned twice', () => {
    apps.value = [EDGE, EDGE]
    const wrapper = mount(AppDock)

    expect(appButtons(wrapper)).toHaveLength(2)
  })

  it('marks the apps that are running', () => {
    const wrapper = mount(AppDock)

    const buttons = appButtons(wrapper)
    expect(buttons[0]!.classes()).not.toContain('dock__app--running')
    expect(buttons[1]!.classes()).toContain('dock__app--running')
  })

  it('shows running apps that are not pinned after a separator', () => {
    apps.value = [EDGE, TERMINAL, CODE]
    const wrapper = mount(AppDock)

    const items = wrapper.findAll('nav > *')
    expect(items.map((item) => item.attributes('role') ?? item.attributes('aria-label'))).toEqual([
      'Start',
      'separator',
      'Microsoft Edge',
      'Terminal',
      'separator',
      'Visual Studio Code',
    ])
  })

  it('has only the separator after Start when every app is pinned', () => {
    const wrapper = mount(AppDock)

    expect(wrapper.findAll('[role="separator"]')).toHaveLength(1)
  })

  it('has only the separator after Start when no app is pinned', () => {
    apps.value = [CODE]
    const wrapper = mount(AppDock)

    expect(wrapper.findAll('[role="separator"]')).toHaveLength(1)
  })

  it('opens Start from the button before the apps', async () => {
    const wrapper = mount(AppDock)

    await wrapper.get('button[aria-label="Start"]').trigger('click')

    expect(invoke).toHaveBeenCalledWith('open_system_page', { page: 'start' })
  })

  it('names Start like an app when the mouse rests on it', async () => {
    const wrapper = mount(AppDock)
    const start = wrapper.get('button[aria-label="Start"]')

    await start.trigger('pointerenter')
    await flushPromises()

    expect(wrapper.get('.dock__name').text()).toBe('Start')
    expect(start.classes()).toContain('dock__app--lifted')
  })

  it('shows no previews for Start', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
    const wrapper = mount(AppDock)

    await wrapper.get('button[aria-label="Start"]').trigger('pointerenter')
    vi.advanceTimersByTime(1000)
    await flushPromises()
    vi.useRealTimers()

    expect(invoke).not.toHaveBeenCalledWith('app_previews', expect.anything())
    expect(wrapper.find('.previews').exists()).toBe(false)
  })

  it('has no separator after Start when there is no app', () => {
    apps.value = []
    const wrapper = mount(AppDock)

    expect(wrapper.find('[role="separator"]').exists()).toBe(false)
  })

  it('hides the name when Start opens over it, until the mouse leaves', async () => {
    const wrapper = mount(AppDock)
    const start = wrapper.get('button[aria-label="Start"]')
    await start.trigger('pointerenter')
    await flushPromises()
    invoke.mockClear()

    await start.trigger('click')
    await flushPromises()

    expect(wrapper.find('.dock__name').exists()).toBe(false)
    // Nothing past the dock covers Start, which opens there.
    expect(lastShown()).toBe(0)

    await start.trigger('pointerleave')
    await start.trigger('pointerenter')
    await flushPromises()
    expect(wrapper.get('.dock__name').text()).toBe('Start')
  })

  it('follows the mouse between Start and the apps', async () => {
    const wrapper = mount(AppDock)

    await wrapper.get('button[aria-label="Start"]').trigger('pointerenter')
    await appButtons(wrapper)[1]!.trigger('pointerenter')
    await flushPromises()
    expect(wrapper.get('.dock__name').text()).toBe('Terminal')

    await wrapper.get('button[aria-label="Start"]').trigger('pointerenter')
    await flushPromises()
    expect(wrapper.get('.dock__name').text()).toBe('Start')
  })

  it('keeps the name over its icon when an app before it closes', async () => {
    const OTHER: DockApp = { ...CODE, id: 'C:\\Tools\\Other.exe', name: 'Other' }
    // Each app 56 px further right than the one before.
    vi.spyOn(HTMLElement.prototype, 'offsetLeft', 'get').mockImplementation(function (
      this: HTMLElement,
    ) {
      return this.dataset.index === undefined ? 0 : 100 + 56 * Number(this.dataset.index)
    })
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(function (
      this: HTMLElement,
    ) {
      return this.dataset.index === undefined ? 0 : 48
    })
    apps.value = [EDGE, CODE, OTHER]
    const wrapper = mount(AppDock)
    await appButtons(wrapper)[2]!.trigger('pointerenter')
    await flushPromises()
    expect(wrapper.get<HTMLElement>('.dock__name').element.style.left).toBe('236px')

    apps.value = [EDGE, OTHER]
    await flushPromises()

    expect(wrapper.get<HTMLElement>('.dock__name').element.style.left).toBe('180px')
    vi.restoreAllMocks()
  })

  it('keeps the element of a pinned app that moves to another place', async () => {
    const wrapper = mount(AppDock)
    const terminal = wrapper.get('button[aria-label="Terminal"]').element

    apps.value = [TERMINAL, EDGE]
    await nextTick()

    expect(appButtons(wrapper)[0]!.element).toBe(terminal)
  })

  it('activates an app when it is clicked', async () => {
    const wrapper = mount(AppDock)

    await appButtons(wrapper)[1]!.trigger('click')

    expect(activateApp).toHaveBeenCalledWith(TERMINAL.id)
    expect(launchApp).not.toHaveBeenCalled()
  })

  it('launches the app again on a middle click', async () => {
    apps.value = [EDGE, CODE]
    const wrapper = mount(AppDock)

    await appButtons(wrapper)[1]!.trigger('auxclick', { button: 1 })

    expect(launchApp).toHaveBeenCalledWith(CODE.id)
    expect(activateApp).not.toHaveBeenCalled()
  })

  it('ignores other extra buttons', async () => {
    const wrapper = mount(AppDock)

    await appButtons(wrapper)[0]!.trigger('auxclick', { button: 3 })

    expect(launchApp).not.toHaveBeenCalled()
    expect(activateApp).not.toHaveBeenCalled()
  })

  it('closes the flyout and the hidden icons when it is pressed', async () => {
    const wrapper = mount(AppDock)

    await wrapper.get('nav').trigger('pointerdown')

    expect(invoke).toHaveBeenCalledWith('close_flyout_and_hidden_icons')
  })

  it('tells Rust the size it was laid out at', async () => {
    mount(AppDock)

    size.value = { width: 112.5, height: 62 }
    await flushPromises()

    expect(invoke).toHaveBeenCalledWith('set_dock_size', { width: 112.5, height: 62 })
  })

  it('stays solid until there is a backdrop', () => {
    const wrapper = mount(AppDock)

    expect(wrapper.classes()).not.toContain('frame--glass')
  })

  it('shows the backdrop as glass', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'dark' }
    const wrapper = mount(AppDock)

    expect(wrapper.classes()).toContain('frame--glass')
    expect(wrapper.get('nav').attributes('style')).toContain('url(data:image/bmp;base64,AAAA)')
  })

  it('takes its colours from the tone of the wallpaper', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'light' }
    const wrapper = mount(AppDock)

    expect(wrapper.classes()).toContain('frame--light')
    expect(wrapper.classes()).not.toContain('frame--dark')
  })

  it('stays solid when Windows settings turn glass off', () => {
    backdrop.value = { url: 'data:image/bmp;base64,AAAA', tone: 'dark' }
    glassAllowed.value = false
    const wrapper = mount(AppDock)

    expect(wrapper.classes()).not.toContain('frame--glass')
  })

  it('shows the name of the app under the mouse, and the window shows it', async () => {
    const wrapper = mount(AppDock)

    await appButtons(wrapper)[1]!.trigger('pointerenter')

    expect(wrapper.get('.dock__name').text()).toBe('Terminal')
    expect(appButtons(wrapper)[1]!.classes()).toContain('dock__app--lifted')
    expect(lastShown()).toBe(1)
  })

  it('follows the mouse from one app to the next', async () => {
    const wrapper = mount(AppDock)
    const buttons = appButtons(wrapper)

    await flushPromises()
    invoke.mockClear()
    await buttons[0]!.trigger('pointerenter')
    await flushPromises()
    await buttons[1]!.trigger('pointerenter')

    expect(wrapper.get('.dock__name').text()).toBe('Terminal')
    expect(lastShown()).toBe(1)
  })

  it('shows nothing past the dock as soon as it mounts', async () => {
    mount(AppDock)
    await nextTick()

    expect(invoke).toHaveBeenCalledWith('set_dock_shown', { areas: [] })
  })

  it('only changes what the window shows as the mouse comes and goes over the dock', async () => {
    const wrapper = mount(AppDock)
    const buttons = appButtons(wrapper)

    await buttons[0]!.trigger('pointerenter')
    await flushPromises()
    await wrapper.get('nav').trigger('pointerleave')
    await buttons[1]!.trigger('pointerenter')
    await flushPromises()

    expect(shownCounts()).toEqual([0, 1, 0, 1])
  })

  it('hides the name and shows nothing past the dock when the mouse leaves', async () => {
    const wrapper = mount(AppDock)
    await appButtons(wrapper)[0]!.trigger('pointerenter')
    await flushPromises()

    await wrapper.get('nav').trigger('pointerleave')
    await flushPromises()

    expect(wrapper.find('.dock__name').exists()).toBe(false)
    expect(lastShown()).toBe(0)
  })

  it('does not keep a name once the mouse has left', async () => {
    const wrapper = mount(AppDock)

    await appButtons(wrapper)[0]!.trigger('pointerenter')
    await wrapper.get('nav').trigger('pointerleave')
    await flushPromises()

    expect(wrapper.find('.dock__name').exists()).toBe(false)
  })

  it('lifts and names the icon under the mouse without waiting for Rust', async () => {
    invoke.mockImplementation(() => new Promise<void>(() => {}))
    const wrapper = mount(AppDock)

    await appButtons(wrapper)[0]!.trigger('pointerenter')

    expect(appButtons(wrapper)[0]!.classes()).toContain('dock__app--lifted')
    expect(wrapper.get('.dock__name').text()).toBe('Microsoft Edge')
  })

  it('is out of sight while it moves to another monitor, and leaves the name behind', async () => {
    const wrapper = mount(AppDock)
    await appButtons(wrapper)[0]!.trigger('pointerenter')
    expect(wrapper.find('.dock__name').exists()).toBe(true)

    moving.value = true
    moveDock()
    await nextTick()
    expect(wrapper.get('.frame').classes()).toContain('frame--moving')
    expect(wrapper.find('.dock__name').exists()).toBe(false)

    moving.value = false
    await nextTick()
    expect(wrapper.get('.frame').classes()).not.toContain('frame--moving')
  })

  it('fades out for a fullscreen app with nothing past the dock, and comes back after it', async () => {
    const wrapper = mount(AppDock)
    await appButtons(wrapper)[0]!.trigger('pointerenter')
    await flushPromises()

    inSight.value = false
    await flushPromises()
    expect(wrapper.get('.frame').classes()).toContain('frame--away')
    expect(wrapper.find('.dock__name').exists()).toBe(false)
    expect(lastShown()).toBe(0)

    inSight.value = true
    await nextTick()
    expect(wrapper.get('.frame').classes()).not.toContain('frame--away')
  })

  it('shows nothing past the dock when the page is hidden with the mouse over it', async () => {
    const wrapper = mount(AppDock)
    await appButtons(wrapper)[0]!.trigger('pointerenter')
    await flushPromises()

    Object.defineProperty(document, 'hidden', { value: true, configurable: true })
    document.dispatchEvent(new Event('visibilitychange'))
    await flushPromises()
    Object.defineProperty(document, 'hidden', { value: false, configurable: true })

    expect(wrapper.find('.dock__name').exists()).toBe(false)
    expect(lastShown()).toBe(0)
    wrapper.unmount()
  })

  describe('previews', () => {
    const PREVIEW: WindowPreview = {
      window: 42,
      title: 'pane — PowerShell',
      width: 1600,
      height: 900,
      minimized: false,
    }

    beforeEach(() => {
      vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] })
      vi.stubGlobal('matchMedia', () => ({ matches: false }))
      size.value = { width: 300, height: 80 }
      invoke.mockImplementation(((command: string) =>
        Promise.resolve(command === 'app_previews' ? [PREVIEW] : undefined)) as never)
    })

    afterEach(() => {
      vi.useRealTimers()
      vi.unstubAllGlobals()
    })

    async function restOnTerminal() {
      const wrapper = mount(AppDock)
      await appButtons(wrapper)[1]!.trigger('pointerenter')
      vi.advanceTimersByTime(500)
      await flushPromises()
      return wrapper
    }

    it('shows the windows of a running app once the mouse rests on it', async () => {
      const wrapper = await restOnTerminal()

      expect(invoke).toHaveBeenCalledWith('app_previews', { id: TERMINAL.id })
      expect(wrapper.get('.preview__title').text()).toBe('pane — PowerShell')
      expect(lastShown()).toBe(1)
      expect(wrapper.find('.previews--ready').exists()).toBe(true)
      expect(invoke).toHaveBeenCalledWith('show_previews', {
        places: [expect.objectContaining({ window: 42 })],
        fade: true,
      })
      expect(wrapper.find('.dock__name').exists()).toBe(false)
    })

    it('does not wait for an app that is not running', async () => {
      const wrapper = mount(AppDock)

      await appButtons(wrapper)[0]!.trigger('pointerenter')
      vi.advanceTimersByTime(1000)
      await flushPromises()

      expect(invoke).not.toHaveBeenCalledWith('app_previews', expect.anything())
    })

    it('does not show them if the mouse moves on before it rests', async () => {
      const wrapper = mount(AppDock)

      await appButtons(wrapper)[1]!.trigger('pointerenter')
      vi.advanceTimersByTime(300)
      await appButtons(wrapper)[0]!.trigger('pointerenter')
      vi.advanceTimersByTime(1000)
      await flushPromises()

      expect(invoke).not.toHaveBeenCalledWith('app_previews', expect.anything())
    })

    it('brings a window to the front from its preview and closes them', async () => {
      const wrapper = await restOnTerminal()

      await wrapper.get('.preview__main').trigger('click')
      await flushPromises()

      expect(invoke).toHaveBeenCalledWith('focus_preview', { handle: 42 })
      expect(wrapper.find('.previews').exists()).toBe(false)
      expect(invoke).toHaveBeenCalledWith('hide_previews', { fade: true })
    })

    it('closes a window from its preview', async () => {
      const wrapper = await restOnTerminal()

      await wrapper.get('.preview__close').trigger('click')

      expect(invoke).toHaveBeenCalledWith('close_preview', { handle: 42 })
      expect(invoke).not.toHaveBeenCalledWith('focus_preview', expect.anything())
    })

    it('stays while the mouse crosses from the icon to the previews', async () => {
      const wrapper = await restOnTerminal()

      await wrapper.get('nav').trigger('pointerleave')
      vi.advanceTimersByTime(100)
      await wrapper.get('.previews').trigger('pointerenter')
      vi.advanceTimersByTime(1000)
      await flushPromises()

      expect(wrapper.find('.previews').exists()).toBe(true)
    })

    it('closes once the mouse has left the dock and the previews', async () => {
      const wrapper = await restOnTerminal()

      await wrapper.get('nav').trigger('pointerleave')
      vi.advanceTimersByTime(300)
      await flushPromises()

      expect(wrapper.find('.previews').exists()).toBe(false)
      expect(invoke).toHaveBeenCalledWith('hide_previews', { fade: true })
      expect(lastShown()).toBe(0)
    })

    it('reads the windows again when one opens or closes', async () => {
      const wrapper = await restOnTerminal()
      const second = { ...PREVIEW, window: 43, title: 'pane — Claude' }

      invoke.mockImplementation(((command: string) =>
        Promise.resolve(command === 'app_previews' ? [PREVIEW, second] : undefined)) as never)
      windowListeners.get('dock-windows-changed')!()
      await flushPromises()

      expect(wrapper.findAll('.preview__title').map((title) => title.text())).toEqual([
        'pane — PowerShell',
        'pane — Claude',
      ])
    })

    it('forgets the app under the mouse when its last window closes from under it', async () => {
      const wrapper = await restOnTerminal()
      await wrapper.get('.previews').trigger('pointerenter')

      invoke.mockImplementation(((command: string) =>
        Promise.resolve(command === 'app_previews' ? [] : undefined)) as never)
      windowListeners.get('dock-windows-changed')!()
      await flushPromises()

      expect(wrapper.find('.dock__app--lifted').exists()).toBe(false)
      expect(lastShown()).toBe(0)
    })

    it('moves straight to the next running app, with no name in between', async () => {
      apps.value = [EDGE, TERMINAL, CODE]
      const wrapper = await restOnTerminal()

      await appButtons(wrapper)[2]!.trigger('pointerenter')
      await flushPromises()

      expect(invoke).toHaveBeenCalledWith('app_previews', { id: CODE.id })
      expect(wrapper.find('.dock__name').exists()).toBe(false)
    })

    it('shows the previews only once the window shows them', async () => {
      let reply: (() => void) | undefined
      invoke.mockImplementation(((command: string, args: { areas?: unknown[] }) => {
        if (command === 'set_dock_shown' && args.areas?.length) {
          return new Promise<void>((resolve) => (reply = resolve))
        }
        return Promise.resolve(command === 'app_previews' ? [PREVIEW] : undefined)
      }) as never)
      const wrapper = await restOnTerminal()

      expect(wrapper.find('.previews').exists()).toBe(true)
      expect(wrapper.find('.previews--ready').exists()).toBe(false)
      expect(invoke).not.toHaveBeenCalledWith('show_previews', expect.anything())

      reply?.()
      await flushPromises()
      expect(wrapper.find('.previews--ready').exists()).toBe(true)
    })

    it('keeps the previews of an app until those of the next one are ready', async () => {
      apps.value = [EDGE, TERMINAL, CODE]
      const wrapper = await restOnTerminal()
      let reply: (list: WindowPreview[]) => void = () => {}
      invoke.mockImplementation(((command: string) =>
        command === 'app_previews'
          ? new Promise((resolve) => (reply = resolve))
          : Promise.resolve()) as never)
      invoke.mockClear()

      await appButtons(wrapper)[2]!.trigger('pointerenter')
      await flushPromises()
      expect(wrapper.get('.previews--ready').attributes('aria-label')).toBe('Windows of Terminal')

      reply([{ ...PREVIEW, window: 77 }])
      await flushPromises()
      expect(wrapper.findAll('.previews').map((el) => el.attributes('aria-label'))).toEqual([
        'Windows of Visual Studio Code',
      ])
      expect(wrapper.find('.previews--ready').exists()).toBe(true)
      expect(invoke).toHaveBeenLastCalledWith('show_previews', {
        places: [expect.objectContaining({ window: 77 })],
        fade: true,
      })
      expect(invoke).not.toHaveBeenCalledWith('hide_previews', expect.anything())
    })

    it('goes back to an app whose previews still show', async () => {
      apps.value = [EDGE, TERMINAL, CODE]
      const wrapper = await restOnTerminal()
      invoke.mockImplementation(((command: string, args: { id?: string }) => {
        if (command !== 'app_previews') {
          return Promise.resolve()
        }
        return args.id === CODE.id ? new Promise(() => {}) : Promise.resolve([PREVIEW])
      }) as never)

      await appButtons(wrapper)[2]!.trigger('pointerenter')
      await flushPromises()
      invoke.mockClear()
      await appButtons(wrapper)[1]!.trigger('pointerenter')
      await flushPromises()

      expect(wrapper.findAll('.previews')).toHaveLength(1)
      expect(wrapper.get('.previews--ready').attributes('aria-label')).toBe('Windows of Terminal')
      // Rust has listed the windows of the other app meanwhile, and would refuse to show these.
      const commands = (invoke.mock.calls as unknown as [string][]).map(([command]) => command)
      expect(commands.filter((command) => command !== 'set_dock_shown')).toEqual([
        'app_previews',
        'show_previews',
      ])
    })

    it('closes when the windows of the next app cannot be read', async () => {
      apps.value = [EDGE, TERMINAL, CODE]
      const wrapper = await restOnTerminal()
      vi.spyOn(console, 'error').mockImplementation(() => {})
      invoke.mockImplementation(((command: string) =>
        command === 'app_previews' ? Promise.reject(new Error('no')) : Promise.resolve()) as never)

      await appButtons(wrapper)[2]!.trigger('pointerenter')
      await flushPromises()

      expect(wrapper.find('.previews').exists()).toBe(false)
      vi.mocked(console.error).mockRestore()
    })

    it('closes when the mouse moves to Start', async () => {
      const wrapper = await restOnTerminal()

      await wrapper.get('button[aria-label="Start"]').trigger('pointerenter')
      await flushPromises()

      expect(wrapper.find('.previews').exists()).toBe(false)
      expect(wrapper.get('.dock__name').text()).toBe('Start')
    })

    it('closes when the app has no window left', async () => {
      const wrapper = await restOnTerminal()

      invoke.mockImplementation(((command: string) =>
        Promise.resolve(command === 'app_previews' ? [] : undefined)) as never)
      windowListeners.get('dock-windows-changed')!()
      await flushPromises()

      expect(wrapper.find('.previews').exists()).toBe(false)
    })
  })
})
