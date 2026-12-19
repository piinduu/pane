import { mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import type { Battery } from '@/bindings/Battery'
import BatteryWidget from './BatteryWidget.vue'

const battery = ref<Battery | null>(null)
const openSystemPage = vi.hoisted(() => vi.fn())
vi.mock('@/composables/useBattery', async (original) => ({
  ...(await original<typeof import('@/composables/useBattery')>()),
  useBattery: () => battery,
}))
vi.mock('@/composables/systemPage', () => ({ openSystemPage }))

describe('BatteryWidget', () => {
  let wrapper: VueWrapper | undefined

  beforeEach(() => {
    battery.value = { percent: 64, charging: false, plugged: false }
    vi.clearAllMocks()
  })

  afterEach(() => {
    wrapper?.unmount()
    wrapper = undefined
  })

  it('says the charge', () => {
    wrapper = mount(BatteryWidget)
    expect(wrapper.get('button').attributes('aria-label')).toBe('Battery 64%')
  })

  it('is hidden on a machine without a battery', () => {
    battery.value = null
    wrapper = mount(BatteryWidget)

    expect(wrapper.find('button').exists()).toBe(false)
  })

  it('opens the Windows power settings', async () => {
    wrapper = mount(BatteryWidget)

    await wrapper.get('button').trigger('click')

    expect(openSystemPage).toHaveBeenCalledWith('powerSettings')
  })
})
