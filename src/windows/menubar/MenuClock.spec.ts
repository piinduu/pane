import { mount } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import type { ClockFormat } from '@/bindings/ClockFormat'
import MenuClock from './MenuClock.vue'

const now = ref(new Date(2026, 11, 16, 9, 5))
const format = ref<ClockFormat | null>({ locale: 'en-US', hour12: false })
const openSystemPage = vi.hoisted(() => vi.fn())
vi.mock('@/composables/useClock', () => ({ useClock: () => now }))
vi.mock('@/composables/useClockFormat', () => ({ useClockFormat: () => format }))
vi.mock('@/composables/systemPage', () => ({ openSystemPage }))

describe('MenuClock', () => {
  it('shows the date and the time', () => {
    const wrapper = mount(MenuClock)

    expect(wrapper.text()).toBe('Wed Dec 1609:05')
    expect(wrapper.get('button').attributes('aria-label')).toBe(
      'Wednesday, December 16, 2026 at 09:05, notifications and calendar',
    )
  })

  it('opens the notifications and the calendar, as the Windows clock does', async () => {
    const wrapper = mount(MenuClock)

    await wrapper.get('button').trigger('click')

    expect(openSystemPage).toHaveBeenCalledWith('notifications')
  })
})
