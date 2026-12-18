import { describe, expect, it } from 'vitest'
import type { Network } from '@/bindings/Network'
import { networkLabel, networkText } from './useNetwork'

function network(extra: Partial<Network> = {}): Network {
  return { kind: 'wifi', reach: 'internet', name: 'Home', signal: 4, ...extra }
}

describe('network texts', () => {
  it('names a connection by its own name, or by its kind', () => {
    expect(networkText(network()).name).toBe('Home')
    expect(networkText(network({ kind: 'cellular', name: null })).name).toBe('Mobile data')
    expect(networkText(null).name).toBe('Not connected')
  })

  it('says the kind unless the name already says it', () => {
    expect(networkText(network()).kind).toBe('Wi-Fi')
    expect(networkText(network({ kind: 'ethernet', name: 'Ethernet' })).kind).toBeNull()
    expect(networkText(network({ kind: 'cellular', name: null })).kind).toBeNull()
  })

  it('says how far the connection reaches', () => {
    expect(networkText(network()).reach).toBe('Connected')
    expect(networkText(network({ reach: 'limited' })).reach).toBe('Limited access')
    expect(networkText(network({ reach: 'local' })).reach).toBe('No internet')
    expect(networkText(null).reach).toBe('No network')
  })

  it('reads it all in one line, signal included', () => {
    expect(networkLabel(network())).toBe('Home, Wi-Fi, Connected, signal 4 of 5')
    expect(
      networkLabel(network({ kind: 'ethernet', name: 'Ethernet', signal: null, reach: 'local' })),
    ).toBe('Ethernet, No internet')
    expect(networkLabel(null)).toBe('Network, not connected')
  })
})
