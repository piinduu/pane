import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import type { Network } from '@/bindings/Network'
import NetworkIcon from './NetworkIcon.vue'

function draw(network: Network | null) {
  const svg = mount(NetworkIcon, { props: { network } }).get('svg')
  return {
    kind: svg.attributes('data-kind'),
    lit: svg.find('g path:not(.network-icon__dim)').attributes('d') ?? '',
    dim: svg.find('.network-icon__dim').exists()
      ? (svg.get('.network-icon__dim').attributes('d') ?? '')
      : '',
    mark: svg.find('.network-icon__mark').exists(),
    centred: svg.get('g').attributes('transform') === 'translate(1 0)',
  }
}

function connection(kind: Network['kind'], signal: number | null = null): Network {
  return { kind, reach: 'internet', name: null, signal }
}

const count = (d: string, piece: RegExp) => d.split('M').filter((part) => piece.test(part)).length
const arcs = (d: string) => count(d, /a/)
const bars = (d: string) => count(d, /v-/)

describe('NetworkIcon', () => {
  it('lights one Wi-Fi arc per part of the signal, over a dot that is always lit', () => {
    expect(arcs(draw(connection('wifi', 5)).lit)).toBe(3)
    expect(arcs(draw(connection('wifi', 3)).lit)).toBe(2)
    expect(arcs(draw(connection('wifi', 1)).lit)).toBe(1)
    expect(arcs(draw(connection('wifi', 0)).lit)).toBe(0)
    expect(draw(connection('wifi', 0)).lit).toContain('h.01')
    expect(arcs(draw(connection('wifi', 0)).dim)).toBe(3)
  })

  it('lights one mobile bar per part of the signal', () => {
    expect(bars(draw(connection('cellular', 5)).lit)).toBe(4)
    expect(bars(draw(connection('cellular', 2)).lit)).toBe(2)
    expect(bars(draw(connection('cellular', 0)).dim)).toBe(4)
  })

  it('lights everything when Windows gives no signal', () => {
    expect(draw(connection('wifi')).dim).toBe('')
    expect(draw(connection('cellular')).dim).toBe('')
  })

  it('draws each kind of connection', () => {
    expect(draw(connection('ethernet')).kind).toBe('ethernet')
    expect(draw(connection('other')).kind).toBe('other')
    expect(draw(null).kind).toBe('none')
  })

  it('marks every kind of connection that does not reach the internet', () => {
    for (const kind of ['wifi', 'ethernet', 'cellular', 'other'] as const) {
      const icon = draw({ ...connection(kind, 3), reach: 'local' })

      expect(icon.mark).toBe(true)
      expect(icon.centred).toBe(false)
    }
  })

  it('centres the icon when there is no mark', () => {
    const icon = draw(connection('ethernet'))

    expect(icon.mark).toBe(false)
    expect(icon.centred).toBe(true)
  })
})
